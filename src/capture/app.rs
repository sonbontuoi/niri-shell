use super::{
    area::{Area, Grip, Side, overlap, shades},
    bar::{self, Bar, Button, Mode},
    mist::{self, Seen},
    picture::{Shot, Turn, crop, from_screen, upright},
    save,
};
use crate::{
    anim::Spring,
    canvas::{self, Quiet, onto},
    config::{self, Config},
    film::{Part, Request, What},
    flip::Swing,
    icons,
    message::{Message, runtime_file},
    piece::{Cutter, Piece},
    render::{self, Painter, TEXT, WHITE},
    system::gsettings,
    view::Rect,
};
use smithay_client_toolkit::{
    compositor::{CompositorState, FrameCallbackData},
    output::OutputState,
    reexports::{
        client::{
            Connection, QueueHandle,
            globals::registry_queue_init,
            protocol::{
                wl_buffer::WlBuffer, wl_keyboard::WlKeyboard, wl_output::WlOutput, wl_shm::Format,
                wl_surface::WlSurface,
            },
        },
        protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
        protocols_wlr::screencopy::v1::client::{
            zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1, zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
        },
    },
    registry::RegistryState,
    seat::{
        SeatState,
        keyboard::{Keysym, Modifiers},
        pointer::{CursorIcon, ThemedPointer},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface},
    },
    shm::{
        Shm,
        raw::RawPool,
        slot::{Buffer, SlotPool},
    },
    subcompositor::SubcompositorState,
};
use std::{
    error::Error,
    thread::JoinHandle,
    time::{Duration, Instant},
};
use tiny_skia::{Pixmap, PixmapMut};

const SHADE: f32 = 0.5;
const LEVELS: usize = 48;
const LINE: f32 = 2.0;
const KNOB: f32 = 14.0;
const BAR_ROOM: f32 = 44.0;
const LABEL: (f32, f32) = (130.0, 30.0);
const LONGEST_FRAME: f32 = 1.0 / 30.0;
const FIRST_FRAME: f32 = 1.0 / 144.0;
const PATIENCE: Duration = Duration::from_secs(3);

struct Pieces {
    shades: [Piece; 4],
    hole: Piece,
    lines: [Piece; 4],
    knobs: [Piece; 8],
    label: Piece,
    bar: Piece,
    label_drawn: Option<(String, u8)>,
    bar_drawn: bool,
}

struct Still {
    memory: RawPool,
    buffer: WlBuffer,
}

pub(super) struct Screen {
    pub output: WlOutput,
    place: Rect,
    scale: f32,
    pub spec: Option<(Format, u32, u32, u32)>,
    picture: Option<Still>,
    pub ready: Option<bool>,
    pub layer: Option<LayerSurface>,
    viewport: Option<WpViewport>,
    pieces: Option<Pieces>,
    pub configured: bool,
    pub waiting_frame: bool,
    bar: Option<Swing>,
    below: Option<Pixmap>,
}

enum Phase {
    Choosing,
    Leaving,
    Saving(Option<JoinHandle<Result<(), String>>>),
}

pub struct App {
    pub(super) registry: RegistryState,
    pub(super) outputs: OutputState,
    pub(super) seats: SeatState,
    pub(super) shm: Shm,
    compositor: CompositorState,
    subcompositor: SubcompositorState,
    layers: LayerShell,
    viewporter: WpViewporter,
    pool: SlotPool,
    pub(super) connection: Connection,
    qh: QueueHandle<Self>,
    painter: Painter,
    pub(super) screens: Vec<Screen>,
    pub(super) pointer: Option<ThemedPointer>,
    pub(super) keyboard: Option<WlKeyboard>,
    pub(super) modifiers: Modifiers,
    blacks: Vec<Buffer>,
    whites: Vec<Buffer>,
    knobs: Vec<Buffer>,
    area: Area,
    bar: Bar,
    reach: Option<f32>,
    active: usize,
    pressed: Option<Button>,
    over_bar: bool,
    veil: Spring,
    frame: Spring,
    handles: Spring,
    size: Spring,
    flash: Spring,
    hole: [Spring; 4],
    motion: bool,
    last_step: Option<Instant>,
    phase: Phase,
    choice: Choice,
}

enum Choice {
    Nothing,
    Window,
    Film(Request),
    FilmWindow { sound: bool },
}

pub fn run(filming: bool) -> Result<(), Box<dyn Error>> {
    let lock = std::fs::File::create(runtime_file("capture.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(());
    }
    let _ = Message::Capturing(true).send();
    let done = choose(filming).and_then(carry_out);
    let _ = Message::Capturing(false).send();
    drop(lock);
    done
}

fn carry_out(choice: Choice) -> Result<(), Box<dyn Error>> {
    let request = match choice {
        Choice::Nothing => return Ok(()),
        Choice::Window => return Ok(save::pick()?.map_or(Ok(()), save::window)?),
        Choice::Film(request) => Some(request),
        Choice::FilmWindow { sound } => save::pick()?.map(|id| Request { what: What::Window(id), sound }),
    };
    Ok(request.map_or(Ok(()), |request| Message::Film(request).send())?)
}

fn choose(filming: bool) -> Result<Choice, Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init(&connection)?;
    let qh = queue.handle();
    let shm = Shm::bind(&globals, &qh)?;
    let compositor = CompositorState::bind(&globals, &qh)?;
    let copier: ZwlrScreencopyManagerV1 = globals.bind(&qh, 3..=3, Quiet)?;
    let painter = Painter { font: canvas::font("sans-serif"), ..Painter::default() };
    let motion = gsettings("org.gnome.desktop.interface", "enable-animations") != "false";
    let mut app = App {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        seats: SeatState::new(&globals, &qh),
        subcompositor: SubcompositorState::bind(compositor.wl_compositor().clone(), &globals, &qh)?,
        compositor,
        layers: LayerShell::bind(&globals, &qh)?,
        viewporter: globals.bind(&qh, 1..=1, Quiet)?,
        pool: SlotPool::new(4096, &shm)?,
        shm,
        connection: connection.clone(),
        qh: qh.clone(),
        painter,
        screens: Vec::new(),
        pointer: None,
        keyboard: None,
        modifiers: Modifiers::default(),
        blacks: Vec::new(),
        whites: Vec::new(),
        knobs: Vec::new(),
        area: Area::new(Rect::default()),
        bar: Bar::default(),
        reach: None,
        active: 0,
        pressed: None,
        over_bar: false,
        veil: Spring::new(0.0, 22.0),
        frame: Spring::new(0.0, 26.0),
        handles: Spring::new(1.0, 26.0),
        size: Spring::new(0.0, 26.0),
        flash: Spring::new(0.0, 14.0),
        hole: [Spring::new(0.0, 26.0); 4],
        motion,
        last_step: None,
        phase: Phase::Choosing,
        choice: Choice::Nothing,
    };
    app.bar.film(filming);
    queue.roundtrip(&mut app)?;
    queue.roundtrip(&mut app)?;
    app.find_screens();

    let started = Instant::now();
    let frames: Vec<ZwlrScreencopyFrameV1> = app
        .screens
        .iter()
        .enumerate()
        .map(|(index, screen)| copier.capture_output(0, &screen.output, &qh, super::hands::ShotOf(index)))
        .collect();
    while app.screens.iter().any(|screen| screen.ready.is_none()) {
        queue.blocking_dispatch(&mut app)?;
        if started.elapsed() > PATIENCE {
            return Err("the display gave no picture".into());
        }
    }
    frames.iter().for_each(ZwlrScreencopyFrameV1::destroy);
    app.screens.retain(|screen| screen.ready == Some(true));
    app.open()?;
    while !app.is_over() {
        queue.blocking_dispatch(&mut app)?;
    }
    if let Phase::Saving(Some(saving)) = std::mem::replace(&mut app.phase, Phase::Leaving) {
        app.screens.iter_mut().for_each(|screen| drop((screen.pieces.take(), screen.layer.take())));
        queue.flush()?;
        saving.join().map_err(|_| "could not save the picture")??;
    }
    Ok(app.choice)
}

impl App {
    fn find_screens(&mut self) {
        let config = Config::load(&config::path(), Config::default);
        self.painter.tint = config.bar.solid;
        self.reach = config.bar.blur.then(|| mist::reach(config.glass.mist));
        let covered = |name: Option<&str>| config.mirrored().is_some_and(|source| name != Some(source));
        for output in self.outputs.outputs() {
            let Some(info) = self.outputs.info(&output) else { continue };
            let (Some((x, y)), Some((w, h))) = (info.logical_position, info.logical_size) else { continue };
            if covered(info.name.as_deref()) {
                continue;
            }
            self.screens.push(Screen {
                output,
                place: Rect { x: x as f32, y: y as f32, w: w as f32, h: h as f32 },
                scale: 1.0,
                spec: None,
                picture: None,
                ready: None,
                layer: None,
                viewport: None,
                pieces: None,
                configured: false,
                waiting_frame: false,
                bar: None,
                below: None,
            });
        }
    }

    pub(super) fn receive(&mut self, index: usize, frame: &ZwlrScreencopyFrameV1) {
        let screen = &mut self.screens[index];
        let Some((format, width, height, stride)) = screen.spec else { return screen.ready = Some(false) };
        let Ok(mut memory) = RawPool::new((stride * height) as usize, &self.shm) else {
            return screen.ready = Some(false);
        };
        let buffer = memory.create_buffer(0, width as i32, height as i32, stride as i32, format, Quiet, &self.qh);
        frame.copy(&buffer);
        screen.scale = width as f32 / screen.place.w;
        screen.picture = Some(Still { memory, buffer });
    }

    pub(super) fn stand_up(&mut self, index: usize) {
        let screen = &mut self.screens[index];
        let turn = self.outputs.info(&screen.output).map_or(Turn::Normal, |info| info.transform);
        let (Some((format, width, height, stride)), Some(still)) = (screen.spec, &mut screen.picture) else {
            return screen.ready = Some(false);
        };
        if turn != Turn::Normal {
            let (stood, width, height) = upright(still.memory.mmap(), (width, height, stride), turn);
            let Ok(mut memory) = RawPool::new(stood.len(), &self.shm) else { return screen.ready = Some(false) };
            memory.mmap().copy_from_slice(&stood);
            let (w, h) = (width as i32, height as i32);
            let buffer = memory.create_buffer(0, w, h, w * 4, format, Quiet, &self.qh);
            screen.spec = Some((format, width, height, width * 4));
            screen.picture = Some(Still { memory, buffer });
            screen.scale = width as f32 / screen.place.w;
        }
        screen.ready = Some(true);
    }

    fn open(&mut self) -> Result<(), Box<dyn Error>> {
        let places = self.screens.iter().map(|screen| screen.place);
        let desk = places.reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Rect { x, y, w: (a.x + a.w).max(b.x + b.w) - x, h: (a.y + a.h).max(b.y + b.h) - y }
        });
        self.area = Area::new(desk.ok_or("no display found")?);
        let scale = self.screens.iter().map(|screen| screen.scale).fold(1.0, f32::max);
        for (name, svg) in bar::DRAWINGS {
            if let Some(drawn) = icons::drawn(svg, (20.0 * scale).ceil() as u32) {
                self.painter.glyphs.insert((name, drawn.width()), drawn);
            }
        }
        for level in 0..=LEVELS {
            let seen = level as f32 / LEVELS as f32;
            let shade = (seen * 255.0).round() as u8;
            let black = canvas::plain(&mut self.pool, [0, 0, 0, shade])?;
            let white = canvas::plain(&mut self.pool, [shade; 4])?;
            let knob = self.knob(seen, scale)?;
            self.blacks.push(black);
            self.whites.push(white);
            self.knobs.push(knob);
        }
        self.veil.to(1.0);
        for index in 0..self.screens.len() {
            self.look_below(index);
        }

        for index in 0..self.screens.len() {
            let surface = self.compositor.create_surface(&self.qh);
            let viewport = self.viewporter.get_viewport(&surface, &self.qh, Quiet);
            let cutter = Cutter {
                compositor: &self.compositor,
                subcompositor: &self.subcompositor,
                viewporter: &self.viewporter,
            };
            let piece = || cutter.piece(&surface, &self.qh);
            let pieces = Pieces {
                shades: std::array::from_fn(|_| piece()),
                hole: piece(),
                lines: std::array::from_fn(|_| piece()),
                knobs: std::array::from_fn(|_| piece()),
                label: piece(),
                bar: piece(),
                label_drawn: None,
                bar_drawn: false,
            };
            let screen = &mut self.screens[index];
            let name = Some("niri-shell-capture");
            let layer = self.layers.create_layer_surface(&self.qh, surface, Layer::Overlay, name, Some(&screen.output));
            layer.set_anchor(Anchor::all());
            layer.set_exclusive_zone(-1);
            layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
            layer.commit();
            (screen.layer, screen.viewport, screen.pieces) = (Some(layer), Some(viewport), Some(pieces));
        }
        Ok(())
    }

    fn look_below(&mut self, index: usize) {
        let (x, y) = self.bar_place(index);
        let screen = &mut self.screens[index];
        let (Some(reach), Some((_, width, height, stride)), Some(still)) =
            (self.reach, screen.spec, &mut screen.picture)
        else {
            return;
        };
        let bytes = &*still.memory.mmap();
        let [width, height, stride] = [width, height, stride].map(|side| side as usize);
        let scale = screen.scale;
        let area = Rect { x: x * scale, y: y * scale, w: bar::WIDTH * scale, h: bar::HEIGHT * scale };
        screen.below = mist::behind(&Seen { bytes, width, height, stride }, area, reach * scale);
    }

    fn bar_place(&self, index: usize) -> (f32, f32) {
        let here = self.screens[index].place;
        (((here.w - bar::WIDTH) / 2.0).round(), (here.h - bar::HEIGHT - BAR_ROOM).round())
    }

    fn knob(&mut self, seen: f32, scale: f32) -> Result<Buffer, Box<dyn Error>> {
        let side = (KNOB * scale).ceil() as i32;
        let (buffer, bytes) = self.pool.create_buffer(side, side, side * 4, Format::Argb8888)?;
        bytes.fill(0);
        if let Some(mut canvas) = PixmapMut::from_bytes(bytes, side as u32, side as u32) {
            let round = |inset: f32| Rect { x: inset, y: inset, w: KNOB - inset * 2.0, h: KNOB - inset * 2.0 };
            render::fill(&mut canvas, round(0.0), KNOB, render::rgba([0; 3], 0.35 * seen), scale);
            render::fill(&mut canvas, round(1.5), KNOB, render::rgba(WHITE, seen), scale);
        }
        Ok(buffer)
    }

    pub(super) fn cursor_surface(&self) -> WlSurface {
        self.compositor.create_surface(&self.qh)
    }

    pub(super) fn screen_of(&self, surface: &WlSurface) -> Option<usize> {
        self.screens.iter().position(|s| s.layer.as_ref().is_some_and(|layer| layer.wl_surface() == surface))
    }

    pub(super) fn show_picture(&mut self, index: usize) {
        let screen = &mut self.screens[index];
        if !std::mem::replace(&mut screen.configured, true)
            && let (Some(layer), Some(viewport), Some(picture)) = (&screen.layer, &screen.viewport, &screen.picture)
        {
            viewport.set_destination(screen.place.w as i32, screen.place.h as i32);
            layer.wl_surface().attach(Some(&picture.buffer), 0, 0);
            layer.wl_surface().damage_buffer(0, 0, i32::MAX, i32::MAX);
        }
        self.draw(index);
    }

    fn wanted(&self) -> Option<Rect> {
        match self.bar.mode() {
            Mode::Area => self.area.rect(),
            Mode::Screen => self.screens.get(self.active).map(|screen| screen.place),
            Mode::Window => None,
        }
    }

    fn aim(&mut self) {
        let choosing = matches!(self.phase, Phase::Choosing);
        let wanted = self.wanted();
        if let Some(r) = wanted {
            let fresh = self.frame.value < 0.01 || self.area.is_held();
            for (spring, value) in self.hole.iter_mut().zip([r.x, r.y, r.w, r.h]) {
                spring.to(value);
                if fresh {
                    spring.snap();
                }
            }
        }
        self.frame.to(f32::from(choosing && wanted.is_some()));
        self.handles.to(f32::from(self.bar.mode() == Mode::Area));
        self.size.to(f32::from(choosing && self.area.is_held()));
        for (index, screen) in self.screens.iter_mut().enumerate() {
            let wanted = choosing && index == self.active && !self.area.is_held();
            match &mut screen.bar {
                Some(bar) if wanted => bar.open(),
                Some(bar) => bar.close(),
                None if wanted => screen.bar = Some(Swing::new(14.0, 21.0)),
                None => {}
            }
        }
    }

    pub(super) fn refresh(&mut self) {
        self.aim();
        for index in 0..self.screens.len() {
            if self.screens[index].configured && !self.screens[index].waiting_frame {
                self.draw(index);
            }
        }
    }

    fn step(&mut self) {
        let now = Instant::now();
        let dt = self.last_step.map_or(FIRST_FRAME, |last| (now - last).as_secs_f32().min(LONGEST_FRAME));
        self.last_step = Some(now);
        self.bar.step(dt, self.motion);
        let own = [&mut self.veil, &mut self.frame, &mut self.handles, &mut self.size, &mut self.flash];
        for screen in &mut self.screens {
            if let Some(bar) = &mut screen.bar {
                bar.step(dt, self.motion);
            }
            screen.bar.take_if(|bar| bar.is_gone());
        }
        for spring in own.into_iter().chain(&mut self.hole).chain(self.bar.springs()) {
            if !self.motion {
                spring.snap();
            }
            spring.step(dt);
        }
    }

    fn at_rest(&self) -> bool {
        let own = [&self.veil, &self.frame, &self.handles, &self.size, &self.flash];
        let bars = self.screens.iter().all(|screen| screen.bar.as_ref().is_none_or(Swing::at_rest));
        bars && own.into_iter().chain(&self.hole).all(Spring::resting) && self.bar.at_rest()
    }

    pub(super) fn draw(&mut self, index: usize) {
        self.aim();
        self.step();
        let moving = !self.at_rest();
        if !moving {
            self.last_step = None;
        }
        let (bar_x, bar_y) = self.bar_place(index);
        let screen = &mut self.screens[index];
        let (Some(layer), Some(pieces)) = (&screen.layer, &mut screen.pieces) else { return };
        let here = screen.place;
        let local = |r: Rect| Rect { x: r.x - here.x, y: r.y - here.y, ..r };
        let level = |seen: f32| (seen.clamp(0.0, 1.0) * LEVELS as f32).round() as usize;
        let black = |seen: f32| Some(self.blacks[level(seen)].wl_buffer()).filter(|_| level(seen) > 0);
        let white = |seen: f32| Some(self.whites[level(seen)].wl_buffer()).filter(|_| level(seen) > 0);

        let hole = Rect {
            x: self.hole[0].value.round(),
            y: self.hole[1].value.round(),
            w: self.hole[2].value.round(),
            h: self.hole[3].value.round(),
        };
        let frame = self.frame.value.clamp(0.0, 1.0);
        let seen_hole = overlap(here, hole).filter(|_| frame > 0.0 || self.flash.value > 0.0);
        let shade = SHADE * self.veil.value;
        for (piece, at) in pieces.shades.iter_mut().zip(shades(here, seen_hole)) {
            piece.put(at, black(shade));
        }
        let closing = shade * (1.0 - frame);
        let cover = if self.flash.value > 0.0 { white(self.flash.value) } else { black(closing) };
        pieces.hole.put(seen_hole.map_or(Rect::default(), local), cover.filter(|_| seen_hole.is_some()));

        let edge = if self.bar.mode() == Mode::Screen { 0.0 } else { LINE };
        let outer = Rect { x: hole.x - edge, y: hole.y - edge, w: hole.w + edge * 2.0, h: hole.h + edge * 2.0 };
        let (right, bottom) = (outer.x + outer.w - LINE, outer.y + outer.h - LINE);
        let lines = [
            Rect { h: LINE, ..outer },
            Rect { y: bottom, h: LINE, ..outer },
            Rect { w: LINE, ..outer },
            Rect { x: right, w: LINE, ..outer },
        ];
        for (piece, line) in pieces.lines.iter_mut().zip(lines) {
            let at = overlap(here, line).map(local);
            piece.put(at.unwrap_or_default(), white(frame * 0.95).filter(|_| at.is_some()));
        }

        let grips = frame * self.handles.value.clamp(0.0, 1.0);
        let (middle_x, middle_y) = (hole.x + hole.w / 2.0, hole.y + hole.h / 2.0);
        let (far_x, far_y) = (hole.x + hole.w, hole.y + hole.h);
        let spots = [
            (hole.x, hole.y),
            (far_x, hole.y),
            (hole.x, far_y),
            (far_x, far_y),
            (middle_x, hole.y),
            (middle_x, far_y),
            (hole.x, middle_y),
            (far_x, middle_y),
        ];
        for (at, (piece, (x, y))) in pieces.knobs.iter_mut().zip(spots).enumerate() {
            let cramped = at >= 4 && if at < 6 { hole.w < 70.0 } else { hole.h < 70.0 };
            let knob = Rect { x: x - KNOB / 2.0, y: y - KNOB / 2.0, w: KNOB, h: KNOB };
            let shown = level(grips) > 0 && !cramped && overlap(here, knob).is_some();
            piece.put(local(knob), Some(self.knobs[level(grips)].wl_buffer()).filter(|_| shown));
        }

        let size = self.size.value.clamp(0.0, 1.0);
        let corner = Rect { x: hole.x, y: hole.y, w: 1.0, h: 1.0 };
        if size > 0.0 && overlap(here, corner).is_some() {
            let text = format!("{} × {}", (hole.w * screen.scale).round(), (hole.h * screen.scale).round());
            let above = hole.y - here.y - LABEL.1 - 10.0;
            let y = if above < 4.0 { hole.y - here.y + 12.0 } else { above };
            let x = (hole.x - here.x).clamp(4.0, here.w - LABEL.0 - 4.0);
            pieces.label.place.set_position(x.round() as i32, y.round() as i32);
            let look = Some((text, level(size) as u8));
            if pieces.label_drawn != look {
                let label = &pieces.label;
                let painter = &self.painter;
                let (text, _) = look.as_ref().unwrap();
                onto(&mut self.pool, &label.surface, &label.viewport, LABEL, screen.scale, |canvas| {
                    let w = painter.measure(text, 13.0) + 24.0;
                    render::panel(canvas, Rect { x: 0.0, y: 0.0, w, h: LABEL.1 }, 10.0, size, screen.scale);
                    painter.text(canvas, text, (12.0, 20.0), 13.0, (TEXT, size), screen.scale);
                });
                pieces.label_drawn = look;
            }
            pieces.label.surface.commit();
        } else if pieces.label_drawn.take().is_some() {
            pieces.label.surface.attach(None, 0, 0);
            pieces.label.surface.commit();
        }

        if let Some(swing) = &screen.bar {
            pieces.bar.place.set_position(bar_x as i32, bar_y as i32);
            let (painter, look, pose, below) = (&self.painter, &self.bar, swing.pose(), screen.below.as_ref());
            let room = (bar::WIDTH, bar::HEIGHT);
            onto(&mut self.pool, &pieces.bar.surface, &pieces.bar.viewport, room, screen.scale, |canvas| {
                look.paint(painter, canvas, pose, below, screen.scale);
            });
            pieces.bar.surface.commit();
            pieces.bar_drawn = true;
        } else if std::mem::take(&mut pieces.bar_drawn) {
            pieces.bar.surface.attach(None, 0, 0);
            pieces.bar.surface.commit();
        }

        let surface = layer.wl_surface();
        if moving {
            surface.frame(&self.qh, FrameCallbackData(surface.clone()));
            screen.waiting_frame = true;
        }
        layer.commit();
    }

    fn is_over(&self) -> bool {
        match &self.phase {
            Phase::Choosing => false,
            Phase::Leaving | Phase::Saving(_) => self.at_rest(),
        }
    }

    fn bar_spot(&self, index: usize, x: f32, y: f32) -> (f32, f32) {
        let (left, top) = self.bar_place(index);
        (x - left, y - top)
    }

    pub(super) fn moved(&mut self, index: usize, x: f32, y: f32) {
        if !matches!(self.phase, Phase::Choosing) {
            return;
        }
        let here = self.screens[index].place;
        let (across, down) = (here.x + x, here.y + y);
        if self.area.is_held() {
            self.area.drag(across, down);
        } else {
            self.active = index;
        }
        let (bx, by) = self.bar_spot(index, x, y);
        self.over_bar = !self.area.is_held() && self.bar.covers(bx, by);
        self.bar.point(Some((bx, by)).filter(|_| self.over_bar), self.pressed);
        self.point_with(match self.area.grip(across, down) {
            _ if self.over_bar => CursorIcon::Default,
            _ if self.bar.mode() == Mode::Screen => CursorIcon::Pointer,
            Grip::Outside => CursorIcon::Crosshair,
            Grip::Inside => CursorIcon::Move,
            Grip::Edge(Side::Middle, _) => CursorIcon::NsResize,
            Grip::Edge(_, Side::Middle) => CursorIcon::EwResize,
            Grip::Edge(a, b) if a == b => CursorIcon::NwseResize,
            Grip::Edge(..) => CursorIcon::NeswResize,
        });
        self.refresh();
    }

    fn point_with(&self, icon: CursorIcon) {
        if let Some(pointer) = &self.pointer {
            let _ = pointer.set_cursor(&self.connection, icon);
        }
    }

    pub(super) fn pressed(&mut self, index: usize, x: f32, y: f32) {
        if !matches!(self.phase, Phase::Choosing) {
            return;
        }
        let (bx, by) = self.bar_spot(index, x, y);
        if self.over_bar {
            self.pressed = self.bar.hit(bx, by);
            self.bar.point(Some((bx, by)), self.pressed);
        } else if self.bar.mode() == Mode::Area {
            let here = self.screens[index].place;
            self.area.press(here.x + x, here.y + y);
        }
        self.refresh();
    }

    pub(super) fn released(&mut self, index: usize, x: f32, y: f32) {
        if !matches!(self.phase, Phase::Choosing) {
            return;
        }
        let (bx, by) = self.bar_spot(index, x, y);
        let pressed = self.pressed.take();
        if self.area.is_held() {
            self.area.release();
        } else if let Some(button) = pressed {
            if self.bar.hit(bx, by) == pressed {
                self.push(button);
            }
        } else if self.bar.mode() == Mode::Screen && !self.over_bar {
            self.shoot();
        }
        self.moved(index, x, y);
        self.refresh();
    }

    fn push(&mut self, button: Button) {
        match button {
            Button::Film(on) => self.bar.film(on),
            Button::Sound => self.bar.toggle_sound(),
            Button::Choose(mode) => self.choose(mode),
            Button::Shoot => self.shoot(),
            Button::Close => self.leave(),
        }
    }

    fn choose(&mut self, mode: Mode) {
        self.bar.choose(mode);
        if mode == Mode::Window {
            let sound = self.bar.sound();
            self.choice = if self.bar.filming() { Choice::FilmWindow { sound } } else { Choice::Window };
            self.leave();
        }
    }

    fn leave(&mut self) {
        self.phase = Phase::Leaving;
        self.veil.to(0.0);
        self.refresh();
    }

    fn request(&self, area: Rect) -> Option<Request> {
        let shared = |screen: &&Screen| overlap(screen.place, area).map_or(0.0, |shared| shared.w * shared.h);
        let screen = self.screens.iter().max_by(|a, b| shared(a).total_cmp(&shared(b)))?;
        let (_, width, height, _) = screen.spec?;
        let (place, scale) = (screen.place, screen.scale);
        let inside = ((area.x - place.x) * scale, (area.y - place.y) * scale, area.w * scale, area.h * scale);
        let output = self.outputs.info(&screen.output)?.name?;
        let what = What::Screen { output, part: Part::cut(inside, (width as i32, height as i32)) };
        Some(Request { what, sound: self.bar.sound() })
    }

    fn shoot(&mut self) {
        let Some(area) = self.wanted().or(self.screens.get(self.active).map(|screen| screen.place)) else { return };
        if self.bar.filming() {
            self.choice = self.request(area).map_or(Choice::Nothing, Choice::Film);
            return self.leave();
        }
        let mut shots = Vec::new();
        for screen in self.screens.iter_mut().filter(|screen| overlap(screen.place, area).is_some()) {
            let (Some(still), Some((_, width, height, stride))) = (&mut screen.picture, screen.spec) else { continue };
            if let Some(pixels) = from_screen(still.memory.mmap(), width, height, stride) {
                shots.push(Shot { place: screen.place, pixels });
            }
        }
        let saving = std::thread::spawn(move || {
            save::shutter();
            save::keep(&crop(&shots, area).ok_or("the selected area is empty")?)
        });
        for (spring, value) in self.hole.iter_mut().zip([area.x, area.y, area.w, area.h]) {
            spring.to(value);
            spring.snap();
        }
        self.phase = Phase::Saving(Some(saving));
        self.flash = Spring::new(0.75, 14.0);
        self.flash.to(0.0);
        self.veil.to(0.0);
        self.refresh();
    }

    pub(super) fn key(&mut self, key: Keysym) {
        if !matches!(self.phase, Phase::Choosing) {
            return;
        }
        let copy = self.modifiers.ctrl && matches!(key, Keysym::c | Keysym::C);
        match key {
            _ if copy => self.shoot(),
            Keysym::Return | Keysym::KP_Enter | Keysym::space => self.shoot(),
            Keysym::Escape => self.leave(),
            Keysym::v => self.bar.film(!self.bar.filming()),
            Keysym::s => self.choose(Mode::Area),
            Keysym::c => self.choose(Mode::Screen),
            Keysym::w => self.choose(Mode::Window),
            _ => return,
        }
        self.refresh();
    }
}
