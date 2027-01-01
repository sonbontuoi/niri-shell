mod bus;
pub mod chores;
pub mod limits;
mod sound;
mod typing;

use crate::{
    limits::{Account, Answer, Report},
    media::{self, Track},
    night::Night,
    notify::{Book, Note},
    osd::{Kind, Level},
    system::{brightness::Light, power::Mode},
    tray::{Guest, Menu},
    world::Place,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Offline,
    Wired { online: bool },
    Wifi { online: bool, strength: u8 },
}

const NO_INTERNET: std::ops::RangeInclusive<u32> = 1..=3;

impl Link {
    pub fn of(kind: &str, connectivity: u32, strength: Option<u8>) -> Self {
        let online = !NO_INTERNET.contains(&connectivity);
        match kind {
            "" => Self::Offline,
            "802-11-wireless" => Self::Wifi { online, strength: strength.unwrap_or(0) },
            _ => Self::Wired { online },
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Offline => ICONS[0],
            Self::Wired { online: true } => ICONS[1],
            Self::Wired { online: false } => ICONS[2],
            Self::Wifi { online: false, .. } => ICONS[3],
            Self::Wifi { strength: 0..=24, .. } => ICONS[4],
            Self::Wifi { strength: 25..=49, .. } => ICONS[5],
            Self::Wifi { strength: 50..=74, .. } => ICONS[6],
            Self::Wifi { .. } => ICONS[7],
        }
    }
}

pub const ICONS: [&str; 9] = [
    "network-offline-symbolic",
    "network-wired-symbolic",
    "network-wired-no-route-symbolic",
    "network-wireless-no-route-symbolic",
    "network-wireless-signal-weak-symbolic",
    "network-wireless-signal-ok-symbolic",
    "network-wireless-signal-good-symbolic",
    "network-wireless-signal-excellent-symbolic",
    "bluetooth-active-symbolic",
];
pub const BLUETOOTH: &str = ICONS[8];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
    pub plugged: bool,
}

impl Battery {
    pub fn of(present: bool, percent: f64, state: u32) -> Option<Self> {
        let battery =
            Self { percent: percent.round() as u8, charging: state == 1, plugged: matches!(state, 1 | 4 | 5) };
        present.then_some(battery)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Net {
    pub link: Link,
    pub wifi: Option<bool>,
    pub spot: Option<String>,
    pub cable: Option<Cable>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cable {
    pub port: String,
    pub on: bool,
}

const ETHERNET: u32 = 1;
const PLUGGED_IN: u32 = 30;
const WORKING: std::ops::RangeInclusive<u32> = 40..=100;

impl Cable {
    pub fn among(ports: Vec<(u32, u32, String)>) -> Option<Self> {
        let plugged = ports.into_iter().filter(|(kind, state, _)| *kind == ETHERNET && *state >= PLUGGED_IN);
        let cables = plugged.map(|(_, state, port)| Self { port, on: WORKING.contains(&state) });
        cables.reduce(|best, next| if next.on && !best.on { next } else { best })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blue {
    pub on: bool,
    pub connected: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum News {
    Net(Net),
    Battery(Option<Battery>),
    Blue(Option<Blue>),
    Mode(Option<Mode>),
    Dark(bool),
    Lights(Vec<Light>),
    Light(Light),
    Refused(String),
    Keys(u32),
    Level(Level),
    Limits(Account, Answer),
    Asking(Account),
    Asked(String),
    Note(Box<Note>),
    NoteClosed(u32),
    Typing(Option<String>),
    Media(Option<Track>),
    Tray(Vec<Guest>),
    Menu(Menu),
    Called { key: String, pid: Option<u32> },
}

#[derive(Debug, Default)]
pub struct Facts {
    pub net: Option<Net>,
    pub battery: Option<Battery>,
    pub blue: Option<Blue>,
    pub level: Option<Level>,
    pub mic: Option<Level>,
    pub mode: Option<Mode>,
    pub dark: bool,
    pub lights: Vec<Light>,
    pub refused: Option<String>,
    pub night: Night,
    pub awake: bool,
    pub reports: Vec<Report>,
    pub asking: Option<Account>,
    pub note: String,
    pub book: Book,
    pub typing: Option<String>,
    pub media: Option<Track>,
    pub tray: Vec<Guest>,
    pub menu: Option<Menu>,
    pub quiet: bool,
    pub film: Option<u64>,
    pub world: Vec<Place>,
}

impl Facts {
    pub fn hear(&mut self, news: News) {
        match news {
            News::Net(net) => self.net = Some(net),
            News::Battery(battery) => self.battery = battery,
            News::Blue(blue) => self.blue = blue,
            News::Mode(mode) => self.mode = mode,
            News::Dark(dark) => self.dark = dark,
            News::Lights(lights) => {
                for light in lights {
                    match self.lights.iter_mut().find(|old| old.output == light.output) {
                        Some(old) => *old = light,
                        None => self.lights.push(light),
                    }
                }
            }
            News::Light(light) => {
                if let Some(old) = self.lights.iter_mut().find(|old| old.output == light.output) {
                    *old = light;
                }
            }
            News::Refused(why) => self.refused = Some(why),
            News::Level(level) if level.kind == Kind::Speaker => self.level = Some(level),
            News::Level(level) => self.mic = Some(level),
            News::Limits(account, answer) => {
                if let Some(report) = self.reports.iter_mut().find(|report| report.account == account) {
                    report.take(answer);
                }
            }
            News::Asking(account) => self.asking = Some(account),
            News::Asked(note) => (self.asking, self.note) = (None, note),
            News::Keys(_) | News::Note(_) | News::NoteClosed(_) | News::Called { .. } => {}
            News::Typing(typing) => self.typing = typing,
            News::Media(track) => self.media = track,
            News::Tray(guests) => self.tray = guests,
            News::Menu(menu) => self.menu = Some(menu),
        }
    }

    pub fn follow(&mut self, accounts: &[Account]) -> bool {
        if accounts.iter().eq(self.reports.iter().map(|report| &report.account)) {
            return false;
        }
        let old = std::mem::take(&mut self.reports);
        let kept = |account: &Account| old.iter().find(|report| report.account == *account).cloned();
        self.reports = accounts.iter().map(|a| kept(a).unwrap_or_else(|| Report::new(a.clone()))).collect();
        true
    }
}

type Listen = fn(&dyn Fn(News) -> bool);

pub fn watch(tell: impl Fn(News) -> bool + Clone + Send + 'static) {
    let ears: [(&str, Listen); 4] =
        [("bus", bus::listen), ("sound", sound::listen), ("typing", typing::listen), ("media", media::listen)];
    for (name, listen) in ears {
        let tell = tell.clone();
        let heard = std::thread::Builder::new().name(name.into()).spawn(move || listen(&tell));
        if let Err(error) = heard {
            eprintln!("could not listen to {name}: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::{Provider, Window};

    #[test]
    fn the_network_icon_follows_the_main_connection() {
        let icon = |kind, connectivity, strength| Link::of(kind, connectivity, strength).icon();
        assert_eq!(icon("802-3-ethernet", 4, None), "network-wired-symbolic");
        assert_eq!(icon("802-11-wireless", 4, Some(90)), "network-wireless-signal-excellent-symbolic");
        assert_eq!(icon("802-11-wireless", 4, Some(60)), "network-wireless-signal-good-symbolic");
        assert_eq!(icon("802-11-wireless", 4, Some(35)), "network-wireless-signal-ok-symbolic");
        assert_eq!(icon("802-11-wireless", 4, Some(10)), "network-wireless-signal-weak-symbolic");
        assert_eq!(icon("802-11-wireless", 4, None), "network-wireless-signal-weak-symbolic");
        assert_eq!(icon("802-3-ethernet", 2, None), "network-wired-no-route-symbolic");
        assert_eq!(icon("802-11-wireless", 1, Some(80)), "network-wireless-no-route-symbolic");
        assert_eq!(icon("", 1, None), "network-offline-symbolic");
        assert_eq!(icon("vpn", 4, None), "network-wired-symbolic");
    }

    #[test]
    fn the_cable_shown_is_the_one_in_use_and_only_when_plugged_in() {
        let port = |kind, state, name: &str| (kind, state, name.to_owned());
        let cable = |name: &str, on| Some(Cable { port: name.into(), on });
        assert_eq!(Cable::among(vec![port(2, 100, "wlan0"), port(1, 20, "enp4s0")]), None);
        assert_eq!(Cable::among(vec![port(1, 30, "enp4s0")]), cable("enp4s0", false));
        assert_eq!(Cable::among(vec![port(1, 30, "enp4s0"), port(1, 100, "enp5s0")]), cable("enp5s0", true));
        assert_eq!(Cable::among(vec![port(1, 100, "enp4s0"), port(1, 30, "enp5s0")]), cable("enp4s0", true));
        assert_eq!(Cable::among(vec![port(1, 70, "enp4s0")]), cable("enp4s0", true));
        assert_eq!(Cable::among(vec![port(1, 110, "enp4s0")]), cable("enp4s0", false));
    }

    #[test]
    fn battery_states_become_charging_or_plugged() {
        let battery = |state| Battery::of(true, 79.4, state).unwrap();
        assert_eq!(battery(1), Battery { percent: 79, charging: true, plugged: true });
        assert_eq!(battery(2), Battery { percent: 79, charging: false, plugged: false });
        assert_eq!(battery(4), Battery { percent: 79, charging: false, plugged: true });
        assert_eq!(battery(5), Battery { percent: 79, charging: false, plugged: true });
        assert_eq!(Battery::of(false, 0.0, 0), None);
    }

    #[test]
    fn answers_reach_their_account_and_old_numbers_stay() {
        let named = |name| Account::named(name, Provider::Claude);
        let window = |percent| Window { name: "Week".into(), percent, resets: String::new() };
        let mut facts = Facts::default();
        assert!(facts.follow(&[named("a"), named("b")]) && !facts.follow(&[named("a"), named("b")]));
        facts.hear(News::Asking(named("b")));
        facts.hear(News::Limits(named("b"), Ok(vec![window(40)])));
        assert_eq!((facts.reports[0].percent(), facts.reports[1].percent()), (None, Some(40)));
        assert_eq!(facts.asking, Some(named("b")));
        facts.hear(News::Asked("Updated 01:41".into()));
        assert_eq!((facts.asking.is_none(), facts.note.as_str()), (true, "Updated 01:41"));
        facts.follow(&[named("b"), named("c")]);
        assert_eq!(facts.reports.iter().map(Report::percent).collect::<Vec<_>>(), [Some(40), None]);
    }

    #[test]
    fn the_microphone_does_not_move_the_speaker() {
        let level = |kind, percent| Level { kind, percent, muted: false };
        let mut facts = Facts::default();
        facts.hear(News::Level(level(Kind::Speaker, 44)));
        facts.hear(News::Level(level(Kind::Mic, 90)));
        assert_eq!(facts.level.map(|level| level.percent), Some(44));
        assert_eq!(facts.mic.map(|level| level.percent), Some(90));
    }

    #[test]
    fn a_reading_that_misses_a_screen_does_not_forget_it() {
        let light = |output: &str, percent| Light {
            output: output.into(),
            percent,
            way: crate::system::brightness::Way::Panel { name: "x".into(), most: 100 },
        };
        let mut facts = Facts::default();
        facts.hear(News::Lights(vec![light("A", 10), light("B", 20)]));
        facts.hear(News::Lights(vec![light("B", 30), light("C", 40)]));
        let known: Vec<_> = facts.lights.iter().map(|l| (l.output.as_str(), l.percent)).collect();
        assert_eq!(known, [("A", 10), ("B", 30), ("C", 40)]);
    }
}
