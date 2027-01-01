mod backdrops;
mod bars;
mod blur;
mod clips;
mod docks;
mod edges;
mod film;
mod flaps;
mod handlers;
mod idle;
mod launcher;
mod night;
mod notes;
mod pace;
mod panels;
mod peek;
mod preview;
mod projector;
mod tray;

use crate::{
    alerts::Voice,
    apps::{self, Apps},
    bar::Bar,
    canvas::{self, Quiet},
    config::{self, Config},
    dock, flip, floating, icons, kdl,
    launcher::{BUTTON, BUTTON_ICON, BUTTON_NAME},
    message::{self, Message},
    minimize,
    mode::Mode as WindowMode,
    niri::{self, Socket, State, Window},
    osd::{Kind, Osd},
    picker::Picker,
    project::Tile,
    render::{Look, Painter},
    system::{gsettings, look, sound_file},
};
use backdrops::{Backdrop, Loaded, Scene};
use bars::Status;
use calloop::{
    EventLoop, Interest, LoopHandle, Mode, PostAction, RegistrationToken,
    channel::{Event, Sender, channel},
    generic::Generic,
    timer::{TimeoutAction, Timer},
};
use calloop_wayland_source::WaylandSource;
use clips::ClipShelf;
use docks::{Catcher, Dock};
use edges::Edge;
use film::Filming;
use flaps::AnyFlap;
use handlers::ScaleOf;
use launcher::{Fetched, Shelf};
use notes::Notes;
use panels::{Moment, Panel};
use peek::Peeks;
use preview::Preview;
use projector::Mirror;
use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
use serde_json::json;
use smithay_client_toolkit::{
    compositor::CompositorState,
    output::OutputState,
    reexports::{
        client::{
            Connection, QueueHandle,
            globals::registry_queue_init,
            protocol::{wl_keyboard::WlKeyboard, wl_output::WlOutput, wl_surface::WlSurface},
        },
        protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
        protocols::wp::{
            alpha_modifier::v1::client::wp_alpha_modifier_v1::WpAlphaModifierV1,
            fractional_scale::v1::client::{
                wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, wp_fractional_scale_v1::WpFractionalScaleV1,
            },
            viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
        },
    },
    registry::RegistryState,
    seat::{SeatState, pointer::ThemedPointer},
    shell::{WaylandSurface, wlr_layer::LayerShell},
    shm::{Shm, slot::SlotPool},
};
use std::{
    collections::{HashMap, HashSet},
    error::Error,
    io::{ErrorKind, Read},
    os::unix::net::{UnixDatagram, UnixStream},
    path::{Path, PathBuf},
    time::Duration,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn run() -> Result<()> {
    let lock = std::fs::File::create(message::runtime_file("lock"))?;
    if lock.try_lock().is_err() {
        return Err("niri-shell is already running".into());
    }

    let socket = Socket::from_env()?;
    let events = socket.events()?;
    events.set_nonblocking(true)?;

    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init(&connection)?;
    let qh = queue.handle();
    let mut event_loop: EventLoop<Shell> = EventLoop::try_new()?;
    let handle = event_loop.handle();
    WaylandSource::new(connection.clone(), queue).insert(handle.clone())?;

    let mut pending = Vec::new();
    handle.insert_source(Generic::new(events, Interest::READ, Mode::Level), move |_, stream, shell: &mut Shell| {
        shell.read_events(unsafe { stream.get_mut() }, &mut pending)
    })?;

    let _ = std::fs::remove_file(message::mailbox());
    let mail = UnixDatagram::bind(message::mailbox())?;
    mail.set_nonblocking(true)?;
    handle.insert_source(Generic::new(mail, Interest::READ, Mode::Level), |_, mail, shell: &mut Shell| {
        let mut bytes = vec![0; LONGEST_MESSAGE];
        while let Ok(read) = mail.recv(&mut bytes) {
            match Message::parse(&bytes[..read]) {
                Some(Message::Level(level)) => {
                    shell.bar_level(level);
                    shell.show_gauge(level.into());
                    if level.kind == Kind::Speaker && !level.muted {
                        shell.chirp();
                    }
                }
                Some(Message::Shine(step)) => shell.shine(step),
                Some(Message::Shone { output, percent }) => shell.shone(&output, percent),
                Some(Message::Project) => shell.project(),
                Some(Message::Apps) => shell.toggle_launcher(shell.here()),
                Some(Message::Clipboard) => shell.toggle_clips(),
                Some(Message::Power) => shell.power_menu(),
                Some(Message::Look) => shell.new_look(),
                Some(Message::MirrorLost) => shell.mirror_lost(),
                Some(Message::Preview { config, before, from }) => shell.try_out(*config, before, from),
                Some(Message::PreviewOver) => shell.preview_over(),
                Some(Message::Capturing(now)) => shell.lend_keyboard(now),
                Some(Message::Film(request)) => shell.film(&request),
                Some(Message::FilmKey) => shell.film_key(),
                Some(Message::Locking) => shell.make_way(),
                None => eprintln!("unknown message"),
            }
        }
        Ok(PostAction::Continue)
    })?;

    let config_path = config::path();
    let config = Config::load(&config_path, first_config);
    if !config_path.exists() {
        config.save(&config_path)?;
    }
    watch_config(&config_path, &handle)?;

    let (loaded, pictures) = channel();
    handle.insert_source(pictures, |event, _, shell: &mut Shell| {
        if let Event::Msg(picture) = event {
            shell.picture_ready(picture);
        }
    })?;

    let (fetched, app_icons) = channel();
    handle.insert_source(app_icons, |event, (), shell: &mut Shell| {
        if let Event::Msg(icon) = event {
            shell.fetched(icon);
        }
    })?;

    let shm = Shm::bind(&globals, &qh)?;
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?);
    let data = apps::data_dirs(&home);
    let app_dirs = apps::folders(&home);
    let mut icon_roots: Vec<PathBuf> = data.iter().map(|d| d.join("icons")).collect();
    icon_roots.push(home.join(".icons"));
    icon_roots.push("/usr/share/pixmaps".into());

    let idle = idle::Idle::bind(&globals, &qh);
    let lamp = night::Lamp::bind(&globals, &qh);
    let alpha: Option<WpAlphaModifierV1> = globals.bind(&qh, 1..=1, Quiet).ok();
    flip::compositor_fades(alpha.is_some());
    let mut shell = Shell {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        seats: SeatState::new(&globals, &qh),
        compositor: CompositorState::bind(&globals, &qh)?,
        layers: LayerShell::bind(&globals, &qh)?,
        viewporter: globals.bind(&qh, 1..=1, Quiet)?,
        fractions: globals.bind(&qh, 1..=1, Quiet)?,
        blur: globals.bind(&qh, 1..=1, Quiet).ok(),
        alpha,
        pool: SlotPool::new(4096, &shm)?,
        shm,
        connection,
        qh,
        handle: handle.clone(),
        super_alone: socket.knows_release(),
        socket,
        niri: State::default(),
        settled: HashSet::new(),
        mode: WindowMode::default(),
        written_mode: None,
        mode_waiting: false,
        visit_waiting: false,
        apps: Apps::scan(&app_dirs),
        app_dirs,
        icon_theme: gsettings(INTERFACE, "icon-theme"),
        icon_roots,
        looks: HashMap::new(),
        painter: Painter { font: canvas::font(&config.dock.font), tint: config.bar.solid, ..Painter::default() },
        saved: config.clone(),
        preview: None,
        config,
        config_path,
        motion: gsettings(INTERFACE, "enable-animations") != "false",
        docks: Vec::new(),
        bars: Vec::new(),
        flaps: Vec::new(),
        status: Status::default(),
        notes: Notes::default(),
        idle,
        lamp,
        catchers: Vec::new(),
        backdrops: Vec::new(),
        edges: Vec::new(),
        scenes: Vec::new(),
        loaded,
        shelf: Shelf::default(),
        clips: ClipShelf::default(),
        filming: Filming::default(),
        fetched,
        level: None,
        level_timer: None,
        picker: None,
        peeks: Peeks::default(),
        capturing: false,
        ctrl: false,
        wish: None,
        super_held: false,
        mirror: None,
        rescued: Vec::new(),
        chirp: Voice::default(),
        ring: Voice::default(),
        chirp_file: sound_file("audio-volume-change"),
        pointer: None,
        keyboard: None,
        exit: false,
    };

    shell.watch_status(&handle)?;
    shell.follow_idle();
    crate::system::privacy::keep_the_bin_tidy();
    std::thread::Builder::new().name("guard".into()).spawn(crate::lock::guard::watch)?;
    shell.follow_night();
    shell.fetch_icons();

    let mut ended = Ok(());
    while ended.is_ok() && !shell.exit {
        ended = event_loop.dispatch(None, &mut shell);
    }
    let _ = std::fs::remove_file(message::mailbox());
    config::write_whole(&mode_file(), &kdl::write_mode(shell.config.windows.floating, false))?;
    drop(lock);
    Ok(ended?)
}

fn mode_file() -> PathBuf {
    config::dir().join("niri").join(kdl::MODE_FILE)
}

const INTERFACE: &str = "org.gnome.desktop.interface";
const LONGEST_MESSAGE: usize = 1 << 16;
const RESIZE_TIME: Duration = Duration::from_millis(400);
const MODE_TIME: Duration = Duration::from_millis(150);
const VISIT_TIME: Duration = Duration::from_millis(600);

fn first_config() -> Config {
    let dark = gsettings(INTERFACE, "color-scheme").contains("dark");
    let picture = if dark { "picture-uri-dark" } else { "picture-uri" };
    Config {
        pinned: config::parse_favorites(&gsettings("org.gnome.shell", "favorite-apps")),
        wallpaper: config::parse_picture(&gsettings("org.gnome.desktop.background", picture)),
        input: crate::input::Input::from_gnome(gsettings),
        night: crate::night::Night::from_gnome(gsettings),
        ..Config::default()
    }
}

fn watch_config(path: &Path, handle: &LoopHandle<'static, Shell>) -> Result<()> {
    let dir = path.parent().ok_or("no configuration folder")?;
    let watch = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
    inotify::add_watch(&watch, dir, WatchFlags::MOVED_TO | WatchFlags::CLOSE_WRITE)?;
    handle.insert_source(Generic::new(watch, Interest::READ, Mode::Level), |_, watch, shell: &mut Shell| {
        let mut events = [0; 4096];
        while rustix::io::read(&**watch, &mut events).is_ok_and(|read| read > 0) {}
        if let Some(config) = Config::read(&shell.config_path) {
            shell.keep(config);
        }
        Ok(PostAction::Continue)
    })?;
    Ok(())
}

struct Fit {
    viewport: WpViewport,
    fraction: WpFractionalScaleV1,
}

impl Drop for Fit {
    fn drop(&mut self) {
        self.viewport.destroy();
        self.fraction.destroy();
    }
}

struct Shell {
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    compositor: CompositorState,
    layers: LayerShell,
    viewporter: WpViewporter,
    fractions: WpFractionalScaleManagerV1,
    blur: Option<ExtBackgroundEffectManagerV1>,
    alpha: Option<WpAlphaModifierV1>,
    pool: SlotPool,
    shm: Shm,
    connection: Connection,
    qh: QueueHandle<Shell>,
    handle: LoopHandle<'static, Shell>,
    super_alone: bool,
    socket: Socket,
    niri: State,
    settled: HashSet<u64>,
    mode: WindowMode,
    written_mode: Option<bool>,
    mode_waiting: bool,
    visit_waiting: bool,
    apps: Apps,
    app_dirs: Vec<PathBuf>,
    icon_theme: String,
    icon_roots: Vec<PathBuf>,
    looks: HashMap<String, Look>,
    painter: Painter,
    config: Config,
    saved: Config,
    preview: Option<Preview>,
    config_path: PathBuf,
    motion: bool,
    docks: Vec<Dock>,
    bars: Vec<Panel<Bar>>,
    flaps: Vec<Panel<AnyFlap>>,
    status: Status,
    notes: Notes,
    idle: idle::Idle,
    lamp: night::Lamp,
    catchers: Vec<Catcher>,
    backdrops: Vec<Backdrop>,
    edges: Vec<Edge>,
    scenes: Vec<Scene>,
    loaded: Sender<Loaded>,
    shelf: Shelf,
    clips: ClipShelf,
    filming: Filming,
    fetched: Sender<Fetched>,
    level: Option<Panel<Osd>>,
    level_timer: Option<RegistrationToken>,
    picker: Option<Panel<Picker>>,
    peeks: Peeks,
    capturing: bool,
    ctrl: bool,
    wish: Option<Tile>,
    super_held: bool,
    mirror: Option<Mirror>,
    rescued: Vec<String>,
    chirp: Voice,
    ring: Voice,
    chirp_file: Option<PathBuf>,
    pointer: Option<ThemedPointer>,
    keyboard: Option<WlKeyboard>,
    exit: bool,
}

impl Shell {
    fn read_events(&mut self, stream: &mut UnixStream, pending: &mut Vec<u8>) -> std::io::Result<PostAction> {
        let mut chunk = [0; 8192];
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => {
                    self.exit = true;
                    return Ok(PostAction::Remove);
                }
                Ok(n) => pending.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        let mut changed = false;
        if let Some(end) = pending.iter().rposition(|b| *b == b'\n') {
            for line in pending.drain(..=end).collect::<Vec<u8>>().split(|b| *b == b'\n') {
                let Ok(line) = std::str::from_utf8(line) else { continue };
                changed |= self.niri.apply(line);
                if line.starts_with("{\"WindowMinimizeRequested\"") {
                    for (name, args) in minimize::hide(&self.niri, niri::wants_away(line)) {
                        self.socket.act(name, args);
                    }
                }
                if line.starts_with("{\"WindowsChanged\"") {
                    self.settled = self.niri.windows.iter().filter(|w| w.is_floating).map(|w| w.id).collect();
                }
            }
            self.settle_new_windows();
            self.follow_mode();
            self.open_visited_stores();
            self.keep_in_sight();
        }
        if changed {
            self.sync();
        } else {
            self.dodge();
        }
        self.follow_peek();
        Ok(PostAction::Continue)
    }

    fn is_loose(&mut self) -> bool {
        let default = self.config.windows.floating;
        let mut mode = std::mem::take(&mut self.mode);
        let room = |window: &Window| self.niri.output_of(window).and_then(|name| self.room(name));
        mode.follow(&self.niri, room, self.written_mode.unwrap_or(default));
        self.mode = mode;
        self.mode.is_loose(&self.niri, default)
    }

    fn follow_mode(&mut self) {
        if Some(self.is_loose()) == self.written_mode || self.mode_waiting {
            return;
        }
        let wait = if self.written_mode.is_some() { MODE_TIME } else { Duration::ZERO };
        let timer = self.handle.insert_source(Timer::from_duration(wait), |_, _, shell: &mut Shell| {
            shell.mode_waiting = false;
            shell.write_mode();
            TimeoutAction::Drop
        });
        self.mode_waiting = timer.is_ok();
    }

    fn open_visited_stores(&mut self) {
        let seen = minimize::visited(&self.niri);
        if seen.is_empty() || self.visit_waiting {
            return;
        }
        let timer = self.handle.insert_source(Timer::from_duration(VISIT_TIME), move |_, _, shell: &mut Shell| {
            shell.visit_waiting = false;
            if minimize::visited(&shell.niri) == seen {
                shell.act_all(seen.clone());
            } else {
                shell.open_visited_stores();
            }
            TimeoutAction::Drop
        });
        self.visit_waiting = timer.is_ok();
    }

    fn write_mode(&mut self) {
        let loose = self.is_loose();
        if self.written_mode == Some(loose) {
            return;
        }
        match config::write_whole(&mode_file(), &kdl::write_mode(loose, self.super_alone)) {
            Ok(()) => {
                self.written_mode = Some(loose);
                self.socket.act("LoadConfigFile", json!({}));
            }
            Err(error) => eprintln!("could not write {}: {error}", kdl::MODE_FILE),
        }
    }

    fn settle_new_windows(&mut self) {
        let floating = |w: &&Window| w.is_floating && w.layout.tile_pos_in_workspace_view.is_some();
        self.settled.retain(|id| self.niri.windows.iter().any(|w| w.id == *id && w.is_floating));
        let fresh = self.niri.windows.iter().filter(floating).filter(|w| !self.settled.contains(&w.id));
        for id in fresh.map(|w| w.id).collect::<Vec<_>>() {
            self.settled.insert(id);
            let window = self.niri.windows.iter().find(|w| w.id == id);
            let Some(screen) = window.and_then(|w| self.niri.output_of(w)).and_then(|name| self.screen(name)) else {
                continue;
            };
            if floating::fills_screen(&self.niri, id, screen) {
                let _ = self.handle.insert_source(Timer::from_duration(RESIZE_TIME), move |_, _, shell: &mut Shell| {
                    if floating::fills_screen(&shell.niri, id, screen) {
                        shell.shrink(id);
                    }
                    TimeoutAction::Drop
                });
            } else if let Some((x, y)) = floating::free_spot(&self.niri, id, screen) {
                let spot = json!({ "id": id, "x": { "SetFixed": x }, "y": { "SetFixed": y } });
                self.socket.act("MoveFloatingWindow", spot);
            }
        }
    }

    fn shrink(&self, id: u64) {
        self.socket.act("SetWindowWidth", json!({ "id": id, "change": { "SetProportion": 70.0 } }));
        self.socket.act("SetWindowHeight", json!({ "id": id, "change": { "SetProportion": 75.0 } }));
        self.socket.act("CenterWindow", json!({ "id": id }));
    }

    fn screen(&self, name: &str) -> Option<(f64, f64)> {
        let infos = self.outputs.outputs().filter_map(|o| self.outputs.info(&o));
        let (w, h) = infos.filter(|i| i.name.as_deref() == Some(name)).find_map(|i| i.logical_size)?;
        Some((w.into(), h.into()))
    }

    fn sync(&mut self) {
        for index in 0..self.docks.len() {
            let output = self.docks[index].name.clone();
            let reach = (!self.config.dock.only_main).then_some(output.as_str());
            let mut items = dock::items(&self.config.pinned, &self.apps, &self.niri, reach);
            if self.config.dock.apps_button {
                items.push(dock::Item { id: BUTTON.into(), pinned: true, ..dock::Item::default() });
            }
            for item in &items {
                self.ensure_look(&item.id);
            }
            self.docks[index].stale |= self.docks[index].view.sync(items);
            self.update_shown(index);
            self.refresh(index);
        }
        self.sync_bars();
    }

    fn ensure_look(&mut self, id: &str) {
        if self.looks.contains_key(id) {
            return;
        }
        let scale = self.docks.iter().map(|d| d.scale).fold(1.0, f32::max);
        let size = (self.config.dock.icon * 1.2 * scale).ceil() as u32;
        if id == BUTTON {
            let look = Look { name: niri_shell_tongue::say(BUTTON_NAME).into(), icon: icons::drawn(BUTTON_ICON, size) };
            self.looks.insert(id.to_owned(), look);
            return;
        }
        if self.apps.resolve(id).is_none() {
            self.rescan();
        }
        let app = self.apps.resolve(id);
        let icon_name = app.map_or(id, |a| &a.icon);
        let icon = icons::find(&self.icon_roots, &self.icon_theme, icon_name, size).and_then(|p| icons::load(&p, size));
        let name = app.map_or_else(|| id.to_owned(), |a| a.name.clone());
        self.looks.insert(id.to_owned(), Look { name, icon });
    }

    fn rescan(&mut self) {
        self.apps = Apps::scan(&self.app_dirs);
    }

    fn new_look(&mut self) {
        let look = look::Look::read().unwrap_or_default();
        self.motion = look.animations;
        self.icon_theme = look.icons;
        self.looks.clear();
        self.forget_icons();
        self.follow_tray();
        self.restyle_docks();
    }

    fn adopt(&mut self, config: Config) {
        if config == self.config {
            return;
        }
        let old = std::mem::replace(&mut self.config, config);
        if self.config.language != old.language {
            self.config.language.speak();
            self.looks.clear();
            self.tell_clock();
            self.tell_facts();
        }
        self.follow_idle();
        self.follow_night();
        self.painter.tint = self.config.bar.solid;
        let style = &self.config.dock;
        if style.font != old.dock.font {
            self.painter.font = canvas::font(&style.font);
        }
        if style.icon != old.dock.icon {
            self.looks.clear();
        }
        let restyled = *style != old.dock;
        if restyled {
            self.restyle_docks();
        }
        if self.config.bar != old.bar || self.config.dock.font != old.dock.font {
            self.follow_accounts();
            self.follow_tray();
            self.follow_bars();
            self.tell_clock();
        }
        if self.config.world != old.world {
            self.tell_clock();
            self.tell_flaps();
        }
        if restyled || self.config.windows != old.windows || self.config.bar != old.bar {
            self.resize_edges();
        }
        if self.config.wallpaper != old.wallpaper {
            self.fill_backdrops();
        }
        if self.config.dock.only_main != old.dock.only_main || self.config.outputs != old.outputs {
            self.rehost();
        }
        self.follow_displays();
        self.sync();
        self.follow_mode();
    }

    fn is_host(&self, only_main: bool, output: &str) -> bool {
        let lit = || self.docks.iter().map(|dock| dock.name.clone()).collect::<Vec<_>>();
        !only_main || self.config.main_among(&lit()) == Some(output)
    }

    fn rehost(&mut self) {
        self.follow_bars();
        self.resize_edges();
        self.dodge();
    }

    fn add_output(&mut self, output: WlOutput) {
        let Some(name) = self.outputs.info(&output).and_then(|i| i.name) else { return };
        if self.docks.iter().all(|d| d.output != output) {
            self.follow_night();
            self.add_backdrop(output.clone());
            self.add_edges(&output, &name);
            self.add_dock(output, name);
            self.rehost();
            self.displays_changed();
        }
    }

    fn fit(&self, surface: &WlSurface) -> Fit {
        Fit {
            viewport: self.viewporter.get_viewport(surface, &self.qh, Quiet),
            fraction: self.fractions.get_fractional_scale(surface, &self.qh, ScaleOf(surface.clone())),
        }
    }

    fn rescaled(&mut self, surface: &WlSurface, scale: f32) {
        if let Some(index) = self.dock_of(surface) {
            if self.docks[index].scale != scale {
                self.docks[index].scale = scale;
                self.docks[index].stale = true;
                self.looks.clear();
                self.sync();
            }
        } else if let Some(backdrop) = self.backdrops.iter_mut().find(|b| b.layer.wl_surface() == surface) {
            backdrop.scale = scale;
            self.fill_backdrops();
        } else {
            self.panel_moment(surface, Moment::Rescaled(scale));
        }
    }
}
