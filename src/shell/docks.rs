use super::{Fit, Shell, blur::Blur, pace};
use crate::{
    canvas::onto,
    config::Config,
    dock::Click,
    launcher::BUTTON,
    minimize,
    niri::Area,
    view::{Hit, MenuRow, Rect, SURFACE_H, View},
};
use calloop::{
    RegistrationToken,
    timer::{TimeoutAction, Timer},
};
use serde_json::json;
use smithay_client_toolkit::{
    compositor::{FrameCallbackData, Region},
    reexports::client::protocol::{wl_output::WlOutput, wl_shm, wl_surface::WlSurface},
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerSurface},
    },
};
use std::time::{Duration, Instant};

const HIDE_AFTER: Duration = Duration::from_millis(350);
const PREVIEW: Duration = Duration::from_millis(1500);
const LONGEST_FRAME: f32 = 1.0 / 30.0;
const FIRST_FRAME: f32 = 1.0 / 144.0;
pub(super) const LEFT: u32 = 0x110;
pub(super) const RIGHT: u32 = 0x111;
pub(super) const MIDDLE: u32 = 0x112;

pub(super) struct Dock {
    pub layer: LayerSurface,
    pub fit: Fit,
    pub output: WlOutput,
    pub name: String,
    pub view: View,
    pub scale: f32,
    pub configured: bool,
    pub stale: bool,
    pub waiting_frame: bool,
    last_frame: Option<Instant>,
    region: Option<[Rect; 2]>,
    blur: Blur,
    inside: bool,
    hide: Option<RegistrationToken>,
    pressed: Option<Hit>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Free {
    Nothing,
    Dock(usize),
    Docks,
    Bar,
}

pub(super) struct Catcher {
    layer: LayerSurface,
    fit: Fit,
}

impl Shell {
    pub(super) fn update_shown(&mut self, index: usize) {
        let launching = self.launcher_is_open();
        let free = !self.config.dock.auto_hide || self.niri.overview || launching || self.is_free(index);
        let away = !self.is_host(self.config.dock.only_main, &self.docks[index].name);
        let peeking = self.peeks.is_over(&self.docks[index].name);
        let dock = &mut self.docks[index];
        dock.stale |= std::mem::replace(&mut dock.view.away, away) != away;
        let held = dock.inside || dock.hide.is_some() || dock.view.menu_is_open() || peeking;
        dock.view.hush(launching || peeking);
        dock.view.show(held || free);
    }

    fn is_free(&self, index: usize) -> bool {
        let Dock { name, view, .. } = &self.docks[index];
        let Some((_, height)) = self.screen(name) else { return false };
        let dock = view.dock_when_shown();
        let top = height - f64::from(SURFACE_H - dock.y);
        self.niri.is_clear(name, Area { left: dock.x.into(), top, right: (dock.x + dock.w).into(), bottom: height })
    }

    pub(super) fn dodge(&mut self) {
        for index in 0..self.docks.len() {
            self.update_shown(index);
            self.refresh(index);
        }
    }

    pub(super) fn refresh(&mut self, index: usize) {
        let dock = &self.docks[index];
        if dock.configured && !dock.waiting_frame && (dock.stale || !dock.view.at_rest()) {
            self.draw(index);
        }
    }

    pub(super) fn draw(&mut self, index: usize) {
        let dock = &mut self.docks[index];
        let now = Instant::now();
        let dt = dock.last_frame.map_or(FIRST_FRAME, |last| (now - last).as_secs_f32().min(LONGEST_FRAME));
        let moving = dock.view.step(dt);
        dock.last_frame = moving.then_some(now);
        dock.stale = false;

        let surface = dock.layer.wl_surface();
        let input = dock.view.input_rects();
        if dock.region != Some(input)
            && let Ok(region) = Region::new(&self.compositor)
        {
            for area in input {
                region.add(area.x as i32, area.y as i32, area.w.ceil() as i32, area.h.ceil() as i32);
            }
            surface.set_input_region(Some(region.wl_region()));
            dock.region = Some(input);
        }

        dock.blur.follow(&self.compositor, dock.view.plates());

        if moving {
            surface.frame(&self.qh, FrameCallbackData(surface.clone()));
            dock.waiting_frame = true;
        }
        let (painter, looks, view, scale) = (&self.painter, &self.looks, &dock.view, dock.scale);
        let size = (view.width, SURFACE_H);
        onto(&mut self.pool, surface, &dock.fit.viewport, size, scale, |canvas| {
            painter.paint(canvas, view, looks, scale)
        });
        dock.layer.commit();
        pace::note("dock", index, now, moving);
    }

    pub(super) fn dock_of(&self, surface: &WlSurface) -> Option<usize> {
        self.docks.iter().position(|d| d.layer.wl_surface() == surface)
    }

    pub(super) fn pointer_moved(&mut self, index: usize, x: f32, y: f32) {
        let dock = &mut self.docks[index];
        dock.inside = true;
        if let Some(timer) = dock.hide.take() {
            self.handle.remove(timer);
        }
        dock.view.point(Some((x, y)));
        let hit = dock.view.hit(x, y);
        if dock.pressed.is_some_and(|pressed| pressed != hit) {
            dock.pressed = None;
            dock.view.press(None);
        }
        self.peek_from(index, hit);
        self.update_shown(index);
        self.refresh(index);
    }

    pub(super) fn pointer_left(&mut self, index: usize) {
        let dock = &mut self.docks[index];
        dock.inside = false;
        dock.pressed = None;
        dock.view.point(None);
        dock.view.press(None);
        self.peek_from(index, Hit::Outside);
        self.linger(index, HIDE_AFTER);
    }

    pub(super) fn linger(&mut self, index: usize, time: Duration) {
        let name = self.docks[index].name.clone();
        let timer = self.handle.insert_source(Timer::from_duration(time), move |_, _, shell: &mut Shell| {
            if let Some(index) = shell.docks.iter().position(|d| d.name == name) {
                shell.docks[index].hide = None;
                shell.update_shown(index);
                shell.refresh(index);
            }
            TimeoutAction::Drop
        });
        if let Some(old) = std::mem::replace(&mut self.docks[index].hide, timer.ok()) {
            self.handle.remove(old);
        }
        self.update_shown(index);
        self.refresh(index);
    }

    pub(super) fn pressed(&mut self, index: usize, button: u32, x: f32, y: f32) {
        let hit = self.docks[index].view.hit(x, y);
        self.hush_peek(match hit {
            Hit::Icon(icon) => Some(self.docks[index].view.slots[icon].item.id.clone()),
            _ => None,
        });
        if self.docks[index].view.menu_is_open() && !matches!(hit, Hit::Row(_)) {
            self.close_menus();
            if button != RIGHT {
                return;
            }
        }
        match (button, hit) {
            (LEFT, Hit::Icon(_) | Hit::Row(_)) => {
                let dock = &mut self.docks[index];
                dock.pressed = Some(hit);
                if let Hit::Icon(icon) = hit {
                    dock.view.press(Some(icon));
                }
            }
            (MIDDLE, Hit::Icon(icon)) => self.launch(index, icon),
            (RIGHT, Hit::Icon(icon)) if self.docks[index].view.slots[icon].item.id != BUTTON => {
                self.close_menus();
                let dock = &mut self.docks[index];
                dock.view.open_menu(icon);
                dock.view.point(Some((x, y)));
                self.open_catchers(Free::Dock(index));
            }
            _ => {}
        }
        self.refresh(index);
    }

    pub(super) fn released(&mut self, index: usize, x: f32, y: f32) {
        let dock = &mut self.docks[index];
        dock.view.press(None);
        let hit = dock.view.hit(x, y);
        if dock.pressed.take() == Some(hit) {
            match hit {
                Hit::Icon(icon) if dock.view.slots[icon].item.id == BUTTON => {
                    let here = dock.name.clone();
                    self.toggle_launcher(Some(here));
                }
                Hit::Icon(icon) => match dock.view.slots[icon].item.click() {
                    Click::Launch => self.launch(index, icon),
                    Click::Focus(id) => self.focus(id),
                    Click::Nothing => {}
                },
                Hit::Row(row) => self.choose(index, row),
                Hit::Dock | Hit::Outside => {}
            }
        }
        self.refresh(index);
    }

    fn choose(&mut self, index: usize, row: MenuRow) {
        let view = &self.docks[index].view;
        let id = view.menu.as_ref().map(|m| m.id.clone());
        let slot = view.slots.iter().position(|s| Some(&s.item.id) == id.as_ref());
        self.close_menus();
        let (Some(id), Some(slot)) = (id, slot) else { return };
        match row {
            MenuRow::New => self.launch(index, slot),
            MenuRow::Pin => match Config::edit(&self.config_path, |config| config.toggle_pin(&id)) {
                Ok(config) => self.keep(config),
                Err(error) => eprintln!("{}: {error}", self.config_path.display()),
            },
            MenuRow::Close => {
                for id in self.docks[index].view.slots[slot].item.to_close() {
                    self.socket.act("CloseWindow", json!({ "id": id }));
                }
            }
        }
    }

    fn launch(&mut self, index: usize, slot: usize) {
        let dock = &mut self.docks[index];
        let Some(app) = self.apps.resolve(&dock.view.slots[slot].item.id) else { return };
        let argv = app.argv.clone();
        dock.view.hop(slot);
        self.socket.act("Spawn", json!({ "command": argv }));
        self.leave_overview();
        self.refresh(index);
    }

    pub(super) fn focus(&mut self, id: u64) {
        for (name, args) in minimize::show(&self.niri, Some(id)) {
            self.socket.act(name, args);
        }
        self.leave_overview();
    }

    fn leave_overview(&self) {
        if self.niri.overview {
            self.socket.act("CloseOverview", json!({}));
        }
    }

    pub(super) fn open_catchers(&mut self, free: Free) {
        for (index, dock) in self.docks.iter().enumerate() {
            let surface = self.compositor.create_surface(&self.qh);
            let fit = self.fit(&surface);
            let layer = self.layers.create_layer_surface(
                &self.qh,
                surface,
                Layer::Top,
                Some("niri-shell-catcher"),
                Some(&dock.output),
            );
            layer.set_anchor(Anchor::all());
            layer.set_exclusive_zone(-1);
            let bar = &self.config.bar;
            let (top, bottom) = match free {
                Free::Nothing | Free::Docks => (0.0, 0.0),
                Free::Dock(_) => (0.0, SURFACE_H),
                Free::Bar => (bar.margin + bar.height, 0.0),
            };
            layer.set_margin(top as i32, 0, bottom as i32, 0);
            if free == Free::Dock(index) {
                layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
            }
            if free == Free::Docks
                && let (Some((width, height)), Ok(region)) = (self.screen(&dock.name), Region::new(&self.compositor))
            {
                let at = dock.view.dock_when_shown();
                let top = height as f32 - SURFACE_H + at.y;
                region.add(0, 0, width as i32, height as i32);
                region.subtract(at.x as i32, top as i32, at.w as i32, at.h as i32);
                layer.wl_surface().set_input_region(Some(region.wl_region()));
            }
            layer.commit();
            self.catchers.push(Catcher { layer, fit });
        }
    }

    pub(super) fn fill_blank(&mut self, surface: &WlSurface, width: u32, height: u32) {
        let catchers = self.catchers.iter().map(|c| (&c.layer, &c.fit));
        let mut blanks = catchers.chain(self.edges.iter().map(|e| (&e.layer, &e.fit)));
        if let Some((layer, fit)) = blanks.find(|(layer, _)| layer.wl_surface() == surface)
            && let Ok((buffer, bytes)) = self.pool.create_buffer(1, 1, 4, wl_shm::Format::Argb8888)
        {
            bytes.fill(0);
            fit.viewport.set_destination(width.max(1) as i32, height.max(1) as i32);
            if buffer.attach_to(surface).is_ok() {
                layer.commit();
            }
        }
    }

    pub(super) fn close_menus(&mut self) {
        self.catchers.clear();
        for index in 0..self.docks.len() {
            if self.docks[index].view.menu_is_open() {
                self.docks[index].view.close_menu();
                self.update_shown(index);
                self.refresh(index);
            }
        }
    }

    pub(super) fn add_dock(&mut self, output: WlOutput, name: String) {
        let surface = self.compositor.create_surface(&self.qh);
        let fit = self.fit(&surface);
        let blur = self.blur_behind(&surface);
        let layer =
            self.layers.create_layer_surface(&self.qh, surface, Layer::Top, Some("niri-shell-dock"), Some(&output));
        layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_size(0, SURFACE_H as u32);
        layer.set_exclusive_zone(-1);
        layer.commit();
        self.docks.push(Dock {
            layer,
            fit,
            output,
            name,
            view: View::new(0.0, self.motion, &self.config.dock),
            scale: 1.0,
            configured: false,
            stale: true,
            waiting_frame: false,
            last_frame: None,
            region: None,
            blur,
            inside: false,
            hide: None,
            pressed: None,
        });
    }

    pub(super) fn dock_resized(&mut self, index: usize, width: u32) {
        let dock = &mut self.docks[index];
        dock.view.width = width as f32;
        dock.configured = width > 0;
        dock.region = None;
        dock.stale = true;
        self.sync();
    }

    pub(super) fn restyle_docks(&mut self) {
        let style = &self.config.dock;
        for dock in &mut self.docks {
            dock.view.set_style(style);
            dock.stale = true;
        }
        self.sync();
        for index in 0..self.docks.len() {
            self.linger(index, PREVIEW);
        }
    }

    pub(super) fn remove_dock(&mut self, index: usize) {
        self.close_menus();
        let mut dock = self.docks.remove(index);
        if let Some(timer) = dock.hide.take() {
            self.handle.remove(timer);
        }
    }
}
