use super::{
    Fit, Shell,
    blur::{self, Blur, Fade},
    pace,
};
use crate::{
    bar,
    canvas::onto,
    clips, field, flap,
    glass::Row,
    icons,
    notify::card,
    osd::{self, Gauge, Osd},
    picker,
    sheet::Sheet,
    status,
    view::{BOTTOM, dock_height},
};
use calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::{
    compositor::{FrameCallbackData, Region},
    reexports::client::{Proxy, protocol::wl_surface::WlSurface},
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerSurface},
    },
};
use std::time::{Duration, Instant};

const HIDDEN: Duration = Duration::from_millis(500);
const LEVEL_TIME: Duration = Duration::from_millis(1500);
const LONGEST_FRAME: f32 = 1.0 / 30.0;
const FIRST_FRAME: f32 = 1.0 / 144.0;
const ABOVE_DOCK: f32 = 24.0;
const ICON_THEME: &str = "Adwaita";

pub(super) struct Panel<S> {
    pub sheet: S,
    name: &'static str,
    id: usize,
    fade: Fade,
    pub layer: LayerSurface,
    fit: Fit,
    pub output: String,
    scale: f32,
    configured: bool,
    waiting_frame: bool,
    last_frame: Option<Instant>,
    blur: Blur,
    plates: Vec<Row>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Moment {
    Configured(u32),
    Framed,
    Rescaled(f32),
    Closed,
}

impl<S: Sheet> Panel<S> {
    pub fn is(&self, surface: &WlSurface) -> bool {
        self.layer.wl_surface() == surface
    }

    fn meet(&mut self, moment: Moment, shell: &mut Shell) -> bool {
        match moment {
            Moment::Closed => return false,
            Moment::Configured(width) => {
                self.configured = true;
                self.sheet.fit(width as f32);
            }
            Moment::Framed => self.waiting_frame = false,
            Moment::Rescaled(scale) => {
                self.scale = scale;
                shell.load_glyphs(scale);
            }
        }
        self.refresh(shell)
    }

    pub fn refresh(&mut self, shell: &mut Shell) -> bool {
        !self.configured || self.waiting_frame || self.draw(shell)
    }

    fn draw(&mut self, shell: &mut Shell) -> bool {
        let now = Instant::now();
        let dt = self.last_frame.map_or(FIRST_FRAME, |last| (now - last).as_secs_f32().min(LONGEST_FRAME));
        self.sheet.measure(&shell.painter, self.scale);
        let moving = self.sheet.step(dt);
        self.last_frame = moving.then_some(now);
        if self.sheet.is_gone() {
            return false;
        }
        if let Some(plates) = self.sheet.plates() {
            if self.sheet.takes_touch()
                && plates != self.plates
                && let Some(region) = blur::region(&shell.compositor, &plates)
            {
                self.layer.wl_surface().set_input_region(Some(region.wl_region()));
                self.plates.clone_from(&plates);
            }
            self.blur.follow(&shell.compositor, if self.sheet.is_glass() { plates } else { Vec::new() });
        }
        self.fade.follow(self.sheet.seen());
        if let Some(top) = self.sheet.top() {
            self.layer.set_margin(top, 0, 0, 0);
        }
        let surface = self.layer.wl_surface();
        if moving {
            surface.frame(&shell.qh, FrameCallbackData(surface.clone()));
            self.waiting_frame = true;
        }
        onto(&mut shell.pool, surface, &self.fit.viewport, self.sheet.size(), self.scale, |canvas| {
            self.sheet.paint(&shell.painter, canvas, self.scale)
        });
        self.layer.commit();
        pace::note(self.name, self.id, now, moving);
        true
    }
}

fn meet<S: Sheet>(
    slot: Option<Panel<S>>,
    surface: &WlSurface,
    moment: Moment,
    shell: &mut Shell,
) -> (Option<Panel<S>>, bool) {
    let Some(mut panel) = slot else { return (None, false) };
    let ours = panel.is(surface);
    let stays = !ours || panel.meet(moment, shell);
    (stays.then_some(panel), ours)
}

impl Shell {
    pub(super) fn panel_moment(&mut self, surface: &WlSurface, moment: Moment) -> bool {
        let slot = self.level.take();
        let (level, first) = meet(slot, surface, moment, self);
        self.level = level;
        let slot = self.picker.take();
        let (picker, second) = meet(slot, surface, moment, self);
        self.picker = picker;
        if second && self.picker.is_none() {
            self.picker_gone();
        }
        let slot = self.shelf.panel.take();
        let (launcher, third) = meet(slot, surface, moment, self);
        self.shelf.panel = launcher;
        let slot = self.clips.panel.take();
        let (clips, fourth) = meet(slot, surface, moment, self);
        self.clips.panel = clips;
        if fourth {
            self.fetch_looks();
        }
        let peeks = std::mem::take(&mut self.peeks.panels);
        let (peeks, fifth) = self.meet_all(peeks, surface, moment);
        self.peeks.panels = peeks;
        first
            || second
            || third
            || fourth
            || fifth
            || self.bar_moment(surface, moment)
            || self.flap_moment(surface, moment)
            || self.note_moment(surface, moment)
    }

    pub(super) fn clear_stage(&mut self) {
        self.close_menus();
        self.close_peek();
        self.close_picker();
        self.close_launcher();
        self.close_clips();
    }

    pub(super) fn here(&self) -> Option<String> {
        self.niri.workspaces.iter().find(|w| w.is_focused).and_then(|w| w.output.clone())
    }

    pub(super) fn open_panel<S: Sheet>(
        &mut self,
        sheet: S,
        name: &'static str,
        here: String,
        dress: impl FnOnce(&Shell, &LayerSurface),
    ) -> Option<Panel<S>> {
        let output = self.docks.iter().find(|dock| dock.name == here).map(|dock| (dock.output.clone(), dock.scale));
        let (output, scale) = output?;
        let (width, height) = sheet.size();
        let surface = self.compositor.create_surface(&self.qh);
        let fit = self.fit(&surface);
        let blur = self.blur_behind(&surface);
        let fade = self.fade_of(&surface);
        let layer = self.layers.create_layer_surface(&self.qh, surface, Layer::Overlay, Some(name), Some(&output));
        layer.set_size(width as u32, height as u32);
        layer.set_exclusive_zone(-1);
        dress(self, &layer);
        layer.commit();
        self.load_glyphs(scale);
        Some(Panel {
            name,
            id: layer.wl_surface().id().protocol_id() as usize,
            sheet,
            layer,
            fit,
            output: here,
            scale,
            configured: false,
            waiting_frame: false,
            last_frame: None,
            blur,
            fade,
            plates: Vec::new(),
        })
    }

    pub(super) fn meet_all<S: Sheet>(
        &mut self,
        mut panels: Vec<Panel<S>>,
        surface: &WlSurface,
        moment: Moment,
    ) -> (Vec<Panel<S>>, bool) {
        let ours = panels.iter().position(|panel| panel.is(surface));
        if let Some(place) = ours
            && !panels[place].meet(moment, self)
        {
            panels.remove(place);
        }
        (panels, ours.is_some())
    }

    pub(super) fn with_keyboard(shell: &Shell, layer: &LayerSurface) {
        let wish = if shell.capturing { KeyboardInteractivity::None } else { KeyboardInteractivity::Exclusive };
        layer.set_keyboard_interactivity(wish);
    }

    pub(super) fn lend_keyboard(&mut self, capturing: bool) {
        self.capturing = capturing;
        let flaps = self.flaps.iter().map(|panel| &panel.layer);
        let others = self.picker.iter().map(|panel| &panel.layer);
        let others = others.chain(self.shelf.panel.iter().map(|panel| &panel.layer));
        let others = others.chain(self.clips.panel.iter().map(|panel| &panel.layer));
        for layer in flaps.chain(others) {
            Self::with_keyboard(self, layer);
            layer.commit();
        }
    }

    fn above_the_dock(shell: &Shell, layer: &LayerSurface) {
        if let Ok(nowhere) = Region::new(&shell.compositor) {
            layer.wl_surface().set_input_region(Some(nowhere.wl_region()));
        }
        layer.set_anchor(Anchor::BOTTOM);
        layer.set_margin(0, 0, (dock_height(shell.config.dock.icon) + BOTTOM + ABOVE_DOCK) as i32, 0);
    }

    pub(super) fn make_way(&mut self) {
        self.clear_stage();
        self.close_flaps();
        let _ = self.handle.insert_source(Timer::from_duration(HIDDEN), |_, _, shell: &mut Shell| {
            shell.flaps.retain(|panel| !panel.sheet.is_closing());
            shell.peeks.panels.retain(|panel| !panel.sheet.is_closing());
            shell.shelf.panel.take_if(|panel| panel.sheet.is_closing());
            shell.clips.panel.take_if(|panel| panel.sheet.is_closing());
            if shell.picker.take_if(|panel| panel.sheet.is_closing()).is_some() {
                shell.picker_gone();
            }
            TimeoutAction::Drop
        });
    }

    pub(super) fn show_gauge(&mut self, gauge: Gauge) {
        let Some(here) = self.here() else { return };
        if self.level.as_ref().is_some_and(|panel| panel.output != here) {
            self.level = None;
        }
        match &mut self.level {
            Some(panel) => panel.sheet.show(gauge),
            None => {
                let sheet = Osd::new(gauge, self.motion);
                self.level = self.open_panel(sheet, "niri-shell-level", here, Self::above_the_dock);
            }
        }
        let timer = self.handle.insert_source(Timer::from_duration(LEVEL_TIME), |_, _, shell: &mut Shell| {
            shell.level_timer = None;
            if let Some(panel) = &mut shell.level {
                panel.sheet.close();
            }
            shell.refresh_level();
            TimeoutAction::Drop
        });
        if let Some(old) = std::mem::replace(&mut self.level_timer, timer.ok()) {
            self.handle.remove(old);
        }
        self.refresh_level();
    }

    fn refresh_level(&mut self) {
        if let Some(mut panel) = self.level.take()
            && panel.refresh(self)
        {
            self.level = Some(panel);
        }
    }

    fn load_glyphs(&mut self, scale: f32) {
        let size = |side: f32| (side * scale).round() as u32;
        let wanted = osd::ICONS.into_iter().flat_map(|name| [(name, size(osd::ICON)), (name, size(bar::ICON))]);
        let small = status::ICONS
            .into_iter()
            .chain(flap::SYMBOLS)
            .chain(flap::control::SYMBOLS)
            .chain(flap::inbox::SYMBOLS)
            .chain([field::SEARCH, card::CLOSE_ICON, card::BELL, bar::SILENT])
            .chain([clips::LINK_ICON])
            .map(|name| (name, size(bar::ICON)));
        let large = [(card::BELL, size(flap::inbox::BELL_SIDE)), (clips::EMPTY_ICON, size(clips::sheet::EMPTY_SIDE))];
        for key in wanted.chain(small).chain(large) {
            if !self.painter.glyphs.contains_key(&key)
                && let Some(glyph) = icons::symbolic(&self.icon_roots, ICON_THEME, key.0, key.1)
            {
                self.painter.glyphs.insert(key, glyph);
            }
        }
        let drawn = picker::ICONS.map(|(name, svg)| (name, svg, 48.0)).into_iter();
        for (name, svg, side) in drawn.chain(flap::ICONS.map(|(name, svg)| (name, svg, flap::ICON))) {
            let key = (name, size(side));
            if !self.painter.glyphs.contains_key(&key)
                && let Some(glyph) = icons::drawn(svg, key.1)
            {
                self.painter.glyphs.insert(key, glyph);
            }
        }
    }

    pub(super) fn chirp(&mut self) {
        if let Some(file) = self.chirp_file.as_ref().filter(|_| self.config.sound.on_change) {
            self.chirp.say(file);
        }
    }
}
