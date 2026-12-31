use chrono::{Datelike, Days, NaiveDate};
use niri_shell_tongue::say;
use std::f64::consts::PI;

const ZONE: f64 = 7.0 / 24.0;
const MONTH: f64 = 29.530588853;
const EPOCH: f64 = 2_415_021.076_998_695;
const BEFORE_CE: i64 = 1_721_425;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lunar {
    pub day: u8,
    pub month: u8,
    pub leap: bool,
    pub year: i32,
}

fn number(date: NaiveDate) -> i64 {
    i64::from(date.num_days_from_ce()) + BEFORE_CE
}

fn new_moon(count: i64) -> i64 {
    let k = count as f64;
    let t = k / 1236.85;
    let (t2, t3) = (t * t, t * t * t);
    let sin = |degrees: f64| (degrees * PI / 180.0).sin();
    let mean = 2_415_020.759_33 + 29.53058868 * k + 0.0001178 * t2 - 0.000000155 * t3
        + 0.00033 * sin(166.56 + 132.87 * t - 0.009173 * t2);
    let sun = 359.2242 + 29.10535608 * k - 0.0000333 * t2 - 0.00000347 * t3;
    let moon = 306.0253 + 385.81691806 * k + 0.0107306 * t2 + 0.00001236 * t3;
    let node = 21.2964 + 390.67050646 * k - 0.0016528 * t2 - 0.00000239 * t3;
    let shift = (0.1734 - 0.000393 * t) * sin(sun) + 0.0021 * sin(2.0 * sun) - 0.4068 * sin(moon)
        + 0.0161 * sin(2.0 * moon)
        - 0.0004 * sin(3.0 * moon)
        + 0.0104 * sin(2.0 * node)
        - 0.0051 * sin(sun + moon)
        - 0.0074 * sin(sun - moon)
        + 0.0004 * sin(2.0 * node + sun)
        - 0.0004 * sin(2.0 * node - sun)
        - 0.0006 * sin(2.0 * node + moon)
        + 0.0010 * sin(2.0 * node - moon)
        + 0.0005 * sin(2.0 * moon + sun);
    let drift = -0.000278 + 0.000265 * t + 0.000262 * t2;
    (mean + shift - drift + 0.5 + ZONE).floor() as i64
}

fn sun_sector(day: i64) -> i64 {
    let t = (day as f64 - 0.5 - ZONE - 2_451_545.0) / 36525.0;
    let t2 = t * t;
    let sin = |degrees: f64| (degrees * PI / 180.0).sin();
    let mean = 357.52910 + 35999.05030 * t - 0.0001559 * t2 - 0.00000048 * t * t2;
    let long = 280.46645
        + 36000.76983 * t
        + 0.0003032 * t2
        + (1.914600 - 0.004817 * t - 0.000014 * t2) * sin(mean)
        + (0.019993 - 0.000101 * t) * sin(2.0 * mean)
        + 0.000290 * sin(3.0 * mean);
    (long.rem_euclid(360.0) / 30.0).floor() as i64
}

fn eleventh_month(year: i32) -> i64 {
    let last = i64::from(NaiveDate::from_ymd_opt(year, 12, 31).unwrap_or_default().num_days_from_ce()) + BEFORE_CE;
    let count = ((last - 2_415_021) as f64 / MONTH).floor() as i64;
    let start = new_moon(count);
    if sun_sector(start) >= 9 { new_moon(count - 1) } else { start }
}

fn leap_place(eleventh: i64) -> i64 {
    let count = ((eleventh as f64 - EPOCH) / MONTH + 0.5).floor() as i64;
    let sector = |place: i64| sun_sector(new_moon(count + place));
    (2..14).find(|place| sector(*place) == sector(place - 1)).unwrap_or(14) - 1
}

pub fn lunar(date: NaiveDate) -> Lunar {
    let day = number(date);
    let count = ((day as f64 - EPOCH) / MONTH).floor() as i64;
    let start = Some(new_moon(count + 1)).filter(|start| *start <= day).unwrap_or_else(|| new_moon(count));
    let here = eleventh_month(date.year());
    let (first, next, mut year) = if here >= start {
        (eleventh_month(date.year() - 1), here, date.year())
    } else {
        (here, eleventh_month(date.year() + 1), date.year() + 1)
    };
    let past = (start - first) / 29;
    let mut month = past + 11;
    let mut leap = false;
    if next - first > 365 {
        let place = leap_place(first);
        if past >= place {
            month -= 1;
            leap = past == place;
        }
    }
    if month > 12 {
        month -= 12;
    }
    if month >= 11 && past < 4 {
        year -= 1;
    }
    Lunar { day: (day - start + 1) as u8, month: month as u8, leap, year }
}

pub fn year_name(year: i32) -> String {
    let stems = ["Giáp", "Ất", "Bính", "Đinh", "Mậu", "Kỷ", "Canh", "Tân", "Nhâm", "Quý"];
    let animals = ["Tý", "Sửu", "Dần", "Mão", "Thìn", "Tỵ", "Ngọ", "Mùi", "Thân", "Dậu", "Tuất", "Hợi"];
    let at = |shift: i32, count: i32| (year + shift).rem_euclid(count) as usize;
    format!("{} {}", stems[at(6, 10)], animals[at(8, 12)])
}

pub fn feast(date: NaiveDate) -> Option<&'static str> {
    match (date.month(), date.day()) {
        (1, 1) => return Some(say!("New Year's Day")),
        (4, 30) => return Some(say!("Reunification Day")),
        (5, 1) => return Some(say!("Labour Day")),
        (9, 2) => return Some(say!("National Day")),
        _ => {}
    }
    let now = lunar(date);
    match (now.month, now.day) {
        _ if now.leap => None,
        (1, 1..=3) => Some(say!("Lunar New Year")),
        (3, 10) => Some(say!("Hung Kings' Day")),
        (8, 15) => Some(say!("Mid-Autumn Festival")),
        (12, 23) => Some(say!("Kitchen Gods' Day")),
        (12, 29..) if lunar(date + Days::new(1)).day == 1 => Some(say!("Lunar New Year's Eve")),
        _ => None,
    }
}

const DAYS: [(&str, &str); 14] = [
    ("Monday", "Thứ Hai"),
    ("Tuesday", "Thứ Ba"),
    ("Wednesday", "Thứ Tư"),
    ("Thursday", "Thứ Năm"),
    ("Friday", "Thứ Sáu"),
    ("Saturday", "Thứ Bảy"),
    ("Sunday", "Chủ Nhật"),
    ("Mon", "T2"),
    ("Tue", "T3"),
    ("Wed", "T4"),
    ("Thu", "T5"),
    ("Fri", "T6"),
    ("Sat", "T7"),
    ("Sun", "CN"),
];

pub fn written(form: impl Fn(&str) -> String, english: &str, vietnamese: &str) -> String {
    if !niri_shell_tongue::vietnamese() {
        return form(english);
    }
    named(form(vietnamese))
}

fn named(said: String) -> String {
    let said = said.replace("AM", "SA").replace("PM", "CH");
    DAYS.iter().fold(said, |said, (day, name)| said.replace(day, name))
}

pub fn weeks(month: NaiveDate) -> Vec<NaiveDate> {
    let first = month.with_day(1).unwrap_or(month);
    let monday = first - Days::new(first.weekday().num_days_from_monday().into());
    monday.iter_days().take(42).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn short(date: NaiveDate) -> (u8, u8, bool, i32) {
        let lunar = lunar(date);
        (lunar.day, lunar.month, lunar.leap, lunar.year)
    }

    #[test]
    fn days_and_halves_of_the_day_have_vietnamese_names() {
        assert_eq!(named("Wed, 30/12   8:40 AM".into()), "T4, 30/12   8:40 SA");
        assert_eq!(named("Sunday, 3 tháng 1  ·  PM".into()), "Chủ Nhật, 3 tháng 1  ·  CH");
        assert_eq!(named("Thursday".into()), "Thứ Năm");
    }

    #[test]
    fn the_lunar_year_starts_when_it_does_in_vietnam() {
        for (date, year) in [
            (day(1985, 1, 21), 1985),
            (day(2007, 2, 17), 2007),
            (day(2025, 1, 29), 2025),
            (day(2026, 2, 17), 2026),
            (day(2027, 2, 6), 2027),
        ] {
            assert_eq!(short(date), (1, 1, false, year));
            assert_eq!(feast(date), Some("Lunar New Year"));
            assert_eq!(feast(date.pred_opt().unwrap()), Some("Lunar New Year's Eve"));
        }
    }

    #[test]
    fn leap_months_are_marked() {
        assert_eq!(short(day(2023, 3, 22)), (1, 2, true, 2023));
        assert_eq!(short(day(2025, 7, 25)), (1, 6, true, 2025));
        assert_eq!(short(day(2025, 8, 23)), (1, 7, false, 2025));
        assert_eq!(short(day(2026, 12, 30)), (22, 11, false, 2026));
    }

    #[test]
    fn every_lunar_month_counts_up_from_one() {
        let mut before = lunar(day(2019, 12, 31));
        for date in day(2020, 1, 1).iter_days().take(4000) {
            let now = lunar(date);
            assert!(now.day == before.day + 1 || (now.day == 1 && before.day >= 29), "{date} {before:?} {now:?}");
            before = now;
        }
    }

    #[test]
    fn a_month_is_six_weeks_from_monday() {
        let days = weeks(day(2026, 12, 1));
        assert_eq!((days[0], days[1], days[41]), (day(2026, 11, 30), day(2026, 12, 1), day(2027, 1, 10)));
        assert_eq!(weeks(day(2027, 2, 1))[0], day(2027, 2, 1));
        assert!(weeks(day(2028, 2, 1)).contains(&day(2028, 2, 29)));
    }

    #[test]
    fn feasts_and_year_names() {
        assert_eq!(feast(day(2026, 4, 26)), Some("Hung Kings' Day"));
        assert_eq!(feast(day(2026, 9, 2)), Some("National Day"));
        assert_eq!(feast(day(2026, 12, 30)), None);
        assert_eq!((year_name(2026), year_name(2024)), ("Bính Ngọ".to_owned(), "Giáp Thìn".to_owned()));
    }
}
