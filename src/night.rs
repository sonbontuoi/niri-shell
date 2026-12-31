use serde::{Deserialize, Serialize};

pub const DAY: f32 = 6500.0;
pub const WARMTH: (u16, u16) = (1700, 6000);
const GNOME: &str = "org.gnome.settings-daemon.plugins.color";
const FULL: f32 = 65535.0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Night {
    pub on: bool,
    pub from: u16,
    pub to: u16,
    pub warmth: u16,
}

impl Default for Night {
    fn default() -> Self {
        Self { on: false, from: 20 * 60, to: 6 * 60, warmth: 3900 }
    }
}

impl Night {
    pub fn is_now(&self, minute: u16) -> bool {
        let inside = match self.from.cmp(&self.to) {
            std::cmp::Ordering::Less => (self.from..self.to).contains(&minute),
            std::cmp::Ordering::Equal => true,
            std::cmp::Ordering::Greater => minute >= self.from || minute < self.to,
        };
        self.on && inside
    }

    pub fn kelvin(&self, minute: u16) -> f32 {
        if self.is_now(minute) { f32::from(self.warmth.clamp(WARMTH.0, WARMTH.1)) } else { DAY }
    }

    pub fn from_gnome(ask: impl Fn(&str, &str) -> String) -> Self {
        let usual = Self::default();
        let said = |key: &str| ask(GNOME, &format!("night-light-{key}"));
        let time = |key: &str| said(key).parse::<f32>().ok().map(|hours| (hours * 60.0).round() as u16 % 1440);
        Self {
            on: said("enabled") == "true",
            from: time("schedule-from").unwrap_or(usual.from),
            to: time("schedule-to").unwrap_or(usual.to),
            warmth: said("temperature").rsplit(' ').next().and_then(|k| k.parse().ok()).unwrap_or(usual.warmth),
        }
    }
}

pub fn clock(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

fn light(kelvin: f32) -> [f32; 3] {
    let t = kelvin.clamp(1000.0, DAY) / 100.0;
    [255.0, 99.470_8 * t.ln() - 161.119_57, 138.517_73 * (t - 10.0).max(1.0).ln() - 305.044_8]
}

pub fn ramps(size: usize, kelvin: f32) -> Vec<u16> {
    let (day, now) = (light(DAY), light(kelvin));
    let steps = size.saturating_sub(1).max(1) as f32;
    let share = |color: usize| (now[color] / day[color]).clamp(0.0, 1.0);
    let line = |color| (0..size).map(move |step| (step as f32 / steps * FULL * share(color)).round() as u16);
    (0..3).flat_map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIGHT: Night = Night { on: true, from: 22 * 60, to: 6 * 60, warmth: 3904 };

    #[test]
    fn the_night_may_cross_midnight() {
        let nights = [21 * 60 + 59, 22 * 60, 23 * 60 + 59, 0, 5 * 60 + 59, 6 * 60, 12 * 60].map(|m| NIGHT.is_now(m));
        assert_eq!(nights, [false, true, true, true, true, false, false]);
        let nap = Night { from: 13 * 60, to: 14 * 60, ..NIGHT };
        assert_eq!([779, 780, 839, 840, 0].map(|m| nap.is_now(m)), [false, true, true, false, false]);
        assert!(!Night { on: false, ..NIGHT }.is_now(0) && Night { from: 60, to: 60, ..NIGHT }.is_now(700));
        assert_eq!((NIGHT.kelvin(0), NIGHT.kelvin(720)), (3904.0, DAY));
    }

    #[test]
    fn day_leaves_the_colors_alone_and_night_takes_the_blue_away() {
        let day = ramps(256, DAY);
        assert_eq!((day.len(), day[0], day[255], day[511], day[767]), (768, 0, 65535, 65535, 65535));
        assert_eq!(day[128], 32896);
        let night = ramps(256, 3904.0);
        assert_eq!(night[255], 65535);
        assert!(night[511] < 55000 && night[767] < 45000 && night[767] > 35000, "{} {}", night[511], night[767]);
        assert!(night[..256].is_sorted() && night[256..512].is_sorted() && night[512..].is_sorted());
        assert_eq!(ramps(0, 3904.0).len() + ramps(1, 3904.0).len(), 3);
    }

    #[test]
    fn habits_from_gnome_are_kept() {
        let said = |_: &str, key: &str| match key {
            "night-light-enabled" => "true",
            "night-light-schedule-from" => "22.5",
            "night-light-schedule-to" => "6.0",
            _ => "uint32 3904",
        };
        let night = Night::from_gnome(|schema, key| said(schema, key).to_owned());
        assert_eq!(night, Night { from: 22 * 60 + 30, ..NIGHT });
        assert_eq!(Night::from_gnome(|_, _| String::new()), Night::default());
        assert_eq!(clock(night.from), "22:30");
    }
}
