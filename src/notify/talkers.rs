use crate::apps::App;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const MOST: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub struct Talker {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub on: bool,
}

pub fn talkers(apps: &[App], known: &[String], muted: &[String]) -> Vec<Talker> {
    let mut ids: Vec<&String> = apps.iter().filter(|app| app.tells).map(|app| &app.id).collect();
    ids.extend(known.iter().chain(muted));
    ids.sort();
    ids.dedup();
    let mut list: Vec<Talker> = ids
        .into_iter()
        .map(|id| {
            let app = apps.iter().find(|app| app.id == *id);
            let (name, icon) = app.map_or((id.clone(), String::new()), |app| (app.name.clone(), app.icon.clone()));
            Talker { id: id.clone(), name, icon, on: !muted.contains(id) }
        })
        .collect();
    list.sort_by_key(|talker| talker.name.to_lowercase());
    list
}

pub fn file() -> PathBuf {
    let home = || std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state"));
    let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).or_else(home).unwrap_or_default();
    state.join("niri-shell/talkers")
}

pub fn known(path: &Path) -> Vec<String> {
    fs::read_to_string(path).unwrap_or_default().lines().map(str::to_owned).collect()
}

pub fn remember(path: &Path, id: &str) -> io::Result<()> {
    let mut list = known(path);
    if id.trim().is_empty() || id.contains('\n') || list.iter().any(|known| known == id) {
        return Ok(());
    }
    list.push(id.to_owned());
    let kept = &list[list.len().saturating_sub(MOST)..];
    fs::create_dir_all(path.parent().unwrap_or(path))?;
    fs::write(path, kept.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, tells: bool) -> App {
        App { id: id.into(), name: name.into(), icon: id.into(), shown: true, tells, ..App::default() }
    }

    #[test]
    fn it_lists_who_told_something_who_is_silenced_and_who_says_it_will() {
        let apps = [app("b", "beta", true), app("a", "Alpha", false), app("c", "Gamma", false)];
        let list = talkers(&apps, &["c".into(), "script".into()], &["a".into(), "gone.App".into()]);
        let names: Vec<&str> = list.iter().map(|talker| talker.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "beta", "Gamma", "gone.App", "script"]);
        assert_eq!(list.iter().map(|talker| talker.on).collect::<Vec<_>>(), [false, true, true, false, true]);
        assert!(list[3].icon.is_empty());
    }

    #[test]
    fn it_remembers_each_one_once_and_only_so_many() {
        let dir = std::env::temp_dir().join(format!("niri-shell-talkers-{}", std::process::id()));
        let path = dir.join("deep/talkers");
        for id in ["one", "two", "one", "", "bad\nline"] {
            remember(&path, id).unwrap();
        }
        assert_eq!(known(&path), ["one", "two"]);
        for n in 0..300 {
            remember(&path, &n.to_string()).unwrap();
        }
        let kept = known(&path);
        assert_eq!((kept.len(), kept.last().map(String::as_str)), (MOST, Some("299")));
        std::fs::remove_dir_all(dir).unwrap();
        assert!(known(&path).is_empty());
    }
}
