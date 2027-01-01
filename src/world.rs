use crate::calendar;
use chrono::{DateTime, FixedOffset};
use jiff::{Timestamp, tz::TimeZone};
use niri_shell_tongue::say;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs};

pub const MOST: usize = 12;
const ZONES: &str = "/usr/share/zoneinfo/zone.tab";
const COUNTRIES: &str = "/usr/share/zoneinfo/iso3166.tab";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct World {
    pub zones: Vec<String>,
    pub shown: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub zone: String,
    pub city: String,
    pub clock: String,
    pub about: String,
    pub days: i64,
    pub shown: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub zone: String,
    pub name: String,
}

impl World {
    pub fn places(&self, now: DateTime<FixedOffset>, twelve: bool) -> Vec<Place> {
        let zones = self.zones.iter().take(MOST);
        let mut places: Vec<Place> = zones.filter_map(|zone| Place::at(zone, now, twelve)).collect();
        let chosen = places.iter().position(|place| place.zone == self.shown).unwrap_or(0);
        if let Some(place) = places.get_mut(chosen) {
            place.shown = true;
        }
        places
    }

    pub fn add(&mut self, zone: &str) -> bool {
        let fits = self.zones.len() < MOST && self.zones.iter().all(|known| known != zone);
        if fits {
            self.zones.push(zone.to_owned());
        }
        fits
    }

    pub fn remove(&mut self, zone: &str) {
        self.zones.retain(|known| known != zone);
    }
}

impl Place {
    fn at(zone: &str, now: DateTime<FixedOffset>, twelve: bool) -> Option<Self> {
        let moment = Timestamp::from_second(now.timestamp()).ok()?;
        let offset = TimeZone::get(zone).ok()?.to_offset(moment).seconds();
        let there = now.with_timezone(&FixedOffset::east_opt(offset)?);
        let form = if twelve { "%-I:%M %p" } else { "%H:%M" };
        let date = calendar::written(|form| there.format(form).to_string(), "%a, %b %-d", "%a %-d/%-m");
        let days = (there.date_naive() - now.date_naive()).num_days();
        let day = match days {
            -1 => format!("{}, {date}", say!("Yesterday")),
            0 => format!("{}, {date}", say!("Today")),
            1 => format!("{}, {date}", say!("Tomorrow")),
            _ => date,
        };
        Some(Self {
            zone: zone.to_owned(),
            city: city(zone),
            clock: calendar::written(|form| there.format(form).to_string(), form, form),
            about: format!("{day} · {}", distance((offset - now.offset().local_minus_utc()) / 60)),
            days,
            shown: false,
        })
    }

    pub fn brief(&self) -> String {
        let (city, clock) = (&self.city, &self.clock);
        match self.days {
            0 => format!("{city} {clock}"),
            days if days < 0 => format!("{city} {clock} −{}", -days),
            days => format!("{city} {clock} +{days}"),
        }
    }
}

fn distance(minutes: i32) -> String {
    let (hours, rest) = (minutes.abs() / 60, minutes.abs() % 60);
    let length = match (hours, rest) {
        (0, 0) => return say!("same time as here").to_owned(),
        (0, rest) => say!("{} min", rest),
        (hours, 0) => say!("{} h", hours),
        (hours, rest) => say!("{} h {} min", hours, rest),
    };
    if minutes < 0 { say!("{} behind", length) } else { say!("{} ahead", length) }
}

pub fn city(zone: &str) -> String {
    zone.rsplit('/').next().unwrap_or(zone).replace('_', " ")
}

pub fn choices() -> Vec<Choice> {
    let read = |path| fs::read_to_string(path).unwrap_or_default();
    listed(&read(ZONES), &read(COUNTRIES))
}

fn listed(zones: &str, countries: &str) -> Vec<Choice> {
    let countries: HashMap<&str, &str> = countries.lines().filter_map(|line| line.split_once('\t')).collect();
    let choice = |line: &str| {
        let mut parts = line.split('\t');
        let (code, zone) = (parts.next()?, parts.nth(1)?);
        let country = countries.get(code)?;
        let part = parts.next().map_or_else(String::new, |part| format!(" · {part}"));
        Some(Choice { zone: zone.to_owned(), name: format!("{}, {country}{part}", city(zone)) })
    };
    let mut all: Vec<Choice> = zones.lines().filter(|line| !line.starts_with('#')).filter_map(choice).collect();
    all.push(Choice { zone: "UTC".into(), name: "UTC".into() });
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(zones: &[&str], shown: &str) -> World {
        World { zones: zones.iter().map(|zone| (*zone).to_owned()).collect(), shown: shown.into() }
    }

    fn at(written: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(written).unwrap()
    }

    fn clocks(world: &World, now: &str, twelve: bool) -> Vec<String> {
        world.places(at(now), twelve).into_iter().map(|place| place.clock).collect()
    }

    const CITIES: [&str; 3] = ["America/New_York", "Europe/London", "Asia/Tokyo"];
    const MORNING: &str = "2027-01-01T08:04:00+07:00";

    #[test]
    fn every_place_has_its_own_hour_and_day() {
        let places = world(&CITIES, "").places(at(MORNING), false);
        let told: Vec<_> = places.iter().map(|p| (p.city.as_str(), p.clock.as_str(), p.about.as_str())).collect();
        assert_eq!(
            told,
            [
                ("New York", "20:04", "Yesterday, Thu, Dec 31 · 12 h behind"),
                ("London", "01:04", "Today, Fri, Jan 1 · 7 h behind"),
                ("Tokyo", "10:04", "Today, Fri, Jan 1 · 2 h ahead"),
            ]
        );
    }

    #[test]
    fn summer_time_changes_by_itself() {
        let london = world(&["Europe/London"], "");
        assert_eq!(clocks(&london, "2027-03-28T07:59:00+07:00", false), ["00:59"]);
        assert_eq!(clocks(&london, "2027-03-28T08:00:00+07:00", false), ["02:00"]);
        assert_eq!(clocks(&world(&["America/New_York"], ""), "2027-07-01T08:04:00+07:00", false), ["21:04"]);
    }

    #[test]
    fn hours_can_be_told_by_twelve() {
        assert_eq!(clocks(&world(&CITIES, ""), MORNING, true), ["8:04 PM", "1:04 AM", "10:04 AM"]);
    }

    #[test]
    fn distances_come_in_hours_and_minutes() {
        let about = |zone: &str, now: &str| world(&[zone], "").places(at(now), false).remove(0).about;
        assert_eq!(about("Asia/Kolkata", MORNING), "Today, Fri, Jan 1 · 1 h 30 min behind");
        assert_eq!(about("Asia/Ho_Chi_Minh", MORNING), "Today, Fri, Jan 1 · same time as here");
        assert_eq!(about("Asia/Yangon", "2027-01-01T08:04:00+06:00"), "Today, Fri, Jan 1 · 30 min ahead");
        assert_eq!(about("Pacific/Auckland", "2027-01-01T20:04:00+07:00"), "Tomorrow, Sat, Jan 2 · 6 h ahead");
    }

    #[test]
    fn the_bar_tells_the_place_the_hour_and_another_day() {
        let brief = |zone: &str, now: &str| world(&[zone], "").places(at(now), false).remove(0).brief();
        assert_eq!(brief("America/New_York", MORNING), "New York 20:04 −1");
        assert_eq!(brief("Europe/London", MORNING), "London 01:04");
        assert_eq!(brief("Pacific/Auckland", "2027-01-01T20:04:00+07:00"), "Auckland 02:04 +1");
    }

    #[test]
    fn one_place_is_in_the_bar_even_when_the_chosen_one_is_gone() {
        let shown = |zones: &[&str], chosen: &str| {
            let places = world(zones, chosen).places(at(MORNING), false);
            places.into_iter().filter(|place| place.shown).map(|place| place.city).collect::<Vec<_>>()
        };
        assert_eq!(shown(&CITIES, "Asia/Tokyo"), ["Tokyo"]);
        assert_eq!(shown(&CITIES, "Asia/Seoul"), ["New York"]);
        assert_eq!(shown(&["Nowhere/Land", "Europe/London"], "Nowhere/Land"), ["London"]);
        assert!(shown(&[], "Asia/Tokyo").is_empty());
    }

    #[test]
    fn a_place_is_added_once_and_there_is_an_end_to_it() {
        let mut world = world(&CITIES, "");
        assert!(!world.add("Asia/Tokyo"));
        assert!(world.add("Asia/Seoul"));
        assert_eq!(world.zones.last().unwrap(), "Asia/Seoul");
        world.remove("Europe/London");
        assert_eq!(world.zones, ["America/New_York", "Asia/Tokyo", "Asia/Seoul"]);
        world.zones = vec!["Asia/Tokyo".into(); MOST];
        assert!(!world.add("Asia/Seoul"));
    }

    #[test]
    fn cities_read_like_names() {
        assert_eq!(city("America/Argentina/Buenos_Aires"), "Buenos Aires");
        assert_eq!(city("UTC"), "UTC");
    }

    #[test]
    fn places_to_choose_from_carry_their_country() {
        let all = choices();
        let name = |zone: &str| all.iter().find(|choice| choice.zone == zone).map(|choice| choice.name.as_str());
        assert_eq!(name("America/New_York"), Some("New York, United States · Eastern (most areas)"));
        assert_eq!(name("Europe/Amsterdam"), Some("Amsterdam, Netherlands"));
        assert_eq!(name("UTC"), Some("UTC"));
        assert!(all.is_sorted_by(|a, b| a.name <= b.name));
    }
}
