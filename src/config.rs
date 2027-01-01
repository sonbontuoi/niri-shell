use crate::{
    input::Input,
    limits::{Account, Provider},
    night::Night,
    rest::Power,
    system::look::Look,
    world::World,
};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    io::ErrorKind,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use toml::{Table, Value};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Config {
    pub pinned: Vec<String>,
    pub wallpaper: Option<PathBuf>,
    pub mirror: Option<String>,
    pub language: Language,
    pub dock: DockStyle,
    pub bar: BarStyle,
    pub world: World,
    pub glass: Glass,
    pub windows: Windows,
    pub sound: Sound,
    pub notices: Notices,
    pub input: Input,
    pub power: Power,
    pub night: Night,
    pub login: Login,
    #[serde(skip)]
    pub look: Look,
    pub outputs: Vec<Output>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    System,
    English,
    Vietnamese,
}

impl Language {
    pub fn speak(self) {
        niri_shell_tongue::follow(match self {
            Self::System => "system",
            Self::English => "english",
            Self::Vietnamese => "vietnamese",
        });
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Notices {
    pub quiet: bool,
    pub muted: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Sound {
    pub on_change: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alert: Option<PathBuf>,
}

impl Default for Sound {
    fn default() -> Self {
        Self { on_change: true, alert: None }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Glass {
    pub mist: f32,
}

impl Default for Glass {
    fn default() -> Self {
        Self { mist: 0.4 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DockStyle {
    pub icon: f32,
    pub font: String,
    pub text: f32,
    pub radius: f32,
    pub solid: f32,
    pub blur: bool,
    pub auto_hide: bool,
    pub only_main: bool,
    pub names: bool,
    pub apps_button: bool,
}

impl Default for DockStyle {
    fn default() -> Self {
        Self {
            icon: 48.0,
            font: "sans-serif".into(),
            text: 13.0,
            radius: 20.0,
            solid: 0.72,
            blur: true,
            auto_hide: true,
            only_main: false,
            names: true,
            apps_button: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BarStyle {
    pub on: bool,
    pub only_main: bool,
    pub twelve: bool,
    pub typing: bool,
    pub tray: bool,
    pub islands: bool,
    pub height: f32,
    pub margin: f32,
    pub side: f32,
    pub radius: f32,
    pub solid: f32,
    pub blur: bool,
    pub text: f32,
    pub accounts: Vec<Account>,
}

impl Default for BarStyle {
    fn default() -> Self {
        Self {
            on: true,
            only_main: false,
            twelve: false,
            typing: true,
            tray: true,
            islands: true,
            height: 34.0,
            margin: 6.0,
            side: 8.0,
            radius: 17.0,
            solid: 0.72,
            blur: true,
            text: 13.0,
            accounts: vec![Account::named("claude", Provider::Claude), Account::named("codex", Provider::Codex)],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Windows {
    pub gap: f32,
    pub edge: f32,
    pub radius: f32,
    pub ring: bool,
    pub floating: bool,
    pub tilt: bool,
    pub corners: Vec<Corner>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub const ALL: [Self; 4] = [Self::TopLeft, Self::TopRight, Self::BottomLeft, Self::BottomRight];

    pub fn name(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
        }
    }
}

impl Windows {
    pub fn set_corner(&mut self, corner: Corner, on: bool) {
        self.corners.retain(|kept| *kept != corner);
        if on {
            self.corners.push(corner);
            self.corners.sort_unstable();
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Login {
    pub picture: Option<PathBuf>,
}

impl Default for Windows {
    fn default() -> Self {
        Self {
            gap: 16.0,
            edge: 8.0,
            radius: 12.0,
            ring: false,
            floating: true,
            tilt: true,
            corners: vec![Corner::TopLeft],
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Output {
    pub name: String,
    pub on: bool,
    pub mode: String,
    pub scale: f64,
    pub x: i32,
    pub y: i32,
    pub vrr: bool,
    pub main: bool,
}

pub fn dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_default()
}

pub fn path() -> PathBuf {
    dir().join("niri-shell/config.toml")
}

impl Config {
    pub fn read(path: &Path) -> Option<Self> {
        toml::from_str(&std::fs::read_to_string(path).ok()?).ok()
    }

    pub fn edit(path: &Path, change: impl FnOnce(&mut Self)) -> std::io::Result<Self> {
        let mut config = Self::on_disk(path)?;
        change(&mut config);
        config.save(path)?;
        Ok(config)
    }

    fn on_disk(path: &Path) -> std::io::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(std::io::Error::other),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    pub fn load(path: &Path, first_run: impl FnOnce() -> Self) -> Self {
        match std::fs::read_to_string(path).map(|text| toml::from_str(&text)) {
            Ok(Ok(config)) => config,
            Ok(Err(error)) => {
                eprintln!("{}: {error}", path.display());
                first_run()
            }
            Err(_) => first_run(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        write_whole(path, &text)
    }

    pub fn save_settings(&self, path: &Path, opened: &Self) -> std::io::Result<Self> {
        let table = |config: &Self| Table::try_from(config).map_err(std::io::Error::other);
        let mut file = table(&Self::on_disk(path)?)?;
        blend(&mut file, &table(opened)?, &table(self)?);
        let config = Self { look: self.look.clone(), ..file.try_into().map_err(std::io::Error::other)? };
        config.save(path)?;
        Ok(config)
    }

    pub fn taking(&self, before: &Self, now: &Self) -> Self {
        let table = |config: &Self| Table::try_from(config).ok();
        let blended = || {
            let mut mine = table(self)?;
            blend(&mut mine, &table(before)?, &table(now)?);
            mine.try_into().ok()
        };
        Self { look: self.look.taking(&before.look, &now.look), ..blended().unwrap_or_else(|| now.clone()) }
    }

    pub fn with_toggles_of(&self, other: &Self) -> Self {
        let mut toggled = Self { pinned: other.pinned.clone(), ..self.clone() };
        toggled.night.on = other.night.on;
        toggled.notices.quiet = other.notices.quiet;
        toggled.look.dark = other.look.dark;
        toggled.world.shown.clone_from(&other.world.shown);
        toggled
    }

    pub fn seen_with(&self, draft: &Self) -> Self {
        let mut seen = Self {
            wallpaper: draft.wallpaper.clone(),
            language: draft.language,
            dock: draft.dock.clone(),
            bar: draft.bar.clone(),
            world: draft.world.clone(),
            glass: draft.glass.clone(),
            windows: draft.windows.clone(),
            input: draft.input.clone(),
            night: draft.night.clone(),
            look: draft.look.clone(),
            ..self.clone()
        };
        seen.bar.accounts.clone_from(&self.bar.accounts);
        seen
    }

    pub fn main_among<'a>(&self, lit: &'a [String]) -> Option<&'a str> {
        let chosen = |name: &&String| self.outputs.iter().any(|output| output.main && output.name == **name);
        lit.iter().find(chosen).or(lit.first()).map(String::as_str)
    }

    pub fn mirrored(&self) -> Option<&str> {
        let source = self.mirror.as_deref()?;
        self.outputs.iter().any(|o| o.on && o.name == source).then_some(source)
    }

    pub fn toggle_pin(&mut self, id: &str) {
        match self.pinned.iter().position(|p| p == id) {
            Some(at) => drop(self.pinned.remove(at)),
            None => self.pinned.push(id.to_owned()),
        }
    }
}

fn blend(file: &mut Table, opened: &Table, now: &Table) {
    for key in opened.keys().chain(now.keys().filter(|key| !opened.contains_key(*key))) {
        match (opened.get(key), now.get(key)) {
            (old, new) if old == new => {}
            (Some(Value::Table(old)), Some(Value::Table(new))) => {
                if let Value::Table(part) = file.entry(key.clone()).or_insert_with(|| Table::new().into()) {
                    blend(part, old, new);
                }
            }
            (_, Some(new)) => drop(file.insert(key.clone(), new.clone())),
            (_, None) => drop(file.remove(key)),
        }
    }
}

pub fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let draft = path.with_extension("tmp");
    std::fs::write(&draft, text)?;
    std::fs::rename(draft, path)
}

pub fn parse_favorites(gsettings: &str) -> Vec<String> {
    let ids = gsettings.split('\'').skip(1).step_by(2);
    ids.map(|id| id.strip_suffix(".desktop").unwrap_or(id).to_owned()).collect()
}

pub fn parse_picture(gsettings: &str) -> Option<PathBuf> {
    let encoded = gsettings.trim().trim_matches('\'').strip_prefix("file://")?;
    let mut parts = encoded.split('%');
    let mut bytes = parts.next()?.as_bytes().to_vec();
    for part in parts {
        bytes.push(u8::from_str_radix(part.get(..2)?, 16).ok()?);
        bytes.extend_from_slice(&part.as_bytes()[2..]);
    }
    Some(OsString::from_vec(bytes).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_keys_make_a_sound_until_turned_off() {
        assert!(toml::from_str::<Config>("pinned = []").unwrap().sound.on_change);
        assert!(!toml::from_str::<Config>("[sound]\non_change = false").unwrap().sound.on_change);
    }

    #[test]
    fn corners_keep_one_order_however_they_are_ticked() {
        let mut windows = Windows::default();
        assert_eq!(windows.corners, [Corner::TopLeft]);
        windows.set_corner(Corner::BottomRight, true);
        windows.set_corner(Corner::TopRight, true);
        windows.set_corner(Corner::TopRight, true);
        assert_eq!(windows.corners, [Corner::TopLeft, Corner::TopRight, Corner::BottomRight]);
        windows.set_corner(Corner::TopLeft, false);
        assert_eq!(windows.corners, [Corner::TopRight, Corner::BottomRight]);
        assert!(toml::to_string(&windows).unwrap().contains("bottom-right"));
    }

    #[test]
    fn reads_gnome_favorites() {
        assert_eq!(
            parse_favorites("['Alacritty.desktop', 'org.telegram.desktop.desktop']\n"),
            ["Alacritty", "org.telegram.desktop"]
        );
        assert!(parse_favorites("@as []").is_empty());
    }

    #[test]
    fn the_language_is_written_where_every_app_looks_for_it() {
        let text = toml::to_string(&Config { language: Language::Vietnamese, ..Config::default() }).unwrap();
        assert_eq!(niri_shell_tongue::chosen(&text), "vietnamese");
        assert_eq!(toml::from_str::<Config>(&text).unwrap().language, Language::Vietnamese);
        assert_eq!(Config::default().language, Language::System);
    }

    #[test]
    fn first_run_imports_then_saved_pins_win() {
        let path = std::env::temp_dir().join(format!("niri-shell-cfg-{}/config.toml", std::process::id()));
        let mut c = Config::load(&path, || Config { pinned: vec!["a".into(), "b".into()], ..Config::default() });
        c.toggle_pin("a");
        c.toggle_pin("c");
        c.save(&path).unwrap();
        let again = Config::load(&path, || panic!("đã có tệp"));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        assert_eq!(again.pinned, ["b", "c"]);
    }

    #[test]
    fn broken_file_gives_defaults_without_overwriting() {
        let path = std::env::temp_dir().join(format!("niri-shell-hong-{}.toml", std::process::id()));
        std::fs::write(&path, "pinned = [").unwrap();
        let c = Config::load(&path, || Config { pinned: vec!["a".into()], ..Config::default() });
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(c.pinned, ["a"]);
        assert_eq!(text, "pinned = [");
    }

    #[test]
    fn missing_fields_take_defaults() {
        let path = std::env::temp_dir().join(format!("niri-shell-thieu-{}.toml", std::process::id()));
        std::fs::write(&path, "pinned = [\"a\"]\n[dock]\nicon = 60\n").unwrap();
        let c = Config::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((c.dock.icon, c.dock.auto_hide, c.windows.gap), (60.0, true, 16.0));
        assert_eq!(c.pinned, ["a"]);
    }

    #[test]
    fn edit_keeps_what_others_wrote() {
        let path = std::env::temp_dir().join(format!("niri-shell-sua-{}.toml", std::process::id()));
        Config::default().save(&path).unwrap();
        Config::edit(&path, |c| c.toggle_pin("a")).unwrap();
        let c = Config::edit(&path, |c| c.dock.icon = 64.0).unwrap();
        let saved = Config::read(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!((c.pinned.as_slice(), c.dock.icon), (["a".to_owned()].as_slice(), 64.0));
        assert_eq!(saved, Some(c));
    }

    #[test]
    fn edit_refuses_to_replace_a_broken_file() {
        let path = std::env::temp_dir().join(format!("niri-shell-sua-hong-{}.toml", std::process::id()));
        std::fs::write(&path, "pinned = [").unwrap();
        let edited = Config::edit(&path, |c| c.toggle_pin("a"));
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(edited.is_err());
        assert_eq!(text, "pinned = [");
    }

    #[test]
    fn reads_gnome_wallpaper() {
        assert_eq!(parse_picture("'file:///a/h%C3%ACnh%20n%E1%BB%81n.jpg'\n"), Some("/a/hình nền.jpg".into()));
        assert_eq!(parse_picture("''"), None);
    }

    #[test]
    fn settings_never_undo_pins_changed_meanwhile() {
        let path = std::env::temp_dir().join(format!("niri-shell-ghim-{}.toml", std::process::id()));
        Config { pinned: vec!["a".into()], ..Config::default() }.save(&path).unwrap();
        let opened = Config::read(&path).unwrap();
        Config::edit(&path, |c| c.toggle_pin("b")).unwrap();
        Config::edit(&path, |c| c.mirror = Some("DP-1".into())).unwrap();
        let mut draft = opened.clone();
        draft.dock.icon = 64.0;
        draft.save_settings(&path, &opened).unwrap();
        let after = Config::read(&path).unwrap();
        assert_eq!(after.mirror.as_deref(), Some("DP-1"));
        draft.mirror = Some("HDMI-A-1".into());
        assert_eq!(draft.save_settings(&path, &opened).unwrap().mirror, draft.mirror);
        std::fs::remove_file(&path).unwrap();
        assert_eq!((after.pinned, after.dock.icon), (vec!["a".to_owned(), "b".to_owned()], 64.0));
    }

    #[test]
    fn a_preview_shows_the_look_but_keeps_the_rest() {
        let saved = Config { pinned: vec!["a".into()], ..Config::default() };
        let mut draft = Config { pinned: Vec::new(), ..Config::default() };
        draft.bar.height = 44.0;
        draft.bar.accounts.clear();
        draft.dock.radius = 3.0;
        draft.glass.mist = 0.9;
        draft.power.screen_off = 9;
        draft.outputs.push(Output { name: "X".into(), on: false, ..Output::default() });
        let seen = saved.seen_with(&draft);
        assert_eq!((seen.bar.height, seen.dock.radius, seen.glass.mist), (44.0, 3.0, 0.9));
        assert_eq!((&seen.pinned, &seen.power, &seen.outputs), (&saved.pinned, &saved.power, &saved.outputs));
        assert_eq!(seen.bar.accounts, saved.bar.accounts);
    }

    #[test]
    fn places_abroad_are_kept_and_can_be_seen_before_they_are_applied() {
        assert!(Config::default().world.zones.is_empty());
        let mut draft = Config::default();
        draft.world.add("Asia/Tokyo");
        assert_eq!(Config::default().seen_with(&draft).world, draft.world);
        let text = toml::to_string(&draft).unwrap();
        assert_eq!(toml::from_str::<Config>(&text).unwrap().world, draft.world);
        let mut chosen = draft.clone();
        chosen.world.shown = "Asia/Tokyo".into();
        assert_eq!(draft.with_toggles_of(&chosen), chosen);
    }

    #[test]
    fn one_display_is_the_main_one_even_when_the_chosen_one_is_gone() {
        let output = |name: &str, main| Output { name: name.into(), main, on: true, ..Output::default() };
        let config = Config { outputs: vec![output("A", false), output("B", true)], ..Config::default() };
        let lit = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        assert_eq!(config.main_among(&lit(&["A", "B"])), Some("B"));
        assert_eq!(config.main_among(&lit(&["A"])), Some("A"));
        assert_eq!(config.main_among(&[]), None);
    }

    #[test]
    fn saving_writes_only_what_was_changed_in_this_window() {
        let dir = std::env::temp_dir().join(format!("niri-shell-tron-{}", std::process::id()));
        let path = dir.join("config.toml");
        let mut opened = Config { wallpaper: Some("/cũ.png".into()), ..Config::default() };
        opened.bar.on = false;
        let mut elsewhere = opened.clone();
        elsewhere.bar.on = true;
        elsewhere.night.on = true;
        elsewhere.bar.accounts.clear();
        elsewhere.save(&path).unwrap();

        let mut draft = opened.clone();
        draft.power.screen_off = 0;
        draft.bar.height = 44.0;
        draft.wallpaper = None;
        let written = draft.save_settings(&path, &opened).unwrap();
        assert_eq!(Config::read(&path), Some(Config { look: Look::default(), ..written.clone() }));
        assert_eq!((written.bar.on, written.night.on, written.bar.accounts.len()), (true, true, 0));
        assert_eq!((written.power.screen_off, written.bar.height, written.wallpaper), (0, 44.0, None));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
