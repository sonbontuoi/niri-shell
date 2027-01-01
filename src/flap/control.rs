use super::{Deed, Flap, Frame, ICON, MARGIN, dots};
use crate::{
    anim::{Fade, Spring, clear},
    bar::{Piece, SILENT},
    glass::Row,
    glide::Glide,
    night::Night,
    osd::{Kind, Level},
    render::{self, CLEAR, LIT, Painter, RED, TEXT, WHITE, rgba},
    sheet::Sheet,
    status::{
        Battery, Blue, Cable, Facts, Link, Net,
        chores::{Chore, Lane},
    },
    system::{
        brightness::Light,
        network,
        power::{self, Mode},
        words,
    },
    view::Rect,
    volume,
};
use niri_shell_tongue::say;
use tiny_skia::PixmapMut;

const PAD: f32 = 16.0;
const WIDTH: f32 = 372.0;
const TALLEST: f32 = 536.0;
const INNER: f32 = WIDTH - PAD * 2.0;
const HALF: f32 = (INNER - GAP) / 2.0;
const CARD: f32 = 58.0;
const MODULE: f32 = CARD * 2.0 + GAP;
const ROUND: f32 = 34.0;
const BUTTON: f32 = 36.0;
const GEARS: f32 = 40.0;
const PILL: f32 = 38.0;
const LEAVE: f32 = 62.0;
const GAP: f32 = 10.0;
const NOTE: f32 = 26.0;
const PULL: f32 = 6.0;
const CORNER: f32 = 18.0;
const ARMED: f32 = 3.0;
const WAIT: f32 = 8.0;
const LET_GO: f32 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bar {
    Speaker,
    Mic,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    Wired,
    Wifi,
    Bluetooth,
    Dark,
    Night,
    Awake,
    Silent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    Lock,
    Suspend,
    LogOut,
    Restart,
    PowerOff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Capture,
    Settings,
    Power,
    Leave(Leave),
    Mute(Bar),
    Track(Bar),
    Tile(Tile),
    More(Tile),
    Mode(Mode),
}

const BARS: [Bar; 3] = [Bar::Speaker, Bar::Mic, Bar::Light];
const LINKS: [Tile; 3] = [Tile::Wired, Tile::Wifi, Tile::Bluetooth];
const SMALL: [Tile; 4] = [Tile::Dark, Tile::Night, Tile::Awake, Tile::Silent];
const LEAVES: [Leave; 5] = [Leave::Lock, Leave::Suspend, Leave::LogOut, Leave::Restart, Leave::PowerOff];
pub const GEAR: &str = "emblem-system-symbolic";
const BUTTONS: [(Spot, &str); 3] =
    [(Spot::Capture, "camera-photo-symbolic"), (Spot::Settings, GEAR), (Spot::Power, "system-shutdown-symbolic")];

pub const SYMBOLS: [&str; 19] = [
    BUTTONS[0].1,
    BUTTONS[1].1,
    BUTTONS[2].1,
    "weather-clear-night-symbolic",
    "system-log-out-symbolic",
    "system-reboot-symbolic",
    "display-brightness-symbolic",
    "network-wireless-offline-symbolic",
    "bluetooth-disabled-symbolic",
    "power-profile-power-saver-symbolic",
    "power-profile-balanced-symbolic",
    "power-profile-performance-symbolic",
    "network-wireless-signal-excellent-symbolic",
    "bluetooth-active-symbolic",
    "night-light-symbolic",
    "view-reveal-symbolic",
    "system-lock-screen-symbolic",
    SILENT,
    "network-wired-symbolic",
];

fn inside(at: Rect, by: f32) -> Rect {
    Rect { x: at.x + by, y: at.y + by, w: at.w - by * 2.0, h: at.h - by * 2.0 }
}

fn round(at: Rect) -> Rect {
    Rect { x: at.x + 12.0, y: at.y + (at.h - ROUND) / 2.0, w: ROUND, h: ROUND }
}

impl Leave {
    fn look(self) -> (&'static str, &'static str) {
        match self {
            Self::Lock => (say!("Lock"), SYMBOLS[16]),
            Self::Suspend => (say!("Suspend"), SYMBOLS[3]),
            Self::LogOut => (say!("Log Out"), SYMBOLS[4]),
            Self::Restart => (say!("Restart"), SYMBOLS[5]),
            Self::PowerOff => (say!("Power Off"), SYMBOLS[2]),
        }
    }

    fn deed(self) -> Deed {
        let order = |what: &str| Deed::Leave(words(&["systemctl", what]));
        match self {
            Self::Lock => Deed::Lock,
            Self::Suspend => order("suspend"),
            Self::LogOut => Deed::LogOut,
            Self::Restart => order("reboot"),
            Self::PowerOff => order("poweroff"),
        }
    }
}

#[derive(Debug)]
struct Slider {
    value: Spring,
    fact: f32,
    held: bool,
    quiet: f32,
    stirred: bool,
    presence: Spring,
    voice: Spring,
    icon: Fade<&'static str>,
}

impl Slider {
    fn new(icon: &'static str) -> Self {
        Self {
            value: Spring::new(0.0, 16.0),
            fact: 0.0,
            held: false,
            quiet: 0.0,
            stirred: false,
            presence: Spring::new(0.0, 18.0),
            voice: Spring::new(1.0, 20.0),
            icon: Fade::new(icon),
        }
    }

    fn tell(&mut self, percent: u32) {
        self.fact = percent.min(100) as f32 / 100.0;
        self.presence.to(1.0);
        if !self.held && self.quiet <= 0.0 {
            self.value.to(self.fact);
        }
    }

    fn put(&mut self, share: f32) {
        self.value = Spring::new(share.clamp(0.0, 1.0), 16.0);
        self.quiet = LET_GO;
        self.stirred = true;
    }

    fn step(&mut self, dt: f32, motion: bool) -> bool {
        let waiting = !self.held && self.quiet > 0.0;
        if waiting {
            self.quiet -= dt;
            if self.quiet <= 0.0 {
                self.value.to(self.fact);
            }
        }
        let mut moving = waiting | std::mem::take(&mut self.stirred) | self.icon.step(dt, motion);
        for spring in [&mut self.value, &mut self.presence, &mut self.voice] {
            if !motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        }
        moving
    }

    fn at_rest(&self) -> bool {
        let still = [&self.value, &self.presence, &self.voice].into_iter().all(Spring::resting);
        still && !self.stirred && (self.held || self.quiet <= 0.0) && self.icon.amount() == 1.0
    }
}

#[derive(Debug)]
struct Plate {
    tile: Tile,
    there: Spring,
    lit: Spring,
    busy: Spring,
    detail: Fade<String>,
    icon: Fade<&'static str>,
    wish: Option<(bool, f32)>,
}

#[derive(Debug, Default)]
struct Known {
    net: Option<Net>,
    blue: Option<Blue>,
    battery: Option<Battery>,
    mode: Option<Mode>,
    dark: bool,
    night: Night,
    awake: bool,
    silent: bool,
    light: Option<Light>,
    levels: [Option<Level>; 2],
}

#[derive(Debug)]
pub struct ControlFlap {
    frame: Frame,
    output: String,
    known: Known,
    sliders: [Slider; 3],
    plates: Vec<Plate>,
    gear: Spring,
    chosen: Option<(Mode, f32)>,
    drawer: Spring,
    armed: Option<(Leave, f32)>,
    arms: [Spring; 5],
    glow: Vec<(Spot, Spring)>,
    over: Option<Spot>,
    glide: Glide,
    note: Fade<String>,
    noted: Spring,
    pressed: Option<(Spot, f32)>,
    hop: f32,
    motion: bool,
}

impl ControlFlap {
    pub fn new(facts: &Facts, output: &str, motion: bool) -> Self {
        let plate = |tile| Plate {
            tile,
            there: Spring::new(0.0, 18.0),
            lit: Spring::new(0.0, 18.0),
            busy: Spring::new(0.0, 16.0),
            detail: Fade::new(String::new()),
            icon: Fade::new(""),
            wish: None,
        };
        let mut flap = Self {
            frame: Frame::new(WIDTH, 0.0, motion),
            output: output.to_owned(),
            known: Known::default(),
            sliders: [Slider::new(""), Slider::new(""), Slider::new(SYMBOLS[6])],
            plates: LINKS.into_iter().chain(SMALL).map(plate).collect(),
            gear: Spring::new(1.0, 20.0),
            chosen: None,
            drawer: Spring::new(0.0, 18.0),
            armed: None,
            arms: [Spring::new(0.0, 20.0); 5],
            glow: Vec::new(),
            over: None,
            glide: Glide::default(),
            note: Fade::new(String::new()),
            noted: Spring::new(0.0, 18.0),
            pressed: None,
            hop: 0.0,
            motion,
        };
        flap.tell(facts);
        flap.gear.snap();
        for slider in &mut flap.sliders {
            slider.presence.snap();
            slider.value.snap();
            slider.icon = Fade::new(slider.icon.now);
            slider.voice.snap();
        }
        for plate in &mut flap.plates {
            plate.there.snap();
            plate.lit.snap();
            plate.detail = Fade::new(plate.detail.now.clone());
            plate.icon = Fade::new(plate.icon.now);
        }
        flap.frame = Frame::new(WIDTH, flap.flow(Spring::target).1, motion);
        flap
    }

    fn is_there(&self, tile: Tile) -> bool {
        match tile {
            Tile::Wired => self.cable().is_some(),
            Tile::Wifi => self.known.net.as_ref().is_some_and(|net| net.wifi.is_some()),
            Tile::Bluetooth => self.known.blue.is_some(),
            _ => true,
        }
    }

    fn cable(&self) -> Option<&Cable> {
        self.known.net.as_ref()?.cable.as_ref()
    }

    fn has_links(&self) -> bool {
        LINKS.into_iter().any(|tile| self.is_there(tile))
    }

    fn fact(&self, tile: Tile) -> bool {
        match tile {
            Tile::Wired => self.cable().is_some_and(|cable| cable.on),
            Tile::Wifi => self.known.net.as_ref().and_then(|net| net.wifi).unwrap_or(false),
            Tile::Bluetooth => self.known.blue.as_ref().is_some_and(|blue| blue.on),
            Tile::Dark => self.known.dark,
            Tile::Night => self.known.night.on,
            Tile::Awake => self.known.awake,
            Tile::Silent => self.known.silent,
        }
    }

    pub fn is_on(&self, tile: Tile) -> bool {
        let wish = self.plates.iter().find(|plate| plate.tile == tile).and_then(|plate| plate.wish);
        wish.map_or_else(|| self.fact(tile), |(wish, _)| wish)
    }

    fn mode(&self) -> Option<Mode> {
        self.chosen.map(|(mode, _)| mode).or(self.known.mode)
    }

    fn detail(&self, tile: Tile) -> String {
        let on = self.is_on(tile);
        let state = if on { say!("On") } else { say!("Off") };
        let named = match tile {
            Tile::Wired if on => {
                let lost = self.known.net.as_ref().is_some_and(|net| net.link == Link::Wired { online: false });
                Some(if lost { say!("No internet") } else { say!("Connected") }.to_owned())
            }
            Tile::Wifi if on => self.known.net.as_ref().and_then(|net| net.spot.clone()),
            Tile::Bluetooth if on => self.known.blue.as_ref().and_then(|blue| match blue.connected.len() {
                0 => None,
                1 => Some(blue.connected[0].clone()),
                many => Some(format!("{many} devices")),
            }),
            _ => None,
        };
        named.unwrap_or_else(|| state.to_owned())
    }

    fn icon(&self, tile: Tile) -> &'static str {
        match (tile, self.is_on(tile)) {
            (Tile::Wired, _) => SYMBOLS[18],
            (Tile::Wifi, true) => SYMBOLS[12],
            (Tile::Wifi, false) => SYMBOLS[7],
            (Tile::Bluetooth, true) => SYMBOLS[13],
            (Tile::Bluetooth, false) => SYMBOLS[8],
            (Tile::Dark, _) => SYMBOLS[3],
            (Tile::Night, _) => SYMBOLS[14],
            (Tile::Awake, _) => SYMBOLS[15],
            (Tile::Silent, _) => SYMBOLS[17],
        }
    }

    fn follow(&mut self) {
        for place in 0..self.plates.len() {
            let tile = self.plates[place].tile;
            let there = self.is_there(tile);
            if self.plates[place].wish.is_some_and(|(wish, _)| wish == self.fact(tile)) {
                self.plates[place].wish = None;
            }
            let (on, detail, icon) = (self.is_on(tile), self.detail(tile), self.icon(tile));
            let plate = &mut self.plates[place];
            plate.there.to(f32::from(there));
            plate.lit.to(f32::from(on));
            plate.busy.to(f32::from(plate.wish.is_some()));
            plate.detail.set(detail);
            plate.icon.set(icon);
        }
        self.chosen = self.chosen.filter(|(mode, _)| Some(*mode) != self.known.mode);
        if let Some(mode) = self.mode() {
            self.gear.to(mode as usize as f32);
        }
        self.frame.set_height(self.flow(Spring::target).1);
    }

    fn slider(&self, bar: Bar) -> &Slider {
        &self.sliders[bar as usize]
    }

    pub fn share(&self, bar: Bar) -> f32 {
        self.slider(bar).value.value
    }

    fn flow(&self, at: fn(&Spring) -> f32) -> (Vec<(Spot, Rect)>, f32) {
        let left = MARGIN + PAD;
        let mut y = MARGIN + PAD;
        let mut spots = Vec::new();
        let links = self.plates.iter().filter(|plate| LINKS.contains(&plate.tile));
        let shares =
            links.map(|plate| (plate.tile, at(&plate.there).clamp(0.0, 1.0))).filter(|(_, share)| *share > 0.0);
        let whole = shares.clone().map(|(_, share)| share).sum::<f32>().max(1.0);
        let mut top = y;
        for (tile, share) in shares {
            let row = Rect { x: left, y: top, w: HALF, h: MODULE * share / whole };
            let edge = 12.0 + ROUND + 4.0;
            spots.push((Spot::Tile(tile), Rect { w: edge, ..row }));
            spots.push((Spot::More(tile), Rect { x: left + edge, w: HALF - edge, ..row }));
            top += row.h;
        }
        let (from, columns) = if self.has_links() { (left + HALF + GAP, 2) } else { (left, 4) };
        let w = ((left + INNER - from + GAP) / columns as f32 - GAP).floor();
        for (place, tile) in SMALL.into_iter().enumerate() {
            let (column, line) = (place % columns, place / columns);
            let (x, y) = (from + (w + GAP) * column as f32, y + (CARD + GAP) * line as f32);
            spots.push((Spot::Tile(tile), Rect { x, y, w, h: CARD }));
        }
        y += (CARD + GAP) * SMALL.len().div_ceil(columns) as f32;
        if self.known.mode.is_some() {
            let w = INNER / Mode::ALL.len() as f32;
            for (place, mode) in Mode::ALL.into_iter().enumerate() {
                spots.push((Spot::Mode(mode), Rect { x: left + w * place as f32, y, w, h: GEARS }));
            }
            y += GEARS + GAP;
        }
        for bar in BARS {
            if self.slider(bar).presence.target() > 0.0 {
                spots.push((Spot::Mute(bar), Rect { x: left, y, w: PILL, h: PILL }));
                spots.push((Spot::Track(bar), Rect { x: left + PILL, y, w: INNER - PILL, h: PILL }));
            }
            y += ((PILL + GAP) * at(&self.slider(bar).presence)).round();
        }
        y += 2.0;
        for (place, (spot, _)) in BUTTONS.iter().enumerate() {
            let x = left + INNER - (BUTTON + 8.0) * (BUTTONS.len() - place) as f32 + 8.0;
            spots.push((*spot, Rect { x, y, w: BUTTON, h: BUTTON }));
        }
        y += BUTTON;
        let drawer = at(&self.drawer);
        if self.drawer.target() > 0.0 {
            let w = (INNER + 8.0) / LEAVES.len() as f32 - 8.0;
            for (place, leave) in LEAVES.into_iter().enumerate() {
                let x = left + (w + 8.0) * place as f32;
                spots.push((Spot::Leave(leave), Rect { x, y: y + 12.0, w, h: LEAVE * drawer }));
            }
        }
        y += ((LEAVE + 12.0) * drawer).round() + NOTE * at(&self.noted);
        (spots, y + PAD - MARGIN)
    }

    pub fn spots(&self) -> Vec<(Spot, Rect)> {
        self.flow(|spring| spring.value).0
    }

    fn track(&self, bar: Bar) -> Rect {
        let found = self.spots().into_iter().find(|(spot, _)| *spot == Spot::Track(bar));
        found.map(|(_, rect)| rect).unwrap_or_default()
    }

    fn spot_at(&self, x: f32, y: f32) -> Option<Spot> {
        self.spots().into_iter().find(|(_, rect)| rect.has(x, y)).map(|(spot, _)| spot)
    }

    fn set_bar(&mut self, bar: Bar, share: f32) -> Option<Deed> {
        let percent = (share.clamp(0.0, 1.0) * 100.0).round() as u32;
        self.sliders[bar as usize].put(share);
        match bar {
            Bar::Speaker => Some(Deed::Do(Lane::Sound, Chore::Latest(volume::set(Kind::Speaker, percent)))),
            Bar::Mic => Some(Deed::Do(Lane::Sound, Chore::Latest(volume::set(Kind::Mic, percent)))),
            Bar::Light => {
                let light = Light { percent, ..self.known.light.clone()? };
                Some(Deed::Do(Lane::Light, Chore::Light(light)))
            }
        }
    }

    fn drag(&mut self, bar: Bar, x: f32) -> Option<Deed> {
        let track = self.track(bar);
        self.set_bar(bar, (x - track.x) / track.w)
    }

    fn flip(&mut self, tile: Tile) -> Deed {
        let on = !self.is_on(tile);
        if let Some(plate) = self.plates.iter_mut().find(|plate| plate.tile == tile) {
            plate.wish = Some((on, WAIT));
        }
        self.say(None);
        self.follow();
        let chore = match tile {
            Tile::Night => return Deed::Night(on),
            Tile::Awake => return Deed::Awake(on),
            Tile::Silent => return Deed::Quiet(on),
            Tile::Wired => {
                let port = self.cable().map(|cable| cable.port.clone()).unwrap_or_default();
                Chore::Order(network::plug(&port, on))
            }
            Tile::Wifi => Chore::Order(network::radio(on)),
            Tile::Bluetooth => Chore::Bluetooth(on),
            Tile::Dark => Chore::Dark(on),
        };
        Deed::Do(Lane::System, chore)
    }

    fn choose(&mut self, mode: Mode) -> Option<Deed> {
        if self.mode() == Some(mode) {
            return None;
        }
        self.chosen = Some((mode, WAIT));
        self.say(None);
        self.follow();
        Some(Deed::Do(Lane::System, Chore::Order(power::set_mode(mode))))
    }

    fn pull_drawer(&mut self, open: f32) {
        self.drawer.to(open);
        self.armed = None;
        self.show_arms();
        self.frame.set_height(self.flow(Spring::target).1);
    }

    fn leave(&mut self, leave: Leave) -> Option<Deed> {
        let sure = matches!(leave, Leave::Lock | Leave::Suspend) || self.armed.is_some_and(|(armed, _)| armed == leave);
        self.armed = (!sure).then_some((leave, ARMED));
        self.show_arms();
        sure.then(|| leave.deed())
    }

    fn show_arms(&mut self) {
        for (leave, arm) in LEAVES.into_iter().zip(&mut self.arms) {
            arm.to(f32::from(self.armed.is_some_and(|(armed, _)| armed == leave)));
        }
    }

    fn say(&mut self, why: Option<&str>) {
        if let Some(why) = why {
            self.note.set(why.to_owned());
        }
        self.noted.to(f32::from(why.is_some()));
        self.frame.set_height(self.flow(Spring::target).1);
    }

    fn under_pointer(&self) -> Option<(Rect, f32)> {
        let over = self.over?;
        let (_, at) = self.spots().into_iter().find(|(spot, _)| *spot == over)?;
        Some(match over {
            Spot::Track(_) | Spot::Mute(Bar::Light) => return None,
            Spot::Mute(_) | Spot::Capture | Spot::Settings | Spot::Power => (at, at.h / 2.0),
            Spot::Leave(_) => (at, 14.0),
            Spot::Mode(_) => (inside(at, 4.0), GEARS / 2.0 - 4.0),
            Spot::Tile(Tile::Wifi | Tile::Bluetooth) => (round(at), ROUND / 2.0),
            Spot::Tile(_) => (at, CORNER),
            Spot::More(_) => (Rect { x: at.x, y: at.y + 7.0, w: at.w - 7.0, h: at.h - 14.0 }, 13.0),
        })
    }

    fn paint_ground(&self, canvas: &mut PixmapMut, scale: f32) {
        let spots = self.spots();
        let left = MARGIN + PAD;
        if self.has_links() {
            let whole = Rect { x: left, y: MARGIN + PAD, w: HALF, h: MODULE };
            render::pane(canvas, whole, CORNER, CLEAR, 1.0, scale);
        }
        if let Some((_, first)) = spots.iter().find(|(spot, _)| *spot == Spot::Mode(Mode::ALL[0])) {
            render::pane(canvas, Rect { w: INNER, ..*first }, GEARS / 2.0, CLEAR, 1.0, scale);
            let chosen = Rect { x: first.x + first.w * self.gear.value, ..*first };
            render::pane(canvas, inside(chosen, 4.0), GEARS / 2.0 - 4.0, LIT, 1.0, scale);
        }
        for (spot, at) in spots {
            match spot {
                Spot::Capture | Spot::Settings | Spot::Power => {
                    let open = if spot == Spot::Power { self.drawer.value.clamp(0.0, 1.0) } else { 0.0 };
                    render::pane(canvas, at, BUTTON / 2.0, (WHITE, CLEAR.1 + 0.14 * open), 1.0, scale);
                }
                Spot::Leave(leave) => {
                    let seen = clear(1.0 - self.drawer.value.clamp(0.0, 1.0));
                    let arm = self.arms[leave as usize].value.clamp(0.0, 1.0);
                    render::pane(canvas, at, 14.0, CLEAR, seen * (1.0 - arm), scale);
                    render::pane(canvas, at, 14.0, (RED, 0.8), arm * seen, scale);
                }
                Spot::Tile(tile) => {
                    let Some(plate) = self.plates.iter().find(|plate| plate.tile == tile) else { continue };
                    let (lit, there) = (plate.lit.value.clamp(0.0, 1.0), plate.there.value.clamp(0.0, 1.0));
                    let (at, radius, off) = if LINKS.contains(&tile) {
                        (round(at), ROUND / 2.0, (WHITE, 0.14))
                    } else {
                        (at, CORNER, CLEAR)
                    };
                    render::pane(canvas, at, radius, off, (1.0 - lit) * there, scale);
                    render::pane(canvas, at, radius, LIT, lit * there, scale);
                }
                Spot::Mute(bar) => self.paint_pill(canvas, bar, at, scale),
                _ => {}
            }
        }
    }

    fn glow(&self, spot: Spot) -> f32 {
        self.glow.iter().find(|(known, _)| *known == spot).map_or(0.0, |(_, spring)| spring.value)
    }
}

impl Flap for ControlFlap {
    fn piece(&self) -> Piece {
        Piece::Status
    }

    fn is_closing(&self) -> bool {
        self.frame.is_closing()
    }

    fn tell(&mut self, facts: &Facts) {
        let light = facts.lights.iter().find(|light| light.output == self.output).cloned();
        self.known = Known {
            net: facts.net.clone(),
            blue: facts.blue.clone(),
            battery: facts.battery,
            mode: facts.mode,
            dark: facts.dark,
            night: facts.night.clone(),
            awake: facts.awake,
            silent: facts.quiet,
            light,
            levels: [facts.level, facts.mic],
        };
        for (slider, level) in self.sliders.iter_mut().zip(self.known.levels) {
            if let Some(level) = level {
                slider.tell(level.percent);
                slider.voice.to(f32::from(!level.muted));
                slider.icon.set(level.icon());
            }
        }
        if let Some(light) = &self.known.light {
            self.sliders[Bar::Light as usize].tell(light.percent);
        }
        if let Some(why) = &facts.refused {
            self.plates.iter_mut().for_each(|plate| plate.wish = None);
            self.chosen = None;
            self.say(Some(why));
        }
        self.follow();
    }

    fn point(&mut self, at: Option<(f32, f32)>) -> Option<Deed> {
        if let (Some((Spot::Mute(bar), from)), Some((x, _))) = (self.pressed, at)
            && (x - from).abs() > PULL
        {
            self.pressed = Some((Spot::Track(bar), from));
            self.sliders[bar as usize].held = true;
        }
        if let (Some((Spot::Track(bar), _)), Some((x, _))) = (self.pressed, at) {
            return self.drag(bar, x);
        }
        let over = at.and_then(|(x, y)| self.spot_at(x, y));
        if let Some(spot) = over
            && self.glow.iter().all(|(known, _)| *known != spot)
        {
            self.glow.push((spot, Spring::new(0.0, 24.0)));
        }
        for (spot, spring) in &mut self.glow {
            spring.to(f32::from(over == Some(*spot)));
        }
        self.over = over;
        None
    }

    fn press(&mut self, x: f32, y: f32) -> Option<Deed> {
        self.pressed = self.spot_at(x, y).map(|spot| (spot, x));
        let Some((Spot::Track(bar), _)) = self.pressed else { return None };
        self.sliders[bar as usize].held = true;
        self.drag(bar, x)
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Deed> {
        let (pressed, _) = self.pressed.take()?;
        self.sliders.iter_mut().for_each(|slider| slider.held = false);
        if self.spot_at(x, y) != Some(pressed) {
            return None;
        }
        match pressed {
            Spot::Capture => Some(Deed::Capture),
            Spot::Settings => Some(Deed::Open("")),
            Spot::Power => {
                self.pull_drawer(1.0 - self.drawer.target());
                None
            }
            Spot::Leave(leave) => self.leave(leave),
            Spot::Mute(Bar::Light) | Spot::Track(_) => None,
            Spot::Mute(bar) => {
                let kind = if bar == Bar::Mic { Kind::Mic } else { Kind::Speaker };
                Some(Deed::Do(Lane::Sound, Chore::Order(volume::toggle(kind))))
            }
            Spot::Tile(tile) => Some(self.flip(tile)),
            Spot::Mode(mode) => self.choose(mode),
            Spot::More(Tile::Bluetooth) => Some(Deed::Open("bluetooth")),
            Spot::More(_) => Some(Deed::Open("mang")),
        }
    }

    fn offer_to_leave(&mut self) {
        self.pull_drawer(1.0);
    }

    fn scroll(&mut self, x: f32, y: f32, down: bool) -> Option<Deed> {
        let (Spot::Track(bar) | Spot::Mute(bar)) = self.spot_at(x, y)? else { return None };
        let share = self.share(bar) + if down { -0.05 } else { 0.05 };
        self.set_bar(bar, share)
    }
}

impl Sheet for ControlFlap {
    fn size(&self) -> (f32, f32) {
        (WIDTH + MARGIN * 2.0, TALLEST)
    }

    fn step(&mut self, dt: f32) -> bool {
        let motion = self.motion;
        self.glide.aim(self.under_pointer());
        let mut moving = self.frame.step(dt) | self.note.step(dt, motion) | self.glide.step(dt, motion);
        for slider in &mut self.sliders {
            moving |= slider.step(dt, motion);
        }
        let mut late = false;
        for plate in &mut self.plates {
            if let Some((_, left)) = &mut plate.wish {
                *left -= dt;
                late |= *left <= 0.0;
                moving = true;
            }
            plate.wish = plate.wish.filter(|(_, left)| *left > 0.0);
            moving |= plate.detail.step(dt, motion) | plate.icon.step(dt, motion);
        }
        if let Some((_, left)) = &mut self.chosen {
            *left -= dt;
            late |= *left <= 0.0;
            moving = true;
        }
        self.chosen = self.chosen.filter(|(_, left)| *left > 0.0);
        if let Some((_, left)) = &mut self.armed {
            *left -= dt;
            moving = true;
            if *left <= 0.0 {
                self.armed = None;
                self.show_arms();
            }
        }
        let tiles = self.plates.iter_mut().flat_map(|plate| [&mut plate.there, &mut plate.lit, &mut plate.busy]);
        let rest = [&mut self.drawer, &mut self.noted, &mut self.gear].into_iter().chain(&mut self.arms);
        for spring in tiles.chain(rest).chain(self.glow.iter_mut().map(|(_, spring)| spring)) {
            if !motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        }
        self.glow.retain(|(_, spring)| spring.target() > 0.0 || spring.value > 0.0);
        self.hop += dt;
        if late {
            self.follow();
        }
        moving
    }

    fn at_rest(&self) -> bool {
        let tiles = self.plates.iter().all(|plate| {
            plate.wish.is_none()
                && plate.there.resting()
                && plate.lit.resting()
                && plate.busy.resting()
                && plate.detail.amount() == 1.0
                && plate.icon.amount() == 1.0
        });
        let springs = [&self.drawer, &self.noted, &self.gear].into_iter().chain(&self.arms);
        self.frame.at_rest()
            && self.glide.at_rest()
            && tiles
            && self.armed.is_none()
            && self.chosen.is_none()
            && self.note.amount() == 1.0
            && self.sliders.iter().all(Slider::at_rest)
            && springs.chain(self.glow.iter().map(|(_, spring)| spring)).all(Spring::resting)
    }

    fn close(&mut self) {
        self.frame.close();
    }

    fn reopen(&mut self) {
        self.frame.reopen();
    }

    fn is_gone(&self) -> bool {
        self.frame.is_gone()
    }

    fn seen(&self) -> f32 {
        self.frame.seen()
    }

    fn plates(&self) -> Option<Vec<Row>> {
        Some(self.frame.plates())
    }

    fn takes_touch(&self) -> bool {
        true
    }

    fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        self.paint_ground(canvas, scale);
        self.glide.paint(canvas, (0.0, 0.0), 0.13, scale);
        self.paint_foot(painter, canvas, scale);
        for (spot, at) in self.spots() {
            match spot {
                Spot::Leave(leave) => self.paint_leave(painter, canvas, leave, at, scale),
                Spot::Mute(bar) => self.paint_level(painter, canvas, bar, at, scale),
                Spot::Mode(mode) => self.paint_mode(painter, canvas, mode, at, scale),
                Spot::Tile(tile) if LINKS.contains(&tile) => self.paint_link(painter, canvas, tile, at, scale),
                Spot::Tile(tile) => self.paint_small(painter, canvas, tile, at, scale),
                _ => {}
            }
        }
        let seen = self.noted.value.clamp(0.0, 1.0);
        let bottom = MARGIN + self.flow(Spring::target).1;
        let text = render::shortened(painter, &self.note.now, 11.5, INNER);
        painter.text(canvas, &text, (MARGIN + PAD, bottom - 16.0), 11.5, (RED, seen), scale);
        self.frame.paint(painter, canvas, scale);
    }
}

impl ControlFlap {
    fn paint_foot(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let buttons = self.spots().into_iter().filter_map(|(spot, at)| {
            let (_, icon) = BUTTONS.iter().find(|(known, _)| *known == spot)?;
            Some((*icon, at))
        });
        let mut line = 0.0;
        for (icon, at) in buttons {
            painter.glyph(canvas, icon, inside(at, (BUTTON - ICON) / 2.0), 1.0, scale);
            line = at.y;
        }
        let Some(battery) = self.known.battery else { return };
        let state = match battery {
            Battery { charging: true, .. } => say!("Charging"),
            Battery { plugged: true, .. } => say!("Plugged in"),
            _ => say!("On battery"),
        };
        let x = MARGIN + PAD + 4.0;
        painter.text(canvas, &format!("{}%", battery.percent), (x, line + 16.0), 14.0, (TEXT, 1.0), scale);
        painter.text(canvas, state, (x, line + 31.0), 11.0, (TEXT, 0.8), scale);
    }

    fn paint_leave(&self, painter: &Painter, canvas: &mut PixmapMut, leave: Leave, at: Rect, scale: f32) {
        let seen = clear(1.0 - self.drawer.value.clamp(0.0, 1.0));
        let arm = self.arms[leave as usize].value.clamp(0.0, 1.0);
        let (name, icon) = leave.look();
        let icon_at = Rect { x: at.x + (at.w - ICON) / 2.0, y: at.y + LEAVE * 0.22, w: ICON, h: ICON };
        painter.glyph(canvas, icon, icon_at, seen, scale);
        for (text, opacity) in [(name, clear(arm)), (say!("Sure?"), clear(1.0 - arm))] {
            let x = at.x + (at.w - painter.measure(text, 11.0)) / 2.0;
            painter.text(canvas, text, (x, at.y + LEAVE * 0.8), 11.0, (TEXT, opacity * seen), scale);
        }
    }

    fn paint_pill(&self, canvas: &mut PixmapMut, bar: Bar, at: Rect, scale: f32) {
        let slider = self.slider(bar);
        let seen = clear(1.0 - slider.presence.value.clamp(0.0, 1.0));
        let faded = 0.35 + 0.65 * slider.voice.value.clamp(0.0, 1.0);
        let lit = self.glow(Spot::Track(bar)).max(f32::from(slider.held));
        let whole = Rect { w: INNER, ..at };
        let full = Rect { w: PILL + (INNER - PILL) * slider.value.value.clamp(0.0, 1.0), ..at };
        render::pane(canvas, whole, PILL / 2.0, (WHITE, CLEAR.1 + 0.04 * lit), seen, scale);
        render::pane(canvas, full, PILL / 2.0, (LIT.0, LIT.1 + 0.12 * lit), faded * seen, scale);
    }

    fn paint_level(&self, painter: &Painter, canvas: &mut PixmapMut, bar: Bar, at: Rect, scale: f32) {
        let slider = self.slider(bar);
        let seen = clear(1.0 - slider.presence.value.clamp(0.0, 1.0));
        let amount = slider.icon.amount();
        for (icon, opacity) in [(slider.icon.before, 1.0 - amount), (Some(slider.icon.now), amount)] {
            if let Some(icon) = icon {
                painter.glyph(canvas, icon, inside(at, (PILL - ICON) / 2.0), clear(1.0 - opacity) * seen, scale);
            }
        }
        let number = format!("{:.0}", slider.value.value.clamp(0.0, 1.0) * 100.0);
        let x = at.x + INNER - painter.measure(&number, 12.0) - 14.0;
        let voice = 0.35 + 0.65 * slider.voice.value.clamp(0.0, 1.0);
        painter.text(canvas, &number, (x, at.y + PILL / 2.0 + 4.3), 12.0, (TEXT, 0.85 * voice * seen), scale);
    }

    fn paint_mode(&self, painter: &Painter, canvas: &mut PixmapMut, mode: Mode, at: Rect, scale: f32) {
        let near = (1.0 - (self.gear.value - mode as usize as f32).abs()).clamp(0.0, 1.0);
        let ink = render::mix(TEXT, WHITE, near);
        let name = mode.name();
        let long = ICON + 6.0 + painter.measure(name, 11.5);
        let x = at.x + (at.w - long) / 2.0;
        let icon = Rect { x, y: at.y + (at.h - ICON) / 2.0, w: ICON, h: ICON };
        painter.tinted(canvas, SYMBOLS[9 + mode as usize], icon, (ink, 0.88 + 0.12 * near), scale);
        let words = (x + ICON + 6.0, at.y + at.h / 2.0 + 4.0);
        painter.text(canvas, name, words, 11.5, (ink, 0.88 + 0.12 * near), scale);
    }

    fn paint_icon(&self, painter: &Painter, canvas: &mut PixmapMut, plate: &Plate, at: Rect, scale: f32) {
        let ink = render::mix(TEXT, WHITE, plate.lit.value.clamp(0.0, 1.0));
        let there = clear(1.0 - plate.there.value.clamp(0.0, 1.0));
        let amount = plate.icon.amount();
        for (icon, opacity) in [(plate.icon.before, 1.0 - amount), (Some(plate.icon.now), amount)] {
            if let Some(icon) = icon {
                painter.tinted(canvas, icon, at, (ink, clear(1.0 - opacity) * there), scale);
            }
        }
    }

    fn paint_small(&self, painter: &Painter, canvas: &mut PixmapMut, tile: Tile, at: Rect, scale: f32) {
        let Some(plate) = self.plates.iter().find(|plate| plate.tile == tile) else { return };
        let icon = Rect { x: at.x + (at.w - ICON) / 2.0, y: at.y + 13.0, w: ICON, h: ICON };
        self.paint_icon(painter, canvas, plate, icon, scale);
        let name = match tile {
            Tile::Dark => say!("Dark"),
            Tile::Night => say!("Night Light"),
            Tile::Awake => say!("Awake"),
            _ => say!("Silent"),
        };
        let ink = render::mix(TEXT, WHITE, plate.lit.value.clamp(0.0, 1.0));
        let x = at.x + (at.w - painter.measure(name, 11.0)) / 2.0;
        painter.text(canvas, name, (x, at.y + 46.0), 11.0, (ink, 0.9), scale);
    }

    fn paint_link(&self, painter: &Painter, canvas: &mut PixmapMut, tile: Tile, at: Rect, scale: f32) {
        let Some(plate) = self.plates.iter().find(|plate| plate.tile == tile) else { return };
        self.paint_icon(painter, canvas, plate, inside(round(at), (ROUND - ICON) / 2.0), scale);
        let there = clear(1.0 - plate.there.value.clamp(0.0, 1.0));
        let middle = at.y + at.h / 2.0;
        let x = at.x + at.w + 6.0;
        let arrow = Rect { x: at.x + HALF - 24.0, y: middle - ICON / 2.0, w: ICON, h: ICON };
        let strength = 0.4 + 0.5 * self.glow(Spot::More(tile));
        painter.glyph(canvas, super::NEXT_PAGE, arrow, strength * there, scale);
        let room = arrow.x - x - 2.0;
        let title = match tile {
            Tile::Wired => say!("Wired"),
            Tile::Wifi => "Wi-Fi",
            _ => "Bluetooth",
        };
        painter.text(canvas, title, (x, middle - 2.0), 12.5, (TEXT, there), scale);
        let busy = plate.busy.value.clamp(0.0, 1.0);
        let amount = plate.detail.amount();
        let old = plate.detail.before.as_ref().map(|text| (text, 1.0 - amount));
        for (text, opacity) in old.into_iter().chain([(&plate.detail.now, amount)]) {
            let text = render::shortened(painter, text, 11.0, room);
            painter.text(
                canvas,
                &text,
                (x, middle + 13.5),
                11.0,
                (TEXT, 0.82 * clear(1.0 - opacity) * clear(busy) * there),
                scale,
            );
        }
        if busy > 0.0 {
            dots(canvas, (x + 11.0, middle + 10.5), self.hop, rgba(TEXT, clear(1.0 - busy)), scale);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::brightness::Way;

    fn net(cable: Option<bool>) -> Net {
        let cable = cable.map(|on| Cable { port: "enp4s0".into(), on });
        Net { link: Link::Wired { online: true }, wifi: Some(true), spot: None, cable }
    }

    fn facts() -> Facts {
        let level = |kind, percent| Some(Level { kind, percent, muted: false });
        Facts {
            net: Some(net(Some(true))),
            blue: Some(Blue { on: true, connected: vec!["Loa bếp".into()] }),
            battery: Some(Battery { percent: 79, charging: false, plugged: true }),
            level: level(Kind::Speaker, 40),
            mic: level(Kind::Mic, 80),
            mode: Some(Mode::Balanced),
            dark: true,
            lights: vec![Light { output: "DP-1".into(), percent: 60, way: Way::Panel { name: "x".into(), most: 100 } }],
            ..Facts::default()
        }
    }

    #[test]
    fn a_dragged_bar_is_drawn_at_once() {
        let mut flap = open("DP-1");
        let track = flap.track(Bar::Light);
        flap.press(track.x + track.w * 0.3, track.y + 5.0);
        while flap.step(1.0 / 144.0) {}
        for share in [0.4, 0.9, 0.55] {
            flap.point(Some((track.x + track.w * share, track.y + 5.0)));
            assert!(!flap.at_rest(), "đổi rồi mà không đòi vẽ lại");
            flap.step(1.0 / 144.0);
            assert!((flap.share(Bar::Light) - share).abs() < 0.001);
        }
    }

    #[test]
    fn things_keep_their_place_while_the_sheet_flips() {
        let mut flap = ControlFlap::new(&facts(), "DP-1", true);
        let places = open("DP-1").spots();
        while flap.step(1.0 / 144.0) {
            assert_eq!(flap.spots(), places);
        }
    }

    #[test]
    fn the_highlight_slides_between_tiles_but_not_onto_sliders() {
        let mut flap = open("DP-1");
        let place = |flap: &ControlFlap, spot| flap.spots().into_iter().find(|(s, _)| *s == spot).unwrap().1;
        let (dark, night) = (Spot::Tile(Tile::Dark), Spot::Tile(Tile::Night));
        flap.point(Some(middle(&flap, dark)));
        while flap.step(1.0 / 144.0) {}
        assert_eq!(flap.glide.rect(), place(&flap, dark));
        flap.point(Some(middle(&flap, night)));
        for _ in 0..8 {
            flap.step(1.0 / 144.0);
        }
        let x = flap.glide.rect().x;
        assert!(x > place(&flap, dark).x && x < place(&flap, night).x);
        flap.point(Some(middle(&flap, Spot::Track(Bar::Speaker))));
        while flap.step(1.0 / 144.0) {}
        assert_eq!(flap.glide.seen(), 0.0);
    }

    fn settled(mut flap: ControlFlap) -> ControlFlap {
        for _ in 0..300 {
            flap.step(1.0 / 60.0);
        }
        assert!(flap.at_rest());
        flap
    }

    fn open(output: &str) -> ControlFlap {
        settled(ControlFlap::new(&facts(), output, true))
    }

    fn middle(flap: &ControlFlap, spot: Spot) -> (f32, f32) {
        let at = flap.spots().into_iter().find(|(s, _)| *s == spot).unwrap_or_else(|| panic!("{spot:?}")).1;
        (at.x + at.w / 2.0, at.y + at.h / 2.0)
    }

    fn click(flap: &mut ControlFlap, spot: Spot) -> Option<Deed> {
        let (x, y) = middle(flap, spot);
        flap.press(x, y);
        flap.click(x, y)
    }

    fn order(deed: Option<Deed>) -> String {
        match deed {
            Some(Deed::Do(_, Chore::Order(words) | Chore::Latest(words)) | Deed::Leave(words)) => words.join(" "),
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn everything_fits_and_nothing_overlaps() {
        for output in ["DP-1", "HDMI-A-1"] {
            let mut flap = open(output);
            assert_eq!(flap.spots().iter().any(|(spot, _)| *spot == Spot::Track(Bar::Light)), output == "DP-1");
            click(&mut flap, Spot::Power);
            let flap = settled(flap);
            let (panel, spots) = (flap.frame.rect(), flap.spots());
            for (place, (spot, a)) in spots.iter().enumerate() {
                assert!(a.x >= panel.x && a.x + a.w <= panel.x + panel.w, "{spot:?}");
                assert!(a.y >= panel.y && a.y + a.h <= panel.y + panel.h, "{spot:?} {a:?} {panel:?}");
                for (other, b) in &spots[place + 1..] {
                    let ends = |from: f32, long: f32, next: f32| from + long <= next + 0.01;
                    let apart =
                        ends(a.x, a.w, b.x) || ends(b.x, b.w, a.x) || ends(a.y, a.h, b.y) || ends(b.y, b.h, a.y);
                    assert!(apart, "{spot:?} {other:?}");
                }
            }
        }
    }

    #[test]
    fn dragging_sets_the_volume_and_facts_wait_until_it_is_let_go() {
        let mut flap = open("DP-1");
        let track = flap.track(Bar::Speaker);
        let y = track.y + track.h / 2.0;
        assert!(order(flap.press(track.x + track.w * 0.25, y)).ends_with("@DEFAULT_AUDIO_SINK@ 25%"));
        assert!(order(flap.point(Some((track.x + track.w * 2.0, y + 300.0)))).ends_with("100%"));
        flap.tell(&facts());
        assert_eq!(flap.share(Bar::Speaker), 1.0);
        flap.click(track.x + track.w * 2.0, y);
        flap.step(0.1);
        flap.tell(&facts());
        assert_eq!(flap.share(Bar::Speaker), 1.0);
        let flap = settled(flap);
        assert!((flap.share(Bar::Speaker) - 0.4).abs() < 0.01);
    }

    #[test]
    fn tiles_answer_at_once_then_follow_the_facts() {
        let mut flap = open("DP-1");
        assert_eq!(order(click(&mut flap, Spot::Tile(Tile::Wifi))), "nmcli radio wifi off");
        assert!(!flap.is_on(Tile::Wifi));
        flap.tell(&facts());
        assert!(!flap.is_on(Tile::Wifi));
        for _ in 0..(WAIT * 61.0) as usize {
            flap.step(1.0 / 60.0);
        }
        assert!(flap.is_on(Tile::Wifi));
        assert_eq!(
            click(&mut flap, Spot::Tile(Tile::Bluetooth)),
            Some(Deed::Do(Lane::System, Chore::Bluetooth(false)))
        );
        flap.tell(&Facts { refused: Some("No adapter".into()), ..facts() });
        assert!(flap.is_on(Tile::Bluetooth) && flap.note.now == "No adapter");
        assert_eq!(click(&mut flap, Spot::Mode(Mode::Balanced)), None);
        assert!(order(click(&mut flap, Spot::Mode(Mode::Performance))).ends_with("u 1"));
        assert_eq!(click(&mut flap, Spot::Tile(Tile::Silent)), Some(Deed::Quiet(true)));
        assert_eq!(click(&mut flap, Spot::Tile(Tile::Awake)), Some(Deed::Awake(true)));
        assert_eq!(click(&mut flap, Spot::Tile(Tile::Night)), Some(Deed::Night(true)));
        assert_eq!(click(&mut flap, Spot::More(Tile::Wifi)), Some(Deed::Open("mang")));
    }

    #[test]
    fn the_cable_has_its_own_line_that_tells_and_turns_it() {
        let mut flap = open("DP-1");
        let place =
            |flap: &ControlFlap, tile| flap.spots().iter().find(|(s, _)| *s == Spot::Tile(tile)).map(|(_, at)| *at);
        let [wired, wifi, blue] = LINKS.map(|tile| place(&flap, tile).unwrap());
        assert!(wired.y < wifi.y && wifi.y < blue.y && wired.h >= ROUND);
        assert_eq!((flap.is_on(Tile::Wired), flap.detail(Tile::Wired).as_str()), (true, "Connected"));
        assert_eq!(order(click(&mut flap, Spot::Tile(Tile::Wired))), "nmcli device disconnect enp4s0");
        flap.tell(&Facts { net: Some(net(Some(false))), ..facts() });
        assert_eq!((flap.is_on(Tile::Wired), flap.detail(Tile::Wired).as_str()), (false, "Off"));
        assert_eq!(order(click(&mut flap, Spot::Tile(Tile::Wired))), "nmcli device connect enp4s0");
        assert_eq!(click(&mut flap, Spot::More(Tile::Wired)), Some(Deed::Open("mang")));
        let lost = Net { link: Link::Wired { online: false }, ..net(Some(true)) };
        flap.tell(&Facts { net: Some(lost), ..facts() });
        assert_eq!(flap.detail(Tile::Wired), "No internet");
    }

    #[test]
    fn pulling_the_cable_folds_its_line_away_smoothly() {
        let mut flap = open("DP-1");
        let height = |flap: &ControlFlap| flap.spots().iter().find(|(s, _)| *s == Spot::Tile(Tile::Wifi)).unwrap().1.h;
        let before = height(&flap);
        flap.tell(&Facts { net: Some(net(None)), ..facts() });
        flap.step(1.0 / 144.0);
        flap.step(1.0 / 144.0);
        assert!(height(&flap) > before && height(&flap) < MODULE / 2.0);
        let flap = settled(flap);
        assert_eq!(height(&flap), MODULE / 2.0);
        assert!(flap.spots().iter().all(|(spot, _)| *spot != Spot::Tile(Tile::Wired)));
    }

    #[test]
    fn leaving_needs_a_second_click() {
        let mut flap = open("DP-1");
        assert!(flap.spots().iter().all(|(spot, _)| !matches!(spot, Spot::Leave(_))));
        assert_eq!(click(&mut flap, Spot::Power), None);
        let mut flap = settled(flap);
        assert_eq!(click(&mut flap, Spot::Leave(Leave::PowerOff)), None);
        assert_eq!(click(&mut flap, Spot::Leave(Leave::Restart)), None);
        assert_eq!(order(click(&mut flap, Spot::Leave(Leave::Restart))), "systemctl reboot");
        assert_eq!(click(&mut flap, Spot::Leave(Leave::PowerOff)), None);
        let mut flap = settled(flap);
        assert_eq!(click(&mut flap, Spot::Leave(Leave::PowerOff)), None);
        assert_eq!(order(click(&mut flap, Spot::Leave(Leave::Suspend))), "systemctl suspend");
        assert_eq!(click(&mut flap, Spot::Leave(Leave::Lock)), Some(Deed::Lock));
    }

    #[test]
    fn the_chosen_power_mode_slides_along_its_bar() {
        let mut flap = open("DP-1");
        assert_eq!(flap.gear.value, 1.0);
        click(&mut flap, Spot::Mode(Mode::Performance));
        flap.step(1.0 / 60.0);
        assert!(flap.gear.value > 1.0 && flap.gear.value < 2.0);
        flap.tell(&Facts { mode: Some(Mode::Performance), ..facts() });
        assert_eq!(settled(flap).gear.value, 2.0);
    }

    #[test]
    fn a_tap_on_the_icon_mutes_but_a_pull_moves_the_bar() {
        let mut flap = open("DP-1");
        let (x, y) = middle(&flap, Spot::Mute(Bar::Speaker));
        assert_eq!(flap.press(x, y), None);
        assert_eq!(flap.point(Some((x + 3.0, y))), None);
        assert!(order(flap.click(x + 3.0, y)).contains("toggle"));
        let track = flap.track(Bar::Speaker);
        flap.press(x, y);
        assert!(order(flap.point(Some((track.x + track.w * 0.5, y)))).ends_with(" 50%"));
        assert_eq!(flap.click(track.x + track.w * 0.5, y), None);
        assert!((flap.share(Bar::Speaker) - 0.5).abs() < 0.01);
    }

    #[test]
    fn opening_the_drawer_moves_nothing_that_was_there() {
        let mut flap = open("DP-1");
        let before = flap.spots();
        click(&mut flap, Spot::Power);
        let after = settled(flap).spots();
        assert_eq!(after.len(), before.len() + LEAVES.len());
        assert!(before.iter().all(|spot| after.contains(spot)));
    }

    #[test]
    fn a_machine_without_radios_still_looks_whole() {
        let bare = Facts { net: None, blue: None, mode: None, lights: Vec::new(), ..facts() };
        let flap = settled(ControlFlap::new(&bare, "DP-1", true));
        let small: Vec<Rect> =
            flap.spots().into_iter().filter(|(spot, _)| matches!(spot, Spot::Tile(_))).map(|(_, at)| at).collect();
        assert!(small.len() == 4 && small.iter().all(|at| at.y == small[0].y));
        assert!((small[3].x + small[3].w - (MARGIN + PAD + INNER)).abs() < 4.0);
        let panel = flap.frame.rect();
        assert!(flap.spots().iter().all(|(_, at)| at.y + at.h <= panel.y + panel.h - PAD + 0.5));
    }
}
