use crate::{config::Config, film::Request, osd::Level, system::look::Look};
use serde::{Deserialize, Serialize};
use std::{io, os::unix::net::UnixDatagram, path::PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Message {
    Level(Level),
    Shine(i32),
    Shone { output: String, percent: u32 },
    Project,
    Apps,
    Clipboard,
    Power,
    Look,
    MirrorLost,
    Preview { config: Box<Config>, before: Look, from: i32 },
    PreviewOver,
    Capturing(bool),
    Film(Request),
    FilmKey,
    Locking,
}

impl Message {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok()
    }

    fn line(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn send(&self) -> io::Result<()> {
        UnixDatagram::unbound()?.send_to(self.line().as_bytes(), mailbox()).map(drop)
    }
}

pub fn runtime_file(kind: &str) -> PathBuf {
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_default().replace('/', "-");
    PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default()).join(format!("niri-shell-{display}.{kind}"))
}

pub fn mailbox() -> PathBuf {
    runtime_file("sock")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osd::Kind;

    #[test]
    fn a_message_survives_the_trip() {
        let sent = Message::Level(Level { kind: Kind::Mic, percent: 40, muted: true });
        assert_eq!(Message::parse(sent.line().as_bytes()), Some(sent));
        assert_eq!(Message::parse(b"rubbish"), None);
        let config = Config { wallpaper: Some("/ảnh/núi.png".into()), ..Config::default() };
        let sent = Message::Preview { config: Box::new(config), before: Look::default(), from: 7 };
        assert_eq!(Message::parse(sent.line().as_bytes()), Some(sent));
    }
}
