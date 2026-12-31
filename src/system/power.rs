use super::{Words, ask, tied, words};
use niri_shell_tongue::say;
use std::path::PathBuf;

pub const SERVICE: &str = "xyz.ljones.Asusd";
pub const PATH: &str = "/xyz/ljones";
pub const INTERFACE: &str = "xyz.ljones.Platform";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Quiet,
    Balanced,
    Performance,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Quiet, Self::Balanced, Self::Performance];

    pub fn of(number: u32) -> Option<Self> {
        match number {
            0 => Some(Self::Balanced),
            1 => Some(Self::Performance),
            2 | 3 => Some(Self::Quiet),
            _ => None,
        }
    }

    pub fn number(self) -> u32 {
        match self {
            Self::Balanced => 0,
            Self::Performance => 1,
            Self::Quiet => 2,
        }
    }

    pub fn name(self) -> &'static str {
        [say!("Quiet"), say!("Balanced"), say!("Performance")][self as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supply {
    Now,
    Plugged,
    Battery,
}

impl Supply {
    fn key(self) -> &'static str {
        ["PlatformProfile", "PlatformProfileOnAc", "PlatformProfileOnBattery"][self as usize]
    }
}

const LIMIT: &str = "ChargeControlEndThreshold";

#[derive(Debug, Clone, PartialEq)]
pub struct Control {
    pub limit: u32,
    pub now: Mode,
    pub plugged: Mode,
    pub battery: Mode,
}

impl Control {
    fn parse(said: &str) -> Option<Self> {
        let numbers: Vec<u32> = said
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok()?["data"].as_u64()?.try_into().ok())
            .collect();
        let [limit, now, plugged, battery] = numbers[..] else { return None };
        Some(Self { limit, now: Mode::of(now)?, plugged: Mode::of(plugged)?, battery: Mode::of(battery)? })
    }

    pub fn read() -> Option<Self> {
        let keys = [LIMIT, Supply::Now.key(), Supply::Plugged.key(), Supply::Battery.key()];
        let question = ["busctl", "--system", "--json=short", "get-property", SERVICE, PATH, INTERFACE];
        Self::parse(&ask(&[question.as_slice(), &keys].concat())?)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub percent: u32,
    pub state: &'static str,
    pub health: Option<u32>,
    pub cycles: Option<u32>,
}

impl Cell {
    fn from_files(file: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let said = |name: &str| file(name).map(|text| text.trim().to_owned());
        let number = |name: &str| said(name)?.parse::<u64>().ok().filter(|number| *number > 0);
        if said("type")? != "Battery" || said("scope").is_some_and(|scope| scope == "Device") {
            return None;
        }
        let state = match said("status")?.as_str() {
            "Charging" => say!("Charging"),
            "Discharging" => say!("On battery"),
            "Full" => say!("Plugged in, full"),
            _ => say!("Plugged in, not charging"),
        };
        let worn =
            |now: &str, new: &str| Some(((number(now)? * 100 + number(new)? / 2) / number(new)?).min(100) as u32);
        Some(Self {
            percent: said("capacity")?.parse().ok()?,
            state,
            health: worn("charge_full", "charge_full_design").or_else(|| worn("energy_full", "energy_full_design")),
            cycles: number("cycle_count").map(|count| count as u32),
        })
    }

    fn read() -> Option<Self> {
        let places = std::fs::read_dir("/sys/class/power_supply").ok()?.flatten().map(|entry| entry.path());
        let mut places: Vec<PathBuf> = places.collect();
        places.sort();
        places.iter().find_map(|place| Self::from_files(|name| std::fs::read_to_string(place.join(name)).ok()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Supplies {
    pub cell: Option<Cell>,
    pub control: Option<Control>,
}

pub fn read() -> Option<Supplies> {
    let found = Supplies { cell: Cell::read(), control: Control::read() };
    (found.cell.is_some() || found.control.is_some()).then_some(found)
}

fn put(key: &str, kind: &str, value: u32) -> Words {
    words(&["busctl", "--system", "set-property", SERVICE, PATH, INTERFACE, key, kind, &value.to_string()])
}

pub fn listen() -> Words {
    tied(&["gdbus", "monitor", "--system", "--dest", SERVICE, "--object-path", PATH])
}

pub fn is_news(line: &str) -> bool {
    line.contains("PropertiesChanged")
}

pub fn set_mode(mode: Mode) -> Words {
    set_mode_for(Supply::Now, mode)
}

pub fn set_mode_for(supply: Supply, mode: Mode) -> Words {
    put(supply.key(), "u", mode.number())
}

pub fn set_limit(percent: u32) -> Words {
    put(LIMIT, "y", percent.clamp(20, 100))
}

pub fn fill_once() -> Words {
    words(&["busctl", "--system", "call", SERVICE, PATH, INTERFACE, "OneShotFullCharge"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_go_round_and_are_set_by_number() {
        for mode in Mode::ALL {
            assert_eq!(Mode::of(mode.number()), Some(mode));
            assert!(set_mode(mode).join(" ").ends_with(&format!("PlatformProfile u {}", mode.number())));
        }
        assert_eq!(Mode::of(3), Some(Mode::Quiet));
        assert_eq!(Mode::of(9), None);
    }

    #[test]
    fn asusd_answers_become_limits_and_modes() {
        let said = "{\"type\":\"y\",\"data\":79}\n{\"type\":\"u\",\"data\":1}\n{\"type\":\"u\",\"data\":1}\n{\"type\":\"u\",\"data\":2}\n";
        let control = Control { limit: 79, now: Mode::Performance, plugged: Mode::Performance, battery: Mode::Quiet };
        assert_eq!(Control::parse(said), Some(control));
        assert_eq!(Control::parse(""), None);
        assert!(set_limit(10).join(" ").ends_with("ChargeControlEndThreshold y 20"));
        assert!(set_mode_for(Supply::Battery, Mode::Quiet).join(" ").ends_with("PlatformProfileOnBattery u 2"));
    }

    #[test]
    fn a_battery_tells_its_health() {
        let file = |name: &str| {
            let values = [("type", "Battery"), ("capacity", "79"), ("status", "Not charging"), ("cycle_count", "312")];
            let more = [("charge_full", "2700000"), ("charge_full_design", "3000000")];
            values.iter().chain(&more).find(|(key, _)| *key == name).map(|(_, value)| value.to_string())
        };
        let cell = Cell::from_files(file).unwrap();
        assert_eq!((cell.percent, cell.health, cell.cycles), (79, Some(90), Some(312)));
        assert_eq!(cell.state, "Plugged in, not charging");
        assert_eq!(Cell::from_files(|name| (name == "type").then(|| "Mains".into())), None);
    }
}
