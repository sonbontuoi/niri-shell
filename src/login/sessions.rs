use std::path::Path;

const FOLDER: &str = "/usr/share/wayland-sessions";
const USUAL: &str = "/usr/local/sbin:/usr/local/bin:/usr/bin";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Session {
    pub id: String,
    pub name: String,
    pub exec: String,
    desktops: String,
}

impl Session {
    pub fn env(&self) -> Vec<String> {
        [
            ("XDG_SESSION_TYPE", "wayland"),
            ("XDG_CURRENT_DESKTOP", &self.desktops),
            ("XDG_SESSION_DESKTOP", &self.id),
            ("DESKTOP_SESSION", &self.id),
        ]
        .map(|(name, value)| format!("{name}={value}"))
        .into()
    }
}

pub(super) fn all() -> Vec<Session> {
    let files = std::fs::read_dir(FOLDER).into_iter().flatten().flatten().map(|entry| entry.path());
    let mut sessions: Vec<Session> = files
        .filter(|path| path.extension().is_some_and(|kind| kind == "desktop"))
        .filter_map(|path| parse(path.file_stem()?.to_str()?, &std::fs::read_to_string(&path).ok()?))
        .collect();
    sessions.sort_by_key(|session| session.name.to_lowercase());
    sessions
}

fn installed(program: &str) -> bool {
    USUAL.split(':').any(|dir| Path::new(dir).join(program).is_file())
}

fn parse(id: &str, text: &str) -> Option<Session> {
    let entry = text.split("\n[").find_map(|part| part.trim_start_matches('[').strip_prefix("Desktop Entry]"))?;
    let value = |key: &str| {
        let mut pairs = entry.lines().filter_map(|line| line.split_once('='));
        pairs.find(|(name, _)| name.trim() == key).map(|(_, value)| value.trim()).filter(|value| !value.is_empty())
    };
    let hidden = ["Hidden", "NoDisplay"].iter().any(|key| value(key) == Some("true"));
    if hidden || value("TryExec").is_some_and(|program| !installed(program)) {
        return None;
    }
    let name = value("Name")?;
    let name = name.strip_suffix(" (Wayland)").unwrap_or(name).to_owned();
    let desktops = value("DesktopNames").unwrap_or(id).trim_matches(';').replace(';', ":");
    Some(Session { id: id.to_owned(), name, exec: value("Exec")?.to_owned(), desktops })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIRI: &str = "[Desktop Entry]\nName=Niri\nName[vi]=Khác\nExec=niri-session\nType=Application\nDesktopNames=niri\n\n[Desktop Action x]\nName=Sai\nExec=sai\n";

    #[test]
    fn a_session_file_becomes_a_choice() {
        let niri = parse("niri", NIRI).unwrap();
        assert_eq!((niri.name.as_str(), niri.exec.as_str()), ("Niri", "niri-session"));
        for wanted in
            ["XDG_SESSION_TYPE=wayland", "XDG_CURRENT_DESKTOP=niri", "XDG_SESSION_DESKTOP=niri", "DESKTOP_SESSION=niri"]
        {
            assert!(niri.env().iter().any(|set| set == wanted), "{wanted}");
        }
        let two = parse("x", "[Desktop Entry]\nName=X\nExec=x --y\nDesktopNames=A;B;\n").unwrap();
        assert_eq!(parse("p", "[Desktop Entry]\nName=Plasma (Wayland)\nExec=p\n").unwrap().name, "Plasma");
        assert!(two.env().iter().any(|set| set == "XDG_CURRENT_DESKTOP=A:B"));
    }

    #[test]
    fn hidden_and_broken_sessions_are_left_out() {
        for extra in ["Hidden=true", "NoDisplay=true", "TryExec=/khong/co/that"] {
            assert!(parse("niri", &NIRI.replace("Type=Application", extra)).is_none(), "{extra}");
        }
        assert!(parse("x", "[Desktop Entry]\nName=X\n").is_none());
    }
}
