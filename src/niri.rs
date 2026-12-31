use crate::displays::{self, Monitor};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::Duration,
};

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Window {
    pub id: u64,
    pub title: Option<String>,
    pub app_id: Option<String>,
    pub pid: Option<u32>,
    pub workspace_id: Option<u64>,
    pub is_focused: bool,
    #[serde(default)]
    pub is_floating: bool,
    #[serde(default)]
    pub layout: Layout,
    pub focus_timestamp: Option<Timestamp>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Layout {
    pub tile_pos_in_workspace_view: Option<(f64, f64)>,
    pub tile_size: (f64, f64),
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Timestamp {
    pub secs: u64,
    pub nanos: u32,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Workspace {
    pub id: u64,
    pub idx: u8,
    pub name: Option<String>,
    pub output: Option<String>,
    pub is_active: bool,
    pub is_focused: bool,
    pub active_window_id: Option<u64>,
}

#[derive(Deserialize)]
enum Event {
    WorkspacesChanged { workspaces: Vec<Workspace> },
    WorkspaceActivated { id: u64, focused: bool },
    WorkspaceActiveWindowChanged { workspace_id: u64, active_window_id: Option<u64> },
    WindowsChanged { windows: Vec<Window> },
    WindowOpenedOrChanged { window: Window },
    WindowClosed { id: u64 },
    WindowLayoutsChanged { changes: Vec<(u64, Layout)> },
    WindowFocusChanged { id: Option<u64> },
    WindowFocusTimestampChanged { id: u64, focus_timestamp: Option<Timestamp> },
    OverviewOpenedOrClosed { is_open: bool },
}

#[derive(Debug, Clone, Copy)]
pub struct Area {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Debug, Default)]
pub struct State {
    pub windows: Vec<Window>,
    pub workspaces: Vec<Workspace>,
    pub overview: bool,
}

impl State {
    pub fn apply(&mut self, line: &str) -> bool {
        let Ok(event) = serde_json::from_str(line) else { return false };
        match event {
            Event::WorkspacesChanged { workspaces } => self.workspaces = workspaces,
            Event::WorkspaceActivated { id, focused } => {
                let output = self.workspaces.iter().find(|w| w.id == id).and_then(|w| w.output.clone());
                for w in self.workspaces.iter_mut().filter(|w| w.output == output) {
                    w.is_active = w.id == id;
                }
                if focused {
                    self.workspaces.iter_mut().for_each(|w| w.is_focused = w.id == id);
                }
            }
            Event::WorkspaceActiveWindowChanged { workspace_id, active_window_id } => {
                if let Some(w) = self.workspaces.iter_mut().find(|w| w.id == workspace_id) {
                    w.active_window_id = active_window_id;
                }
            }
            Event::WindowsChanged { windows } => self.windows = windows,
            Event::WindowOpenedOrChanged { window } => {
                if let Some(old) = self.windows.iter_mut().find(|w| w.id == window.id) {
                    old.title.clone_from(&window.title);
                    if *old == window {
                        return false;
                    }
                }
                if window.is_focused {
                    self.focus(Some(window.id));
                }
                match self.windows.iter_mut().find(|w| w.id == window.id) {
                    Some(old) => *old = window,
                    None => self.windows.push(window),
                }
            }
            Event::OverviewOpenedOrClosed { is_open } => self.overview = is_open,
            Event::WindowClosed { id } => self.windows.retain(|w| w.id != id),
            Event::WindowFocusChanged { id } => self.focus(id),
            Event::WindowLayoutsChanged { changes } => {
                for (id, layout) in changes {
                    if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
                        w.layout = layout;
                    }
                }
                return false;
            }
            Event::WindowFocusTimestampChanged { id, focus_timestamp } => {
                if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
                    w.focus_timestamp = focus_timestamp;
                }
            }
        }
        true
    }

    fn focus(&mut self, id: Option<u64>) {
        for w in &mut self.windows {
            w.is_focused = Some(w.id) == id;
        }
    }

    pub fn workspace_of(&self, window: &Window) -> Option<&Workspace> {
        let id = window.workspace_id?;
        self.workspaces.iter().find(|w| w.id == id)
    }

    pub fn output_of(&self, window: &Window) -> Option<&str> {
        self.workspace_of(window)?.output.as_deref()
    }

    pub fn is_clear(&self, output: &str, area: Area) -> bool {
        let active = self.workspaces.iter().find(|w| w.is_active && w.output.as_deref() == Some(output));
        active.is_some_and(|active| {
            self.windows.iter().filter(|w| w.workspace_id == Some(active.id)).all(|w| w.layout.is_off(area))
        })
    }
}

impl Layout {
    fn is_off(&self, area: Area) -> bool {
        let (w, h) = self.tile_size;
        self.tile_pos_in_workspace_view
            .is_some_and(|(x, y)| x >= area.right || x + w <= area.left || y >= area.bottom || y + h <= area.top)
    }
}

pub fn action(name: &str, args: Value) -> String {
    json!({ "Action": { name: args } }).to_string()
}

pub fn wants_away(line: &str) -> Option<u64> {
    let event: Value = serde_json::from_str(line).ok()?;
    event.get("WindowMinimizeRequested")?.get("id")?.as_u64()
}

pub fn knows_release(reply: &str) -> bool {
    let reply: Value = serde_json::from_str(reply).unwrap_or_default();
    let version = reply["Ok"]["Version"].as_str().and_then(|text| text.split_whitespace().next());
    let numbers = version.and_then(|version| version.split_once('.'));
    numbers.and_then(|(year, month)| Some((year.parse::<u32>().ok()?, month.parse::<u32>().ok()?))) >= Some((26, 12))
}

fn complaint(name: &str, answer: &io::Result<String>) -> Option<String> {
    match answer {
        Ok(reply) if reply.contains("\"Err\"") => Some(format!("niri refused {name}: {}", reply.trim())),
        Err(error) if error.kind() != io::ErrorKind::WouldBlock => Some(format!("could not send {name}: {error}")),
        _ => None,
    }
}

pub struct Socket(PathBuf);

impl Socket {
    pub fn from_env() -> io::Result<Self> {
        let path = std::env::var_os("NIRI_SOCKET").ok_or_else(|| io::Error::other("niri is not running"))?;
        Ok(Self(path.into()))
    }

    pub fn events(&self) -> io::Result<UnixStream> {
        let mut stream = UnixStream::connect(&self.0)?;
        stream.write_all(b"\"EventStream\"\n")?;
        Ok(stream)
    }

    pub fn act(&self, name: &str, args: Value) {
        if let Some(complaint) = complaint(name, &self.ask(&action(name, args))) {
            eprintln!("{complaint}");
        }
    }

    pub fn outputs(&self) -> Vec<Monitor> {
        let reply = self.ask("\"Outputs\"").unwrap_or_default();
        let reply: Value = serde_json::from_str(&reply).unwrap_or_default();
        displays::parse(&reply["Ok"]["Outputs"].to_string())
    }

    pub fn light(&self, output: &str, on: bool) {
        let action = if on { "On" } else { "Off" };
        if let Err(error) = self.ask(&json!({ "Output": { "output": output, "action": action } }).to_string()) {
            eprintln!("could not switch {output}: {error}");
        }
    }

    pub fn knows_release(&self) -> bool {
        self.ask("\"Version\"").is_ok_and(|reply| knows_release(&reply))
    }

    fn ask(&self, request: &str) -> io::Result<String> {
        let mut stream = UnixStream::connect(&self.0)?;
        stream.set_read_timeout(Some(Duration::from_millis(200)))?;
        stream.write_all(format!("{request}\n").as_bytes())?;
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply)?;
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        let mut s = State::default();
        assert!(s.apply(r#"{"WorkspacesChanged":{"workspaces":[{"id":1,"idx":1,"name":null,"output":"DP-1","is_urgent":false,"is_active":true,"is_focused":true,"active_window_id":7},{"id":2,"idx":2,"output":"DP-1","is_active":false}]}}"#));
        assert!(s.apply(r#"{"WindowsChanged":{"windows":[{"id":7,"title":"a","app_id":"firefox","pid":1,"workspace_id":1,"is_focused":true,"focus_timestamp":{"secs":1,"nanos":2}}]}}"#));
        s
    }

    #[test]
    fn a_busy_niri_is_not_a_failure() {
        let failed = |kind| Err(io::Error::from(kind));
        assert_eq!(complaint("X", &failed(io::ErrorKind::WouldBlock)), None);
        assert!(complaint("X", &failed(io::ErrorKind::ConnectionRefused)).is_some());
        assert!(complaint("X", &Ok("{\"Err\":\"no\"}".into())).is_some());
        assert_eq!(complaint("X", &Ok("{\"Ok\":\"Handled\"}".into())), None);
    }

    #[test]
    fn finds_output_of_window() {
        let s = state();
        assert_eq!(s.output_of(&s.windows[0]), Some("DP-1"));
    }

    #[test]
    fn opened_window_takes_focus_from_others() {
        let mut s = state();
        assert!(s.apply(r#"{"WindowOpenedOrChanged":{"window":{"id":8,"app_id":null,"workspace_id":1,"is_focused":true,"focus_timestamp":null}}}"#));
        assert_eq!(s.windows.iter().filter(|w| w.is_focused).map(|w| w.id).collect::<Vec<_>>(), [8]);
    }

    #[test]
    fn focus_and_close_events_update_windows() {
        let mut s = state();
        assert!(s.apply(r#"{"WindowFocusChanged":{"id":null}}"#));
        assert!(!s.windows[0].is_focused);
        assert!(s.apply(r#"{"WindowFocusTimestampChanged":{"id":7,"focus_timestamp":{"secs":9,"nanos":0}}}"#));
        assert_eq!(s.windows[0].focus_timestamp.unwrap().secs, 9);
        assert!(s.apply(r#"{"WindowClosed":{"id":7}}"#));
        assert!(s.windows.is_empty());
    }

    #[test]
    fn area_is_clear_until_a_window_lies_on_it() {
        let dock = Area { left: 800.0, top: 1000.0, right: 1120.0, bottom: 1080.0 };
        let clear = |floating: bool, at: Option<(f64, f64)>| {
            let mut s = state();
            s.windows[0].is_floating = floating;
            s.windows[0].layout = Layout { tile_pos_in_workspace_view: at, tile_size: (600.0, 400.0) };
            s.is_clear("DP-1", dock)
        };
        assert!(clear(true, Some((700.0, 500.0))));
        assert!(clear(true, Some((700.0, 600.0))));
        assert!(!clear(true, Some((700.0, 601.0))));
        assert!(clear(true, Some((100.0, 650.0))));
        assert!(!clear(false, None));
        assert!(!clear(false, Some((700.0, 650.0))));
    }

    #[test]
    fn area_is_clear_of_windows_elsewhere() {
        let everywhere = Area { left: 0.0, top: 0.0, right: 1920.0, bottom: 1080.0 };
        let mut s = state();
        assert!(!s.is_clear("DP-1", everywhere));
        assert!(!s.is_clear("HDMI-A-1", everywhere));
        assert!(s.apply(r#"{"WorkspaceActivated":{"id":2,"focused":true}}"#));
        assert!(s.is_clear("DP-1", everywhere));
        s.windows[0].workspace_id = None;
        assert!(s.apply(r#"{"WorkspaceActivated":{"id":1,"focused":true}}"#));
        assert!(s.is_clear("DP-1", everywhere));
    }

    #[test]
    fn knows_the_workspace_in_use_and_its_window() {
        let mut s = state();
        let now = |s: &State| s.workspaces.iter().find(|w| w.is_focused).map(|w| (w.id, w.active_window_id));
        assert_eq!(now(&s), Some((1, Some(7))));
        assert!(s.apply(r#"{"WorkspaceActivated":{"id":2,"focused":true}}"#));
        assert_eq!(now(&s), Some((2, None)));
        assert!(s.apply(r#"{"WorkspaceActiveWindowChanged":{"workspace_id":2,"active_window_id":9}}"#));
        assert_eq!(now(&s), Some((2, Some(9))));
        assert!(s.apply(r#"{"WorkspaceActivated":{"id":1,"focused":false}}"#));
        assert_eq!(now(&s), Some((2, Some(9))));
    }

    #[test]
    fn release_binds_came_with_26_12() {
        let known = |version: &str| knows_release(&format!(r#"{{"Ok":{{"Version":"{version}"}}}}"#));
        assert!(!known("26.04 (v26.04-modified)"));
        assert!(known("26.12 (v26.12+nut-thu-nho)"));
        assert!(known("27.04"));
        assert!(!known("lạ") && !knows_release(""));
    }

    #[test]
    fn title_change_alone_is_not_a_change() {
        let mut s = state();
        assert!(!s.apply(r#"{"WindowOpenedOrChanged":{"window":{"id":7,"title":"khác","app_id":"firefox","pid":1,"workspace_id":1,"is_focused":true,"focus_timestamp":{"secs":1,"nanos":2}}}}"#));
        assert_eq!(s.windows.iter().find(|w| w.id == 7).and_then(|w| w.title.as_deref()), Some("khác"));
    }

    #[test]
    fn remembers_whether_overview_is_open() {
        let mut s = state();
        assert!(s.apply(r#"{"OverviewOpenedOrClosed":{"is_open":true}}"#));
        assert!(s.overview);
        assert!(s.apply(r#"{"OverviewOpenedOrClosed":{"is_open":false}}"#));
        assert!(!s.overview);
    }

    #[test]
    fn unrelated_or_broken_lines_change_nothing() {
        let mut s = state();
        assert!(!s.apply(r#"{"Ok":"Handled"}"#));
        assert!(!s.apply(r#"{"ConfigLoaded":{"failed":false}}"#));
        assert!(!s.apply("rác"));
        assert_eq!(s.windows.len(), 1);
    }

    #[test]
    fn follows_windows_as_they_are_moved() {
        let mut s = state();
        let moved = r#"{"WindowLayoutsChanged":{"changes":[[7,{"tile_pos_in_workspace_view":[20.0,30.5],"tile_size":[944.0,1064.0],"window_size":[944,1064]}]]}}"#;
        assert!(!s.apply(moved));
        assert_eq!(s.windows[0].layout.tile_pos_in_workspace_view, Some((20.0, 30.5)));
        assert_eq!(s.windows[0].layout.tile_size, (944.0, 1064.0));
    }

    #[test]
    fn hears_the_minimize_button() {
        assert_eq!(wants_away(r#"{"WindowMinimizeRequested":{"id":7}}"#), Some(7));
        assert_eq!(wants_away(r#"{"WindowClosed":{"id":7}}"#), None);
    }
}
