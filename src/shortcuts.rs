use crate::{command, config};
use niri_shell_tongue::{say, word};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Apps,
    Windows,
    Workspaces,
    Displays,
    Sound,
    System,
}

impl Group {
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::Apps, word!("Apps")),
        (Self::Windows, word!("Windows")),
        (Self::Workspaces, word!("Workspaces")),
        (Self::Displays, word!("Displays")),
        (Self::Sound, word!("Sound and Media")),
        (Self::System, word!("System")),
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub keys: String,
    pub title: String,
    pub group: Group,
}

const OURS: [(&str, &str, Group); 15] = [
    ("minimize", word!("Minimize the window"), Group::Windows),
    ("restore", word!("Bring back the minimized window"), Group::Windows),
    ("toggle-layout", word!("Tile the windows or set them free"), Group::Windows),
    ("capture", word!("Take a screenshot"), Group::System),
    ("record", word!("Record the screen"), Group::System),
    ("lock", word!("Lock the screen"), Group::System),
    ("apps", word!("Show all apps"), Group::System),
    ("project", word!("Choose how to use the displays"), Group::Displays),
    ("power", word!("Show the power menu"), Group::System),
    ("niri-shell-settings", word!("Open Settings"), Group::System),
    ("clipboard", word!("Clipboard history"), Group::System),
    ("playerctl play-pause", word!("Play or pause"), Group::Sound),
    ("playerctl next", word!("Next track"), Group::Sound),
    ("playerctl previous", word!("Previous track"), Group::Sound),
    ("playerctl stop", word!("Stop playing"), Group::Sound),
];
const VOLUME: [(&str, &str); 4] = [
    ("up", word!("Louder")),
    ("down", word!("Quieter")),
    ("mute", word!("Mute the speakers")),
    ("mic", word!("Mute the microphone")),
];
const SHINE: [(&str, &str); 2] = [("up", word!("Brighter")), ("down", word!("Dimmer"))];
const HELD: [(&str, &str); 6] =
    [("mod", "Mod"), ("super", "Mod"), ("ctrl", "Ctrl"), ("control", "Ctrl"), ("alt", "Alt"), ("shift", "Shift")];

fn words(action: &str) -> Vec<&str> {
    let mut quoted = false;
    let parts = action.split(|letter: char| {
        quoted ^= letter == '"';
        letter == '"' || (!quoted && letter == ' ')
    });
    parts.filter(|word| !word.is_empty()).collect()
}

fn name(action: &str, title: Option<&str>) -> (String, Group) {
    let parts = words(action);
    let (first, rest) = (parts.first().copied().unwrap_or_default(), parts.get(1..).unwrap_or_default());
    let last = |word: &&str| word.rsplit('/').next().unwrap_or_default().to_owned();
    if first.starts_with("spawn") {
        let program = rest.first().map(last).unwrap_or_default();
        let ours = program == "niri-shell";
        let order = if ours { command::current(&rest[1..]) } else { Vec::new() };
        match order[..] {
            ["open", place] => return (say!("Open pinned app {}", place), Group::Apps),
            ["volume", how] => {
                let told = VOLUME.iter().find(|(key, _)| *key == how).map_or(say!("Volume"), |(_, told)| say(told));
                return (told.to_owned(), Group::Sound);
            }
            ["brightness", how] => {
                let told = SHINE.iter().find(|(key, _)| *key == how).map_or(say!("Brightness"), |(_, told)| say(told));
                return (told.to_owned(), Group::Displays);
            }
            _ => {
                let known = |key: &str| if ours { order.first() == Some(&key) } else { program == key };
                if let Some((_, told, group)) = OURS.iter().find(|(key, ..)| known(key)) {
                    return (say(told).to_owned(), *group);
                }
            }
        }
        let group = if program.contains("bright") { Group::Displays } else { Group::Apps };
        return (
            title.map_or_else(|| say!("Run {}", program), |title| niri_shell_tongue::action(title.to_owned(), None)),
            group,
        );
    }
    let group = match first {
        action if action.contains("workspace") || action.contains("overview") => Group::Workspaces,
        action if action.contains("monitor") => Group::Displays,
        action if action.contains("column") || action.contains("window") || action.contains("tiling") => Group::Windows,
        _ => Group::System,
    };
    let mut told = parts.join(" ").replace('-', " ").replace("  ", " -");
    if let Some(value) = rest.first() {
        told = format!("{} {value}", first.replace('-', " "));
    }
    let told = told[..1].to_uppercase() + &told[1..];
    let told = title.map_or_else(
        || niri_shell_tongue::action(told, rest.first().copied()),
        |title| niri_shell_tongue::action(title.to_owned(), None),
    );
    (told, group)
}

fn lines(main: &str) -> impl Iterator<Item = (usize, &str, &str, &str)> {
    let start = main.lines().position(|line| line.trim_end() == "binds {").map_or(usize::MAX, |at| at + 1);
    let mut at = 0;
    let placed = main.split_inclusive('\n').map(move |line| {
        let here = at;
        at += line.len();
        (here, line)
    });
    let inside = placed.skip(start).take_while(|(_, line)| line.trim_end() != "}");
    inside.filter_map(|(at, line)| {
        let text = line.trim_start();
        let keys = text.split_whitespace().next()?;
        let (props, action) = text[keys.len()..].split_once('{')?;
        let action = action.trim().strip_suffix('}')?.trim().trim_end_matches(';');
        (!keys.starts_with("//") && !action.is_empty()).then_some((at + line.len() - text.len(), keys, props, action))
    })
}

pub fn parse(main: &str) -> Vec<Shortcut> {
    let read = |(_, keys, props, action): (usize, &str, &str, &str)| {
        let title = props.split_once("hotkey-overlay-title=\"").and_then(|(_, rest)| rest.split('"').next());
        let (title, group) = name(action, title);
        Shortcut { keys: keys.to_owned(), title, group }
    };
    lines(main).map(read).collect()
}

type Place = (Vec<&'static str>, String);

fn plain(keys: &str) -> Place {
    let mut parts: Vec<&str> = keys.split('+').collect();
    let key = parts.pop().unwrap_or_default().to_lowercase();
    let find = |part: &str| HELD.iter().find(|(name, _)| *name == part.to_lowercase()).map(|(_, held)| *held);
    let mut held: Vec<&str> = parts.into_iter().filter_map(find).collect();
    held.sort_unstable();
    (held, key)
}

pub fn rebind(main: &str, old: &str, new: &str) -> Result<String, String> {
    if plain(old) == plain(new) {
        return Ok(main.to_owned());
    }
    if let Some(taken) = parse(main).into_iter().find(|shortcut| plain(&shortcut.keys) == plain(new)) {
        return Err(taken.title);
    }
    let (at, keys, ..) =
        lines(main).find(|(_, keys, ..)| *keys == old).ok_or(say!("The shortcut is gone from config.kdl"))?;
    Ok(format!("{}{new}{}", &main[..at], &main[at + keys.len()..]))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Moved(BTreeMap<String, String>);

impl Moved {
    pub fn file() -> PathBuf {
        config::dir().join("niri-shell/shortcuts.toml")
    }

    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).ok().and_then(|text| toml::from_str(&text).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|error| error.to_string())?;
        config::write_whole(path, &text).map_err(|error| error.to_string())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn first(&self, keys: &str) -> Option<&str> {
        self.0.get(keys).map(String::as_str)
    }

    pub fn note(&mut self, old: &str, new: &str) {
        let first = self.0.remove(old).unwrap_or_else(|| old.to_owned());
        if plain(&first) != plain(new) {
            self.0.insert(new.to_owned(), first);
        }
    }

    pub fn forget(&mut self, keys: Option<&str>) {
        match keys {
            Some(keys) => drop(self.0.remove(keys)),
            None => self.0.clear(),
        }
    }

    pub fn undo(&self, main: &str, only: Option<&str>) -> Result<String, String> {
        let wanted = |keys: &str| only.is_none_or(|only| only == keys);
        let back = |keys: &str| self.first(keys).filter(|_| wanted(keys)).unwrap_or(keys).to_owned();
        let (mut text, mut from) = (String::with_capacity(main.len()), 0);
        let mut taken: Vec<(Place, String, bool)> = Vec::new();
        for ((at, keys, ..), shortcut) in lines(main).zip(parse(main)) {
            let first = back(keys);
            let (place, moves) = (plain(&first), first != keys);
            if let Some((_, title, other)) = taken.iter().find(|(known, ..)| *known == place)
                && (moves || *other)
            {
                return Err(if *other { shortcut.title } else { title.clone() });
            }
            taken.push((place, shortcut.title, moves));
            text.push_str(&main[from..at]);
            text.push_str(&first);
            from = at + keys.len();
        }
        text.push_str(&main[from..]);
        Ok(text)
    }
}

pub fn combine(held: &[&'static str], key: &str) -> Option<String> {
    let modifiers = ["Super", "Control", "Alt", "Shift", "Meta", "Hyper", "ISO_", "Caps_", "Num_"];
    if key.is_empty() || modifiers.iter().any(|name| key.starts_with(name)) {
        return None;
    }
    let alone = key.starts_with("XF86") || key == "Print" || (key.starts_with('F') && key.len() > 1);
    if !alone && !held.iter().any(|held| *held != "Shift") {
        return None;
    }
    let key = if key.len() == 1 { key.to_uppercase() } else { key.to_owned() };
    Some(held.iter().copied().chain([key.as_str()]).collect::<Vec<_>>().join("+"))
}

pub fn caps(keys: &str) -> Vec<String> {
    let told = |part: &str| match part {
        "Mod" => "Super".to_owned(),
        part => part.trim_start_matches("XF86").replace('_', " "),
    };
    keys.split('+').map(told).collect()
}

pub fn save(main: &Path, text: &str, validate: impl Fn(&Path) -> bool) -> Result<(), String> {
    let told = |error: std::io::Error| error.to_string();
    let main = main.canonicalize().map_err(told)?;
    let draft = main.with_file_name("niri-shell-nhap.kdl");
    std::fs::write(&draft, text).map_err(told)?;
    let good = validate(&draft);
    std::fs::remove_file(&draft).map_err(told)?;
    if !good {
        return Err(say!("niri does not accept this shortcut").into());
    }
    let kept = main.with_file_name("config.kdl.truoc-phim");
    if !kept.exists() {
        std::fs::copy(&main, &kept).map_err(told)?;
    }
    config::write_whole(&main, text).map_err(told)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: &str = r#"input { }

binds {
    // Mod+Z { quit; }
    Mod+T hotkey-overlay-title="Open a Terminal: alacritty" { spawn "alacritty"; }
    XF86AudioPlay        allow-when-locked=true { spawn-sh "playerctl play-pause"; }
    Mod+Q repeat=false hotkey-overlay-title="Thu nhỏ" { spawn "/home/a/.local/bin/niri-shell" "thu-nho"; }
    Mod+Shift+Q { spawn "niri-shell" "restore"; }
    Mod+3 repeat=false { spawn "/home/a/.local/bin/niri-shell" "mo" "3"; }
    XF86AudioMute { spawn "niri-shell" "volume" "mute"; }
    Mod+O { spawn "handlr" "open" "3"; }
    XF86MonBrightnessUp { spawn "/home/a/.local/bin/niri-shell" "sang" "to"; }
    Mod+Shift+Left  { focus-monitor-left; }
    Mod+Page_Down      { focus-workspace-down; }
    Mod+Minus { set-column-width "-10%"; }
    Mod+WheelScrollDown      cooldown-ms=150 { focus-workspace-down; }
}

layout { }
"#;

    #[test]
    fn every_binding_gets_a_name_and_a_group() {
        let list = parse(MAIN);
        let told: Vec<_> = list.iter().map(|s| (s.keys.as_str(), s.title.as_str(), s.group)).collect();
        assert_eq!(
            told,
            [
                ("Mod+T", "Open a Terminal: alacritty", Group::Apps),
                ("XF86AudioPlay", "Play or pause", Group::Sound),
                ("Mod+Q", "Minimize the window", Group::Windows),
                ("Mod+Shift+Q", "Bring back the minimized window", Group::Windows),
                ("Mod+3", "Open pinned app 3", Group::Apps),
                ("XF86AudioMute", "Mute the speakers", Group::Sound),
                ("Mod+O", "Run handlr", Group::Apps),
                ("XF86MonBrightnessUp", "Brighter", Group::Displays),
                ("Mod+Shift+Left", "Focus monitor left", Group::Displays),
                ("Mod+Page_Down", "Focus workspace down", Group::Workspaces),
                ("Mod+Minus", "Set column width -10%", Group::Windows),
                ("Mod+WheelScrollDown", "Focus workspace down", Group::Workspaces),
            ]
        );
    }

    #[test]
    fn only_the_keys_of_one_line_change() {
        let changed = rebind(MAIN, "Mod+Q", "Mod+Shift+M").unwrap();
        assert_eq!(changed.len(), MAIN.len() + "Mod+Shift+M".len() - "Mod+Q".len());
        assert!(changed.contains("    Mod+Shift+M repeat=false hotkey-overlay-title=\"Thu nhỏ\" { spawn"));
        assert_eq!(rebind(MAIN, "Mod+Q", "Mod+Q").unwrap(), MAIN);
        assert_eq!(rebind(MAIN, "Mod+Q", "Super+t"), Err("Open a Terminal: alacritty".into()));
        assert_eq!(rebind(MAIN, "Mod+Q", "Shift+Mod+left"), Err("Focus monitor left".into()));
        assert!(rebind(MAIN, "Mod+Nope", "Mod+B").is_err());
    }

    #[test]
    fn the_first_keys_are_remembered_through_many_changes() {
        let mut moved = Moved::default();
        moved.note("Mod+Q", "Mod+M");
        moved.note("Mod+M", "Mod+Shift+M");
        assert_eq!((moved.first("Mod+Shift+M"), moved.first("Mod+M")), (Some("Mod+Q"), None));
        moved.note("Mod+Shift+M", "Super+q");
        assert!(moved.is_empty());
    }

    #[test]
    fn one_or_all_go_back_even_when_two_had_swapped() {
        let mut moved = Moved::default();
        let mut text = MAIN.to_owned();
        for (old, new) in [("Mod+Q", "Mod+B"), ("Mod+T", "Mod+Q"), ("Mod+B", "Mod+T")] {
            text = rebind(&text, old, new).unwrap();
            moved.note(old, new);
        }
        assert_eq!(moved.undo(&text, Some("Mod+T")), Err("Open a Terminal: alacritty".into()));
        assert_eq!(moved.undo(&text, None).unwrap(), MAIN);
        moved.note("Mod+Minus", "Mod+B");
        let text = rebind(&text, "Mod+Minus", "Mod+B").unwrap();
        let back = moved.undo(&text, Some("Mod+B")).unwrap();
        assert!(back.contains("Mod+Minus {") && back.contains("Mod+T repeat=false"));
        moved.forget(Some("Mod+B"));
        assert!(moved.first("Mod+B").is_none() && !moved.is_empty());
    }

    #[test]
    fn a_file_that_was_already_odd_is_not_blamed() {
        let twice = MAIN.replace("Mod+Minus", "Mod+T");
        let mut moved = Moved::default();
        moved.note("Mod+3", "Mod+9");
        assert!(moved.undo(&rebind(&twice, "Mod+3", "Mod+9").unwrap(), None).is_ok());
        assert_eq!(moved.undo("binds {\n}\n", None).unwrap(), "binds {\n}\n");
    }

    #[test]
    fn pressed_keys_become_a_combination() {
        let held = |mods: &[&'static str], key| combine(mods, key);
        assert_eq!(held(&["Mod", "Shift"], "t"), Some("Mod+Shift+T".into()));
        assert_eq!(held(&["Ctrl", "Alt"], "Page_Down"), Some("Ctrl+Alt+Page_Down".into()));
        assert_eq!(held(&[], "F5"), Some("F5".into()));
        assert_eq!(held(&[], "XF86Launch1"), Some("XF86Launch1".into()));
        assert_eq!(held(&["Shift"], "a"), None);
        assert_eq!(held(&["Mod"], "Super_L"), None);
        assert_eq!(caps("Mod+Shift+Page_Down"), ["Super", "Shift", "Page Down"]);
    }
}
