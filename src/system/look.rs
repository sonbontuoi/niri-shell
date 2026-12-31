use super::{Words, ask, gsettings, tell, words};
use crate::config::parse_picture;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const SCHEMA: &str = "org.gnome.desktop.interface";
const DARK: &str = "-dark";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Look {
    pub dark: bool,
    pub icons: String,
    pub cursor: String,
    pub cursor_size: u32,
    pub text: f64,
    pub animations: bool,
}

impl Default for Look {
    fn default() -> Self {
        let adwaita = || "Adwaita".to_owned();
        Self { dark: false, icons: adwaita(), cursor: adwaita(), cursor_size: 24, text: 1.0, animations: true }
    }
}

impl Look {
    pub fn wallpaper(&self) -> Option<PathBuf> {
        let key = if self.dark { "picture-uri-dark" } else { "picture-uri" };
        parse_picture(&gsettings("org.gnome.desktop.background", key))
    }

    pub fn read() -> Option<Self> {
        Some(Self::parse(&ask(&["gsettings", "list-recursively", SCHEMA])?))
    }

    fn parse(said: &str) -> Self {
        let usual = Self::default();
        let find = |key: &str| {
            let mut lines = said.lines().filter_map(|line| line.strip_prefix(SCHEMA)?.trim_start().split_once(' '));
            lines.find(|(name, _)| *name == key).map(|(_, value)| value.trim_matches('\'').to_owned())
        };
        Self {
            dark: find("color-scheme").is_some_and(|scheme| scheme == "prefer-dark"),
            icons: find("icon-theme").unwrap_or(usual.icons),
            cursor: find("cursor-theme").unwrap_or(usual.cursor),
            cursor_size: find("cursor-size").and_then(|size| size.parse().ok()).unwrap_or(usual.cursor_size),
            text: find("text-scaling-factor").and_then(|scale| scale.parse().ok()).unwrap_or(usual.text),
            animations: find("enable-animations").is_none_or(|on| on != "false"),
        }
    }

    pub fn taking(&self, before: &Self, now: &Self) -> Self {
        fn pick<T: Clone>(same: bool, mine: &T, now: &T) -> T {
            if same { mine } else { now }.clone()
        }
        Self {
            dark: pick(before.dark == now.dark, &self.dark, &now.dark),
            icons: pick(before.icons == now.icons, &self.icons, &now.icons),
            cursor: pick(before.cursor == now.cursor, &self.cursor, &now.cursor),
            cursor_size: pick(before.cursor_size == now.cursor_size, &self.cursor_size, &now.cursor_size),
            text: pick((before.text - now.text).abs() < 0.01, &self.text, &now.text),
            animations: pick(before.animations == now.animations, &self.animations, &now.animations),
        }
    }

    fn orders(&self, old: &Self) -> Vec<Words> {
        let changes = [
            (self.icons != old.icons, set("icon-theme", &self.icons)),
            (self.cursor != old.cursor, set("cursor-theme", &self.cursor)),
            (self.cursor_size != old.cursor_size, set("cursor-size", &self.cursor_size.to_string())),
            ((self.text - old.text).abs() > 0.001, set("text-scaling-factor", &format!("{:.2}", self.text))),
            (self.animations != old.animations, set("enable-animations", &self.animations.to_string())),
        ];
        changes.into_iter().filter(|(changed, _)| *changed).map(|(_, order)| order).collect()
    }

    pub fn apply(&self, old: &Self) -> Result<(), String> {
        if self.dark != old.dark {
            set_dark(self.dark)?;
        }
        self.orders(old).iter().try_for_each(|order| tell(order))
    }
}

fn set(key: &str, value: &str) -> Words {
    words(&["gsettings", "set", SCHEMA, key, value])
}

pub fn is_dark() -> bool {
    gsettings(SCHEMA, "color-scheme") == "prefer-dark"
}

pub fn set_dark(on: bool) -> Result<(), String> {
    scheme(on, &gsettings(SCHEMA, "gtk-theme"), has_theme).iter().try_for_each(|order| tell(order))
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn has_theme(name: &str) -> bool {
    let places = [home().join(".themes"), home().join(".local/share/themes"), "/usr/share/themes".into()];
    places.iter().any(|place| place.join(name).is_dir())
}

fn scheme(on: bool, theme: &str, exists: impl Fn(&str) -> bool) -> Vec<Words> {
    let other = match (on, theme.strip_suffix(DARK)) {
        (false, Some(light)) => Some(light.to_owned()),
        (true, None) => Some(format!("{theme}{DARK}")),
        _ => None,
    };
    let scheme = set("color-scheme", if on { "prefer-dark" } else { "default" });
    let theme = other.filter(|other| exists(other)).map(|other| set("gtk-theme", &other));
    [scheme].into_iter().chain(theme).collect()
}

pub fn icon_folders() -> [PathBuf; 3] {
    [home().join(".icons"), home().join(".local/share/icons"), "/usr/share/icons".into()]
}

fn themes(roots: &[PathBuf], fits: impl Fn(&Path) -> bool) -> Vec<String> {
    let places = roots.iter().filter_map(|root| std::fs::read_dir(root).ok()).flatten().flatten();
    let mut names: Vec<String> =
        places.filter(|place| fits(&place.path())).filter_map(|place| place.file_name().into_string().ok()).collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}

pub fn icon_themes(roots: &[PathBuf]) -> Vec<String> {
    themes(roots, |place| {
        let index = std::fs::read_to_string(place.join("index.theme")).unwrap_or_default();
        let has = |start: &str| index.lines().any(|line| line.starts_with(start));
        has("Directories=") && (place.ends_with("Adwaita") || !has("Hidden=true"))
    })
}

pub fn cursor_themes(roots: &[PathBuf]) -> Vec<String> {
    themes(roots, |place| place.join("cursors").is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAID: &str = "org.gnome.desktop.interface color-scheme 'prefer-dark'\norg.gnome.desktop.interface cursor-size 24\norg.gnome.desktop.interface cursor-theme 'Future-cyan-cursors'\norg.gnome.desktop.interface enable-animations true\norg.gnome.desktop.interface gtk-theme 'adw-gtk3-dark'\norg.gnome.desktop.interface icon-theme 'Papirus Dark'\norg.gnome.desktop.interface text-scaling-factor 1.25\n";

    fn said(orders: Vec<Words>) -> Vec<String> {
        orders.iter().map(|order| order[4..].join(" ")).collect()
    }

    #[test]
    fn old_apps_change_theme_together_with_the_new_ones() {
        assert_eq!(said(scheme(false, "adw-gtk3-dark", |_| true)), ["default", "adw-gtk3"]);
        assert_eq!(said(scheme(true, "adw-gtk3", |theme| theme == "adw-gtk3-dark")), ["prefer-dark", "adw-gtk3-dark"]);
        assert_eq!(said(scheme(true, "Adwaita", |_| false)), ["prefer-dark"]);
        assert_eq!(said(scheme(true, "adw-gtk3-dark", |_| true)), ["prefer-dark"]);
    }

    #[test]
    fn only_what_changed_is_ordered() {
        let old = Look::parse(SAID);
        assert_eq!((old.dark, old.icons.as_str(), old.cursor_size, old.text), (true, "Papirus Dark", 24, 1.25));
        assert_eq!(old.orders(&old), Vec::<Words>::new());
        let new = Look { icons: "Papirus".into(), cursor_size: 32, animations: false, ..old.clone() };
        assert_eq!(said(new.orders(&old)), ["Papirus", "32", "false"]);
        assert_eq!(Look::parse(""), Look::default());
    }

    #[test]
    fn themes_are_told_apart() {
        let root = std::env::temp_dir().join(format!("niri-shell-bo-icon-{}", std::process::id()));
        let theme = |name: &str, index: &str, cursors: bool| {
            let place = root.join(name);
            std::fs::create_dir_all(if cursors { place.join("cursors") } else { place.clone() }).unwrap();
            std::fs::write(place.join("index.theme"), index).unwrap();
        };
        theme("Papirus", "[Icon Theme]\nDirectories=a,b\n", false);
        theme("Sweet", "[Icon Theme]\nName=Sweet\n", true);
        theme("Adwaita", "[Icon Theme]\nDirectories=a\nHidden=true\n", true);
        theme("hicolor", "[Icon Theme]\nDirectories=a\nHidden=true\n", false);
        let roots = [root.clone(), root.join("khong-co")];
        let found = (icon_themes(&roots), cursor_themes(&roots));
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found, (vec!["Adwaita".into(), "Papirus".into()], vec!["Adwaita".into(), "Sweet".into()]));
    }
}
