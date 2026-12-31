use super::{Words, ask, words};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Time {
    pub zone: String,
    pub automatic: bool,
    pub synced: bool,
}

pub fn read() -> Option<Time> {
    parse(&ask(&["timedatectl", "show"])?)
}

fn parse(said: &str) -> Option<Time> {
    let value = |key: &str| said.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('='));
    Some(Time {
        zone: value("Timezone")?.to_owned(),
        automatic: value("NTP") == Some("yes"),
        synced: value("NTPSynchronized") == Some("yes"),
    })
}

pub fn zones() -> Vec<String> {
    ask(&["timedatectl", "list-timezones"]).unwrap_or_default().lines().map(str::to_owned).collect()
}

pub fn set_zone(zone: &str) -> Words {
    words(&["timedatectl", "set-timezone", zone])
}

pub fn set_automatic(on: bool) -> Words {
    words(&["timedatectl", "set-ntp", if on { "true" } else { "false" }])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timedatectl_is_understood() {
        let said = "Timezone=Asia/Ho_Chi_Minh\nLocalRTC=no\nCanNTP=yes\nNTP=yes\nNTPSynchronized=yes\n";
        assert_eq!(parse(said), Some(Time { zone: "Asia/Ho_Chi_Minh".into(), automatic: true, synced: true }));
        assert_eq!(parse(""), None);
        assert_eq!(set_zone("Asia/Tokyo").join(" "), "timedatectl set-timezone Asia/Tokyo");
    }
}
