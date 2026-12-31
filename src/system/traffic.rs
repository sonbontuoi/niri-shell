use std::time::Instant;

#[derive(Debug, Clone, PartialEq)]
pub struct Traffic {
    pub at: Instant,
    pub counts: Vec<Count>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Count {
    pub device: String,
    pub received: u64,
    pub sent: u64,
}

pub fn read() -> Option<Traffic> {
    let devices = std::fs::read_dir("/sys/class/net").ok()?;
    let count = |device: String| {
        let bytes = |way: &str| {
            let path = format!("/sys/class/net/{device}/statistics/{way}_bytes");
            std::fs::read_to_string(path).ok()?.trim().parse().ok()
        };
        Some(Count { received: bytes("rx")?, sent: bytes("tx")?, device })
    };
    let counts = devices.flatten().filter_map(|entry| count(entry.file_name().into_string().ok()?)).collect();
    Some(Traffic { at: Instant::now(), counts })
}

impl Traffic {
    pub fn of(&self, device: &str) -> Option<&Count> {
        self.counts.iter().find(|count| count.device == device)
    }
}

pub fn rate(before: &Traffic, after: &Traffic, device: &str) -> Option<(f64, f64)> {
    let seconds = after.at.checked_duration_since(before.at)?.as_secs_f64();
    let (old, new) = (before.of(device)?, after.of(device)?);
    let speed = |old: u64, new: u64| Some(new.checked_sub(old)? as f64 / seconds);
    if seconds > 0.0 { Some((speed(old.received, new.received)?, speed(old.sent, new.sent)?)) } else { None }
}

pub fn amount(bytes: f64) -> String {
    match bytes / 1000.0 {
        kilo if kilo < 999.5 => format!("{} KB", kilo.round()),
        kilo if kilo < 999_500.0 => short(kilo / 1000.0, "MB"),
        kilo => short(kilo / 1_000_000.0, "GB"),
    }
}

pub fn link(megabits: u32) -> String {
    if megabits < 1000 { format!("{megabits} Mbps") } else { short(f64::from(megabits) / 1000.0, "Gbps") }
}

fn short(value: f64, unit: &str) -> String {
    let digits = if value < 99.95 { format!("{value:.1}") } else { format!("{value:.0}") };
    format!("{} {unit}", digits.trim_end_matches(".0"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(seconds: u64, received: u64, sent: u64, start: Instant) -> Traffic {
        let counts = vec![Count { device: "eth0".into(), received, sent }];
        Traffic { at: start + Duration::from_secs(seconds), counts }
    }

    #[test]
    fn rate_is_the_change_over_the_time_between() {
        let start = Instant::now();
        let before = at(0, 1000, 500, start);
        assert_eq!(rate(&before, &at(2, 5000, 700, start), "eth0"), Some((2000.0, 100.0)));
        assert_eq!(rate(&before, &at(2, 5000, 700, start), "eth9"), None);
        assert_eq!(rate(&before, &before, "eth0"), None);
        assert_eq!(rate(&before, &at(2, 10, 700, start), "eth0"), None);
    }

    #[test]
    fn amounts_read_at_a_glance() {
        let shown = [0.0, 999.0, 1500.0, 84_400.0, 1_240_000.0, 125_000_000.0, 3_260_000_000.0].map(amount);
        assert_eq!(shown, ["0 KB", "1 KB", "2 KB", "84 KB", "1.2 MB", "125 MB", "3.3 GB"]);
    }

    #[test]
    fn link_speed_in_round_units() {
        assert_eq!([100, 1000, 2500, 10_000].map(link), ["100 Mbps", "1 Gbps", "2.5 Gbps", "10 Gbps"]);
    }
}
