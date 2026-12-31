use super::{
    hands::Taking,
    video::{Card, Picture, Shape},
};
use crate::{
    anim::Spring,
    canvas::{self, Quiet},
    piece::{Cutter, Piece},
    project,
    system::gsettings,
    view::Rect,
};
use calloop::{
    EventLoop, Interest, LoopHandle, Mode, PostAction,
    generic::Generic,
    timer::{TimeoutAction, Timer},
};
use calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::{
    compositor::{CompositorState, FrameCallbackData},
    dmabuf::{DmabufFeedback, DmabufState},
    output::OutputState,
    reexports::{
        client::{
            Connection, QueueHandle,
            globals::registry_queue_init,
            protocol::{wl_buffer::WlBuffer, wl_output::WlOutput, wl_surface::WlSurface},
        },
        protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
        protocols_wlr::screencopy::v1::client::{
            zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1, zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
        },
    },
    registry::RegistryState,
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface},
    },
    shm::{
        Shm,
        slot::{Buffer, SlotPool},
    },
    subcompositor::SubcompositorState,
};
use std::{
    error::Error,
    io::Read,
    time::{Duration, Instant},
};

const LEVELS: usize = 48;
const PICTURES: usize = 4;
const MOST_FAILURES: u32 = 20;
const RETRY: Duration = Duration::from_millis(100);
const LONGEST_FRAME: f32 = 1.0 / 30.0;
const FIRST_FRAME: f32 = 1.0 / 144.0;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Screen {
    layer: LayerSurface,
    viewport: WpViewport,
    back: Piece,
    picture: Piece,
    curtain: Piece,
    size: Option<(f32, f32)>,
    waiting_frame: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Covering,
    Showing,
    Leaving,
    Uncovering,
}

pub struct App {
    pub(super) registry: RegistryState,
    pub(super) outputs: OutputState,
    pub(super) shm: Shm,
    pub(super) dmabuf: DmabufState,
    compositor: CompositorState,
    copier: ZwlrScreencopyManagerV1,
    pool: SlotPool,
    qh: QueueHandle<Self>,
    handle: LoopHandle<'static, Self>,
    card: Option<Card>,
    source: Option<WlOutput>,
    screens: Vec<Screen>,
    blacks: Vec<Buffer>,
    pub(super) shape: Option<Shape>,
    drawn: Option<Shape>,
    pictures: Vec<Picture>,
    taking: Option<usize>,
    newest: Option<usize>,
    starved: bool,
    failures: u32,
    curtain: Spring,
    phase: Phase,
    motion: bool,
    last_step: Option<Instant>,
    ended: Option<std::result::Result<(), String>>,
}

pub fn run(source: &str, targets: &[String]) -> Result<()> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init(&connection)?;
    let qh = queue.handle();
    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    let shm = Shm::bind(&globals, &qh)?;
    let mut app = App {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        dmabuf: DmabufState::new(&globals, &qh),
        compositor: CompositorState::bind(&globals, &qh)?,
        copier: globals.bind(&qh, 3..=3, Quiet)?,
        pool: SlotPool::new(4096, &shm)?,
        shm,
        qh: qh.clone(),
        handle: event_loop.handle(),
        card: None,
        source: None,
        screens: Vec::new(),
        blacks: Vec::new(),
        shape: None,
        drawn: None,
        pictures: Vec::new(),
        taking: None,
        newest: None,
        starved: false,
        failures: 0,
        curtain: Spring::new(0.0, 22.0),
        phase: Phase::Covering,
        motion: gsettings("org.gnome.desktop.interface", "enable-animations") != "false",
        last_step: None,
        ended: None,
    };
    queue.roundtrip(&mut app)?;
    queue.roundtrip(&mut app)?;
    let subcompositor = SubcompositorState::bind(app.compositor.wl_compositor().clone(), &globals, &qh)?;
    app.open(source, targets, &subcompositor, &LayerShell::bind(&globals, &qh)?, &globals.bind(&qh, 1..=1, Quiet)?)?;
    app.dmabuf.get_default_feedback(&qh)?;

    let handle = event_loop.handle();
    WaylandSource::new(connection, queue).insert(handle.clone())?;
    handle.insert_source(Generic::new(std::io::stdin(), Interest::READ, Mode::Level), |_, stdin, app: &mut App| {
        let mut bytes = [0; 64];
        let more = unsafe { stdin.get_mut() }.read(&mut bytes).is_ok_and(|read| read > 0);
        if !more {
            app.leave();
        }
        Ok(if more { PostAction::Continue } else { PostAction::Remove })
    })?;
    loop {
        event_loop.dispatch(None, &mut app)?;
        if let Some(ended) = app.ended.take() {
            return ended.map_err(Into::into);
        }
    }
}

impl App {
    fn open(
        &mut self,
        source: &str,
        targets: &[String],
        subcompositor: &SubcompositorState,
        layers: &LayerShell,
        viewporter: &WpViewporter,
    ) -> Result<()> {
        let named = |name: &str| {
            let is = |output: &WlOutput| self.outputs.info(output).is_some_and(|i| i.name.as_deref() == Some(name));
            self.outputs.outputs().find(is)
        };
        self.source = Some(named(source).ok_or_else(|| format!("no display named {source}"))?);
        let targets: Vec<WlOutput> = targets.iter().filter_map(|name| named(name)).collect();
        if targets.is_empty() {
            return Err("no display to mirror to".into());
        }
        for level in 0..=LEVELS {
            let shade = (level * 255 / LEVELS) as u8;
            self.blacks.push(canvas::plain(&mut self.pool, [0, 0, 0, shade])?);
        }
        for output in targets {
            let surface = self.compositor.create_surface(&self.qh);
            let cutter = Cutter { compositor: &self.compositor, subcompositor, viewporter };
            let [back, picture, curtain] = std::array::from_fn(|_| cutter.piece(&surface, &self.qh));
            let viewport = viewporter.get_viewport(&surface, &self.qh, Quiet);
            let name = Some("niri-shell-mirror");
            let layer = layers.create_layer_surface(&self.qh, surface, Layer::Overlay, name, Some(&output));
            layer.set_anchor(Anchor::all());
            layer.set_exclusive_zone(-1);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            layer.commit();
            self.screens.push(Screen { layer, viewport, back, picture, curtain, size: None, waiting_frame: false });
        }
        self.curtain.to(1.0);
        Ok(())
    }

    pub(super) fn ready(&mut self, feedback: &DmabufFeedback) {
        if self.card.is_none() {
            match Card::open(feedback) {
                Ok(card) => {
                    self.card = Some(card);
                    self.take();
                }
                Err(error) => self.ended = Some(Err(error.to_string())),
            }
        }
    }

    fn take(&mut self) {
        if let Some(source) = &self.source {
            self.shape = None;
            self.copier.capture_output(1, source, &self.qh, Taking);
        }
    }

    pub(super) fn copy(&mut self, frame: &ZwlrScreencopyFrameV1) {
        let Some(shape) = self.shape else {
            self.ended = Some(Err("niri did not share the picture through the graphics card".into()));
            return;
        };
        let fresh = self.drawn != Some(shape);
        if fresh && let Err(error) = self.prepare(shape) {
            self.ended = Some(Err(error.to_string()));
            return;
        }
        self.taking = self.unused();
        match self.taking {
            Some(at) if fresh => frame.copy(&self.pictures[at].taken),
            Some(at) => frame.copy_with_damage(&self.pictures[at].taken),
            None => {
                frame.destroy();
                self.starved = true;
            }
        }
    }

    fn unused(&self) -> Option<usize> {
        (0..self.pictures.len()).find(|at| self.newest != Some(*at) && self.pictures[*at].is_free())
    }

    fn prepare(&mut self, shape: Shape) -> Result<()> {
        let card = self.card.as_ref().ok_or("no graphics card yet")?;
        let picture = |_| card.picture(shape, self.screens.len(), &self.dmabuf, &self.qh);
        self.pictures = (0..PICTURES).map(picture).collect::<Result<_>>()?;
        (self.drawn, self.newest) = (Some(shape), None);
        Ok(())
    }

    pub(super) fn taken(&mut self, frame: &ZwlrScreencopyFrameV1) {
        frame.destroy();
        self.failures = 0;
        self.newest = self.taking.take();
        self.show_newest();
        self.refresh();
        self.take();
    }

    pub(super) fn missed(&mut self, frame: &ZwlrScreencopyFrameV1) {
        frame.destroy();
        self.taking = None;
        self.failures += 1;
        if self.failures > MOST_FAILURES {
            self.ended = Some(Err("niri gave no picture of the display".into()));
            return;
        }
        let _ = self.handle.insert_source(Timer::from_duration(RETRY), |_, _, app: &mut App| {
            app.take();
            TimeoutAction::Drop
        });
    }

    pub(super) fn released(&mut self, buffer: &WlBuffer) {
        let mut shown = self.pictures.iter_mut().flat_map(|picture| &mut picture.shown);
        if let Some(shown) = shown.find(|shown| shown.buffer == *buffer) {
            shown.busy = false;
        }
        if self.starved && self.unused().is_some() {
            self.starved = false;
            self.take();
        }
    }

    fn is_covered(&self) -> bool {
        matches!(self.phase, Phase::Showing | Phase::Leaving)
    }

    fn show_newest(&mut self) {
        let covered = self.is_covered();
        let (Some(newest), Some(shape)) = (self.newest.filter(|_| covered), self.drawn) else { return };
        for (screen, shown) in self.screens.iter_mut().zip(&mut self.pictures[newest].shown) {
            if let Some(size) = screen.size {
                shown.busy = true;
                screen.picture.put(project::fit((shape.width, shape.height), size), Some(&shown.buffer));
                screen.layer.commit();
            }
        }
    }

    pub(super) fn sized(&mut self, surface: &WlSurface, width: u32, height: u32) {
        let clear = self.blacks[0].wl_buffer();
        if let Some(screen) = self.screens.iter_mut().find(|screen| screen.layer.wl_surface() == surface) {
            screen.size = Some((width as f32, height as f32));
            screen.viewport.set_destination(width as i32, height as i32);
            surface.attach(Some(clear), 0, 0);
            surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
        }
        self.show_newest();
        self.refresh();
    }

    pub(super) fn framed(&mut self, surface: &WlSurface) {
        if let Some(screen) = self.screens.iter_mut().find(|screen| screen.curtain.surface == *surface) {
            screen.waiting_frame = false;
        }
        self.refresh();
    }

    pub(super) fn closed(&mut self, surface: &WlSurface) {
        self.screens.retain(|screen| screen.layer.wl_surface() != surface);
        if self.screens.is_empty() {
            self.ended = Some(Ok(()));
        }
    }

    pub(super) fn unplugged(&mut self, output: &WlOutput) {
        if self.source.as_ref() == Some(output) {
            self.source = None;
            self.leave();
        }
    }

    fn leave(&mut self) {
        match self.phase {
            Phase::Covering => self.phase = Phase::Uncovering,
            Phase::Showing => self.phase = Phase::Leaving,
            Phase::Leaving | Phase::Uncovering => return,
        }
        self.curtain.to(f32::from(self.phase == Phase::Leaving));
        self.refresh();
    }

    fn turn(&mut self) {
        match self.phase {
            Phase::Covering if self.curtain.resting() && self.newest.is_some() => {
                self.phase = Phase::Showing;
                self.curtain.to(0.0);
                self.show_newest();
            }
            Phase::Leaving if self.curtain.resting() => {
                self.phase = Phase::Uncovering;
                self.curtain.to(0.0);
            }
            Phase::Uncovering if self.curtain.resting() => self.ended = Some(Ok(())),
            _ => {}
        }
    }

    fn refresh(&mut self) {
        if self.screens.iter().any(|screen| screen.waiting_frame || screen.size.is_none()) {
            return;
        }
        let now = Instant::now();
        let dt = self.last_step.map_or(FIRST_FRAME, |last| (now - last).as_secs_f32().min(LONGEST_FRAME));
        if !self.motion {
            self.curtain.snap();
        }
        self.curtain.step(dt);
        self.turn();
        let moving = !self.curtain.resting();
        self.last_step = moving.then_some(now);
        let covered = self.is_covered();
        let level = (self.curtain.value.clamp(0.0, 1.0) * LEVELS as f32).round() as usize;
        for screen in &mut self.screens {
            let (width, height) = screen.size.unwrap_or_default();
            let all = Rect { x: 0.0, y: 0.0, w: width, h: height };
            screen.back.put(all, covered.then(|| self.blacks[LEVELS].wl_buffer()));
            if !covered {
                screen.picture.put(all, None);
            }
            if moving {
                let top = &screen.curtain.surface;
                top.frame(&self.qh, FrameCallbackData(top.clone()));
                screen.waiting_frame = true;
            }
            screen.curtain.put(all, (level > 0 || moving).then(|| self.blacks[level].wl_buffer()));
            screen.curtain.surface.commit();
            screen.layer.commit();
        }
    }
}
