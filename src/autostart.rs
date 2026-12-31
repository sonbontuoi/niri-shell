use crate::config::write_whole;
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

const DESKTOP: &str = "niri";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub icon: String,
    pub on: bool,
    pub own: bool,
}

pub fn folders() -> (PathBuf, PathBuf) {
    (crate::config::dir().join("autostart"), "/etc/xdg/autostart".into())
}

fn main_part(text: &str) -> &str {
    let from = text.find("[Desktop Entry]").map_or(text.len(), |at| at + "[Desktop Entry]".len());
    text[from..].split("\n[").next().unwrap_or_default()
}

fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut pairs = main_part(text).lines().filter_map(|line| line.split_once('='));
    pairs.find(|(name, _)| name.trim() == key).map(|(_, value)| value.trim())
}

fn is_ours(text: &str) -> bool {
    let names = |key: &str| value(text, key).map(|list| list.split(';').any(|name| name == DESKTOP));
    names("OnlyShowIn").unwrap_or(true) && !names("NotShowIn").unwrap_or(false)
}

fn is_on(text: &str) -> bool {
    value(text, "Hidden") != Some("true") && value(text, "X-GNOME-Autostart-enabled") != Some("false")
}

fn texts(folder: &Path) -> BTreeMap<String, String> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|file| file.path());
    let desktop = files.filter(|path| path.extension().is_some_and(|end| end == "desktop"));
    let read = |path: PathBuf| Some((path.file_stem()?.to_str()?.to_owned(), std::fs::read_to_string(&path).ok()?));
    desktop.filter_map(read).collect()
}

pub fn read(own: &Path, shared: &Path) -> Vec<Entry> {
    let (own, shared) = (texts(own), texts(shared));
    let mut all = shared.clone();
    all.extend(own);
    let entries = all.into_iter().filter(|(id, text)| is_ours(shared.get(id).unwrap_or(text)));
    let entry = |(id, text): (String, String)| {
        let full = shared.get(&id).unwrap_or(&text);
        let told = |key: &str| value(&text, key).or_else(|| value(full, key)).unwrap_or_default().to_owned();
        Entry {
            name: Some(told("Name")).filter(|name| !name.is_empty()).unwrap_or_else(|| id.clone()),
            detail: told("Comment"),
            icon: told("Icon"),
            on: is_on(&text),
            own: !shared.contains_key(&id),
            id,
        }
    };
    let mut list: Vec<Entry> = entries.map(entry).collect();
    list.sort_by_key(|entry| entry.name.to_lowercase());
    list
}

fn place(own: &Path, id: &str) -> io::Result<PathBuf> {
    if id.is_empty() || id.contains('/') {
        return Err(io::Error::other("not an autostart entry"));
    }
    Ok(own.join(format!("{id}.desktop")))
}

fn switched(text: &str, on: bool) -> String {
    let old = |line: &&str| !line.starts_with("Hidden=") && !line.starts_with("X-GNOME-Autostart-enabled=");
    let mut lines: Vec<&str> = text.lines().filter(old).collect();
    if !on && let Some(head) = lines.iter().position(|line| line.trim() == "[Desktop Entry]") {
        lines.insert(head + 1, "Hidden=true");
    }
    lines.join("\n") + "\n"
}

pub fn set(own: &Path, shared: &Path, id: &str, on: bool) -> io::Result<()> {
    let (mine, theirs) = (place(own, id)?, place(shared, id)?);
    let original = std::fs::read_to_string(&theirs).ok();
    let text = switched(&std::fs::read_to_string(&mine).or_else(|_| std::fs::read_to_string(&theirs))?, on);
    if on && original.as_deref().map(|text| switched(text, true)).as_ref() == Some(&text) && mine.exists() {
        return std::fs::remove_file(mine);
    }
    write_whole(&mine, &text)
}

pub fn add(own: &Path, app: &Path) -> io::Result<()> {
    let id = app.file_stem().and_then(|name| name.to_str()).unwrap_or_default();
    write_whole(&place(own, id)?, &switched(&std::fs::read_to_string(app)?, true))
}

pub fn remove(own: &Path, id: &str) -> io::Result<()> {
    std::fs::remove_file(place(own, id)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, more: &str) -> String {
        format!("[Desktop Entry]\nType=Application\nName={name}\nIcon=x\nExec=/bin/true\n{more}")
    }

    #[test]
    fn own_entries_cover_the_ones_of_the_system() {
        let root = std::env::temp_dir().join(format!("niri-shell-tu-chay-{}", std::process::id()));
        let (own, shared) = (root.join("own"), root.join("shared"));
        std::fs::create_dir_all(&own).unwrap();
        std::fs::create_dir_all(&shared).unwrap();
        let put = |dir: &Path, id: &str, text: String| std::fs::write(dir.join(format!("{id}.desktop")), text).unwrap();
        put(&shared, "bogo", entry("Bộ gõ", ""));
        put(&shared, "plasma", entry("Plasma", "OnlyShowIn=KDE;\n"));
        put(&shared, "gnome", entry("Keys", "NotShowIn=niri;\n"));
        put(&own, "remmina", entry("Remmina", "Hidden=true\n"));
        let list = |own: &Path| read(own, &shared).into_iter().map(|e| (e.id, e.on, e.own)).collect::<Vec<_>>();
        assert_eq!(list(&own), [("bogo".into(), true, false), ("remmina".into(), false, true)]);

        set(&own, &shared, "bogo", false).unwrap();
        set(&own, &shared, "remmina", true).unwrap();
        assert_eq!(list(&own), [("bogo".into(), false, false), ("remmina".into(), true, true)]);
        assert!(!std::fs::read_to_string(own.join("remmina.desktop")).unwrap().contains("Hidden"));
        set(&own, &shared, "bogo", true).unwrap();
        assert!(!own.join("bogo.desktop").exists());

        let app = root.join("firefox.desktop");
        std::fs::write(&app, entry("Firefox", "[Desktop Action new]\nName=New\n")).unwrap();
        add(&own, &app).unwrap();
        assert_eq!(list(&own).len(), 3);
        remove(&own, "firefox").unwrap();
        assert_eq!(list(&own).len(), 2);
        assert!(remove(&own, "../../x").is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
