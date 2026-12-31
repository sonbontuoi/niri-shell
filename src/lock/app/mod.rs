mod backdrop;
mod events;

use super::{
    Check, Door, Form, Prompt,
    corner::{AREA, Corner},
    paint::{self, Art, Button, Layout, Shape},
};
use crate::{
    anim::{Fade, Spring},
    canvas::{Quiet, onto},
    config::{self, Config},
    piece::{Cutter, Piece},
    system::look::Look,
    view::Rect,
};
use backdrop::Backdrop;
use calloop::EventLoop;
use calloop_wayland_source::WaylandSource;
use chrono::Local;
use smithay_client_toolkit::{
    compositor::{CompositorState, Region},
    output::OutputState,
    reexports::{
        client::{
            Connection, QueueHandle,
            globals::registry_queue_init,
            protocol::{wl_keyboard::WlKeyboard, wl_output::WlOutput, wl_shm::Format, wl_surface::WlSurface},
        },
        protocols::{
            ext::background_effect::v1::client::{
                ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
                ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
            },
            wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
        },
    },
    registry::RegistryState,
    seat::{SeatState, keyboard::Modifiers, pointer::ThemedPointer},
    session_lock::{SessionLock, SessionLockState, SessionLockSurface},
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface},
    },
    shm::{
        Shm,
        slot::{Slot, SlotPool},
    },
    subcompositor::SubcompositorState,
};
use std::{
    error::Error,
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

enum Mode {
    Lock(SessionLock),
    Layer(LayerShell),
}

enum Surface {
    Lock(SessionLockSurface),
    Layer(LayerSurface),
}

impl Surface {
    fn wl(&self) -> &WlSurface {
        match self {
            Self::Lock(surface) => surface.wl_surface(),
            Self::Layer(surface) => surface.wl_surface(),
        }
    }
}

struct Screen {
    output: WlOutput,
    surface: Surface,
    viewport: WpViewport,
    blur: Option<ExtBackgroundEffectSurfaceV1>,
    clock: Option<Piece>,
    corner: Option<Piece>,
    panel: Piece,
    show: Spring,
    layout: Option<Layout>,
    backdrop: Option<Backdrop>,
    scale: f32,
    fresh: bool,
}

impl Drop for Screen {
    fn drop(&mut self) {
        for piece in self.clock.iter().chain(&self.corner).chain([&self.panel]) {
            piece.viewport.destroy();
            piece.place.destroy();
            piece.surface.destroy();
        }
        if let Some(effect) = &self.blur {
            effect.destroy();
        }
        self.viewport.destroy();
    }
}

struct App {
    qh: QueueHandle<Self>,
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    compositor: CompositorState,
    sub: SubcompositorState,
    viewporter: WpViewporter,
    effects: Option<ExtBackgroundEffectManagerV1>,
    pool: SlotPool,
    revealed: Vec<Slot>,
    shm: Shm,
    mode: Mode,
    denied: bool,
    screens: Vec<Screen>,
    keyboard: Option<WlKeyboard>,
    pointer: Option<ThemedPointer>,
    modifiers: Modifiers,
    active: Option<WlSurface>,
    focus: Option<WlSurface>,
    pressed: Option<Button>,
    form: Form,
    art: Art,
    corner: Corner,
    wallpaper: Option<PathBuf>,
    twelve: bool,
    time: Fade<(String, String)>,
    motion: bool,
    dirty: bool,
}

fn labels(twelve: bool) -> (String, String) {
    let now = Local::now();
    let clock = if twelve { "%-I:%M" } else { "%H:%M" };
    let (english, vietnamese) = match twelve {
        true => ("%A, %B %-d  ·  %p", "%A, %-d tháng %-m  ·  %p"),
        false => ("%A, %B %-d", "%A, %-d tháng %-m"),
    };
    let date = crate::calendar::written(|form| now.format(form).to_string(), english, vietnamese);
    (now.format(clock).to_string(), date)
}

pub(crate) fn show(door: Door, prompt: Option<Prompt>, check: Arc<dyn Check>) -> Result<bool> {
    let conn = Connection::connect_to_env().map_err(|_| "could not connect to Wayland")?;
    let (globals, queue) = registry_queue_init(&conn)?;
    let qh = queue.handle();
    let mut events: EventLoop<App> = EventLoop::try_new()?;
    WaylandSource::new(conn.clone(), queue).insert(events.handle())?;
    let compositor = CompositorState::bind(&globals, &qh)?;
    let sub = SubcompositorState::bind(compositor.wl_compositor().clone(), &globals, &qh)?;
    let viewporter = globals.bind(&qh, 1..=1, Quiet)?;
    let shm = Shm::bind(&globals, &qh)?;
    let pool = SlotPool::new(4096, &shm)?;
    let config = Config::read(&config::path()).unwrap_or_default();
    config.language.speak();
    let look = Look::read().unwrap_or_default();
    let twelve = config.bar.twelve;
    let wallpaper = config.wallpaper.or_else(|| look.wallpaper());
    let art = Art::new(door, prompt, config.bar.solid);
    let corner = Corner::new(art.shape(), |text, size| art.measure(text, size));
    let form = Form::new(check);
    if !form.secret.locked || !super::Secret::default().locked {
        return Err("could not lock the memory for the password".into());
    }
    let outputs = OutputState::new(&globals, &qh);
    let seats = SeatState::new(&globals, &qh);
    let mode = if art.shape() != Shape::Lock {
        Mode::Layer(LayerShell::bind(&globals, &qh)?)
    } else {
        let state = SessionLockState::new(&globals, &qh);
        Mode::Lock(state.lock(&qh).map_err(|_| "the compositor cannot lock the session")?)
    };
    let mut app = App {
        registry: RegistryState::new(&globals),
        effects: globals.bind(&qh, 1..=1, Quiet).ok(),
        qh,
        outputs,
        seats,
        compositor,
        sub,
        viewporter,
        pool,
        revealed: Vec::new(),
        shm,
        mode,
        screens: Vec::new(),
        keyboard: None,
        pointer: None,
        modifiers: Modifiers::default(),
        active: None,
        focus: None,
        pressed: None,
        denied: false,
        art,
        corner,
        form,
        wallpaper,
        twelve,
        time: Fade::new(labels(twelve)),
        motion: look.animations,
        dirty: true,
    };
    for output in app.outputs.outputs() {
        app.add(output);
    }
    let mut delay = Duration::ZERO;
    let frame = Duration::from_millis(16);
    let mut last = Instant::now() - frame;
    loop {
        events.dispatch(delay, &mut app)?;
        if app.denied {
            return Err("the compositor refused or ended the lock".into());
        }
        app.scrub();
        if app.art.prompt.as_ref().is_some_and(|p| p.cancelled.load(Ordering::Acquire))
            && (!app.form.swing.is_closing() || app.form.accepted())
        {
            app.form.cancel();
        }
        let now = Instant::now();
        if now - last < frame {
            delay = frame - (now - last);
            continue;
        }
        let gone = now - last;
        app.form.caret.rest(gone);
        app.corner.rest(gone);
        app.form.focused = app.focus.is_some();
        let dt = gone.as_secs_f32().min(0.05);
        last = now;
        let moving = app.refresh(dt)?;
        if app.form.finished() {
            if let Mode::Lock(lock) = &app.mode {
                if !app.form.accepted() || !lock.is_locked() {
                    return Err("could not unlock the session".into());
                }
                lock.unlock();
            }
            conn.roundtrip()?;
            app.scrub();
            return Ok(app.form.accepted());
        }
        delay = if moving {
            frame.saturating_sub(last.elapsed())
        } else if app.form.busy() || app.form.error.value > 0.0 {
            Duration::from_millis(40)
        } else if app.art.prompt.is_some() {
            Duration::from_millis(80)
        } else {
            Duration::from_secs(1)
        }
        .min(app.form.caret.turn())
        .min(app.corner.turn());
    }
}

impl App {
    fn add(&mut self, output: WlOutput) {
        if self.screens.iter().any(|screen| screen.output == output) {
            return;
        }
        let surface = self.compositor.create_surface(&self.qh);
        let viewport = self.viewporter.get_viewport(&surface, &self.qh, Quiet);
        let cutter = Cutter { compositor: &self.compositor, subcompositor: &self.sub, viewporter: &self.viewporter };
        let panel = cutter.piece(&surface, &self.qh);
        let mut blur = None;
        let clock = self.art.prompt.is_none().then(|| cutter.piece(&surface, &self.qh));
        let corner = self.art.prompt.is_none().then(|| cutter.piece(&surface, &self.qh));
        if self.active.is_none() {
            self.active = Some(surface.clone());
        }
        let surface = match &self.mode {
            Mode::Lock(lock) => Surface::Lock(lock.create_lock_surface(surface, &output, &self.qh)),
            Mode::Layer(shell) => {
                blur = self
                    .effects
                    .as_ref()
                    .filter(|_| self.art.prompt.is_some())
                    .map(|m| m.get_background_effect(&surface, &self.qh, Quiet));
                let layer = shell.create_layer_surface(
                    &self.qh,
                    surface,
                    Layer::Overlay,
                    Some("niri-shell-auth"),
                    Some(&output),
                );
                layer.set_anchor(Anchor::all());
                layer.set_exclusive_zone(-1);
                layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
                layer.commit();
                Surface::Layer(layer)
            }
        };
        self.screens.push(Screen {
            output,
            surface,
            viewport,
            blur,
            clock,
            corner,
            panel,
            scale: 1.0,
            layout: None,
            backdrop: None,
            show: Spring::new(0.0, 23.0),
            fresh: true,
        });
    }

    fn configure(&mut self, surface: &WlSurface, size: (u32, u32)) {
        let Some(screen) = self.screens.iter_mut().find(|s| s.surface.wl() == surface) else { return };
        let info = self.outputs.info(&screen.output);
        let (w, h) = info.as_ref().and_then(|info| info.logical_size).unwrap_or_default();
        let w = if size.0 == 0 { w.max(1) as u32 } else { size.0 };
        let h = if size.1 == 0 { h.max(1) as u32 } else { size.1 };
        screen.scale = info.map_or(1.0, |i| i.scale_factor.max(1) as f32);
        screen.viewport.set_destination(w as i32, h as i32);
        let ask = self.art.prompt.is_some();
        screen.layout = Some(Layout::new(w as f32, h as f32, self.art.shape()));
        screen.backdrop = Some(Backdrop::new((w, h), self.wallpaper.clone(), ask));
        if let Some(blur) = &screen.blur
            && let Ok(region) = Region::new(&self.compositor)
        {
            region.add(0, 0, w as i32, h as i32);
            blur.set_blur_region(Some(region.wl_region()));
        }
        screen.fresh = true;
    }

    fn scrub(&mut self) {
        self.revealed.retain(|slot| {
            let Some(bytes) = slot.canvas(&mut self.pool) else {
                return true;
            };
            super::secret::wipe(bytes);
            false
        });
    }

    fn refresh(&mut self, dt: f32) -> Result<bool> {
        let old = self.form.swing.shown();
        let busy = self.form.busy();
        let error = self.form.error.value;
        let mut moving =
            self.form.step(dt, self.motion) | self.art.door.step(dt, self.motion) | self.corner.step(dt, self.motion);
        let shown = self.form.swing.shown();
        let opening = old != shown;
        let redraw = self.dirty || moving || busy != self.form.busy() || error != self.form.error.value;
        self.dirty = moving;
        let mut clock = opening || self.time.before.is_some();
        if self.art.prompt.is_none() {
            self.time.set(labels(self.twelve));
            clock |= self.time.before.is_some();
            moving |= self.time.step(dt, self.motion);
        }
        for screen in &mut self.screens {
            let (Some(layout), Some(backdrop)) = (screen.layout, &mut screen.backdrop) else { continue };
            let surface = screen.surface.wl();
            let previous = screen.show.value;
            let active = self.active.as_ref() == Some(surface);
            screen.show.to(f32::from(active));
            if !self.motion {
                screen.show.snap();
            }
            moving |= screen.show.step(dt);
            moving |= backdrop.step(dt, self.motion);
            let mut commit = screen.fresh;
            if backdrop.changed(shown) {
                let (w, h) = (backdrop.width, backdrop.height);
                let (buffer, bytes) = self.pool.create_buffer(w, h, w * 4, Format::Argb8888)?;
                backdrop.paint(bytes);
                buffer.attach_to(surface)?;
                surface.damage_buffer(0, 0, w, h);
                commit = true;
            }
            let scale = screen.scale * layout.zoom;
            if let Some(piece) = &screen.clock
                && (clock || screen.fresh)
            {
                draw(&mut self.pool, piece, layout.clock, screen.scale, |canvas| {
                    let amount = self.time.amount();
                    if let Some(before) = &self.time.before {
                        self.art.clock(canvas, before, shown * (1.0 - amount), scale);
                    }
                    self.art.clock(canvas, &self.time.now, shown * amount, scale);
                });
                commit = true;
            }
            let visible = screen.show.value;
            if visible != previous || screen.fresh || (redraw && visible > 0.0) {
                if visible == 0.0 {
                    for piece in screen.corner.iter().chain([&screen.panel]) {
                        piece.surface.attach(None, 0, 0);
                        piece.surface.commit();
                    }
                } else {
                    if let Some(piece) = &screen.corner {
                        let fit = layout.corner.w / AREA.0;
                        draw(&mut self.pool, piece, layout.corner, screen.scale, |canvas| {
                            self.art.corner(canvas, &self.corner, &self.form, screen.scale * fit);
                            paint::fade(canvas, shown * visible);
                        });
                    }
                    let mut at = layout.panel;
                    at.y += ((1.0 - shown * visible) * 18.0 * layout.zoom).round();
                    let reveal = active && self.form.visible.value > 0.0 && !self.form.secret.text().is_empty();
                    let paint = |canvas: &mut tiny_skia::PixmapMut| {
                        self.art.panel(canvas, layout, &self.form, scale, active);
                        paint::fade(canvas, shown * visible);
                    };
                    if reveal {
                        let slot = draw_revealed(&mut self.pool, &screen.panel, at, screen.scale, paint)?;
                        self.revealed.push(slot);
                    } else {
                        draw(&mut self.pool, &screen.panel, at, screen.scale, paint);
                    }
                }
                commit = true;
            }
            if commit {
                surface.commit();
                screen.fresh = false;
            }
        }
        Ok(moving)
    }
}

fn draw(pool: &mut SlotPool, piece: &Piece, at: Rect, scale: f32, paint: impl FnOnce(&mut tiny_skia::PixmapMut)) {
    piece.place.set_position(at.x as i32, at.y as i32);
    onto(pool, &piece.surface, &piece.viewport, (at.w, at.h), scale, paint);
    piece.surface.commit();
}

fn draw_revealed(
    pool: &mut SlotPool,
    piece: &Piece,
    at: Rect,
    scale: f32,
    paint: impl FnOnce(&mut tiny_skia::PixmapMut),
) -> Result<Slot> {
    let (w, h) = ((at.w * scale).round() as i32, (at.h * scale).round() as i32);
    let (buffer, bytes) = pool.create_buffer(w, h, w * 4, Format::Argb8888)?;
    bytes.fill(0);
    if let Some(mut canvas) = tiny_skia::PixmapMut::from_bytes(bytes, w as u32, h as u32) {
        paint(&mut canvas);
    }
    crate::render::to_argb(bytes);
    piece.place.set_position(at.x as i32, at.y as i32);
    piece.viewport.set_destination(at.w as i32, at.h as i32);
    piece.surface.damage_buffer(0, 0, w, h);
    buffer.attach_to(&piece.surface)?;
    piece.surface.commit();
    Ok(buffer.slot())
}
