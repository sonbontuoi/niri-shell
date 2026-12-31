use crate::{
    message::{Message, runtime_file},
    osd::{Kind, Level},
    system::{self, Words, words},
};

const STEP: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Key {
    Up,
    Down,
    Mute,
    Mic,
}

impl Key {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "up" => Self::Up,
            "down" => Self::Down,
            "mute" => Self::Mute,
            "mic" => Self::Mic,
            _ => return None,
        })
    }

    pub fn kind(self) -> Kind {
        if self == Self::Mic { Kind::Mic } else { Kind::Speaker }
    }
}

fn device(kind: Kind) -> &'static str {
    match kind {
        Kind::Speaker => "@DEFAULT_AUDIO_SINK@",
        Kind::Mic => "@DEFAULT_AUDIO_SOURCE@",
    }
}

pub fn parse(kind: Kind, said: &str) -> Option<Level> {
    let level: f64 = said.strip_prefix("Volume:")?.split_whitespace().next()?.parse().ok()?;
    Some(Level { kind, percent: (level * 100.0).round() as u32, muted: said.contains("[MUTED]") })
}

pub(crate) fn read(kind: Kind) -> Result<Level, String> {
    let said = system::ask(&["wpctl", "get-volume", device(kind)]);
    said.and_then(|said| parse(kind, &said)).ok_or_else(|| "could not read the volume".to_owned())
}

pub fn set(kind: Kind, percent: u32) -> Words {
    words(&["wpctl", "set-volume", device(kind), &format!("{percent}%")])
}

pub fn toggle(kind: Kind) -> Words {
    words(&["wpctl", "set-mute", device(kind), "toggle"])
}

pub fn orders(key: Key, now: &Level) -> Vec<Words> {
    let device = device(key.kind());
    let order = match key {
        Key::Up if now.muted => words(&["wpctl", "set-mute", device, "0"]),
        Key::Up => words(&["wpctl", "set-volume", "-l", "1.0", device, &format!("{STEP}%+")]),
        Key::Down => words(&["wpctl", "set-volume", device, &format!("{STEP}%-")]),
        Key::Mute | Key::Mic => toggle(key.kind()),
    };
    vec![order]
}

fn coming(key: Key, now: Level) -> Level {
    match key {
        Key::Up if now.muted => Level { muted: false, ..now },
        Key::Up => Level { percent: (now.percent + STEP).min(100), ..now },
        Key::Down => Level { percent: now.percent.saturating_sub(STEP), ..now },
        Key::Mute | Key::Mic => Level { muted: !now.muted, ..now },
    }
}

pub fn press(key: Key) -> Result<(), String> {
    let turn = std::fs::File::create(runtime_file("volume.lock")).map_err(|error| error.to_string())?;
    turn.lock().map_err(|error| error.to_string())?;
    let now = read(key.kind())?;
    let hoped = coming(key, now);
    let _ = Message::Level(hoped).send();
    for order in orders(key, &now) {
        system::tell(&order)?;
    }
    let real = read(key.kind())?;
    if real != hoped {
        let _ = Message::Level(real).send();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(key: Key, percent: u32, muted: bool) -> Vec<String> {
        let now = Level { kind: key.kind(), percent, muted };
        orders(key, &now).iter().map(|words| words.join(" ")).collect()
    }

    #[test]
    fn the_panel_shows_the_coming_level_before_the_sound_server_answers() {
        let now = |percent, muted| Level { kind: Kind::Speaker, percent, muted };
        assert_eq!(coming(Key::Up, now(60, false)), now(70, false));
        assert_eq!(coming(Key::Up, now(95, false)), now(100, false));
        assert_eq!(coming(Key::Up, now(60, true)), now(60, false));
        assert_eq!(coming(Key::Down, now(5, false)), now(0, false));
        assert_eq!(coming(Key::Mute, now(60, false)), now(60, true));
    }

    #[test]
    fn reads_what_wpctl_says() {
        let speaker = |percent, muted| Some(Level { kind: Kind::Speaker, percent, muted });
        assert_eq!(parse(Kind::Speaker, "Volume: 0.74\n"), speaker(74, false));
        assert_eq!(parse(Kind::Speaker, "Volume: 0.30 [MUTED]\n"), speaker(30, true));
        assert_eq!(parse(Kind::Speaker, "Could not find"), None);
    }

    #[test]
    fn louder_stops_at_full_and_softer_goes_down() {
        assert_eq!(said(Key::Up, 50, false), ["wpctl set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 10%+"]);
        assert_eq!(said(Key::Down, 50, false), ["wpctl set-volume @DEFAULT_AUDIO_SINK@ 10%-"]);
    }

    #[test]
    fn louder_while_muted_only_brings_the_sound_back() {
        assert_eq!(said(Key::Up, 50, true), ["wpctl set-mute @DEFAULT_AUDIO_SINK@ 0"]);
        assert_eq!(said(Key::Down, 50, true), ["wpctl set-volume @DEFAULT_AUDIO_SINK@ 10%-"]);
    }

    #[test]
    fn mute_keys_talk_to_their_own_device() {
        assert_eq!(said(Key::Mute, 50, false), ["wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle"]);
        assert_eq!(said(Key::Mic, 50, false), ["wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle"]);
    }
}
