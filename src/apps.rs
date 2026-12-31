use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub argv: Vec<String>,
    pub wm_class: Option<String>,
    pub words: String,
    pub shown: bool,
    pub tells: bool,
}

pub fn parse_entry(id: &str, text: &str) -> Option<App> {
    let fields: Vec<(&str, &str)> = text
        .lines()
        .skip_while(|l| l.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim(), v.trim()))
        .collect();
    let get = |key: &str| fields.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);

    let ours = |desktops: &str| desktops.split(';').any(|desktop| desktop == "niri");
    let hidden = ["NoDisplay", "Hidden"].iter().any(|key| get(key) == Some("true"));
    let name = get("Name").unwrap_or(id);
    let mut argv = split_exec(get("Exec")?, name);
    if argv.is_empty() {
        return None;
    }
    if get("Terminal") == Some("true") {
        argv.splice(0..0, ["alacritty".to_owned(), "-e".to_owned()]);
    }
    Some(App {
        id: id.to_owned(),
        name: name.to_owned(),
        icon: get("Icon").unwrap_or(id).to_owned(),
        argv,
        wm_class: get("StartupWMClass").map(str::to_owned),
        words: ["GenericName", "Keywords"].iter().filter_map(|key| get(key)).collect::<Vec<_>>().join(";"),
        tells: get("X-GNOME-UsesNotifications") == Some("true"),
        shown: !hidden && get("OnlyShowIn").is_none_or(ours) && !get("NotShowIn").is_some_and(ours),
    })
}

fn split_exec(exec: &str, name: &str) -> Vec<String> {
    let mut argv = Vec::new();
    let mut arg = String::new();
    let mut keep = false;
    let mut quoted = false;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                keep |= !quoted && !arg.is_empty();
            }
            '\\' if quoted => arg.extend(chars.next()),
            '%' => match chars.next() {
                Some('%') => arg.push('%'),
                Some('c') => arg.push_str(name),
                _ => {}
            },
            c if c.is_whitespace() && !quoted => {
                if keep || !arg.is_empty() {
                    argv.push(std::mem::take(&mut arg));
                }
                keep = false;
            }
            c => arg.push(c),
        }
    }
    if keep || !arg.is_empty() {
        argv.push(arg);
    }
    argv
}

pub fn data_dirs(home: &Path) -> Vec<PathBuf> {
    let own = std::env::var_os("XDG_DATA_HOME").map_or(home.join(".local/share"), PathBuf::from);
    let shared = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty());
    let shared = shared.unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    let mut dirs = vec![own.clone()];
    dirs.extend(shared.split(':').map(PathBuf::from));
    for flatpak in [own.join("flatpak/exports/share"), "/var/lib/flatpak/exports/share".into()] {
        if !dirs.contains(&flatpak) {
            dirs.push(flatpak);
        }
    }
    dirs
}

pub fn folders(home: &Path) -> Vec<PathBuf> {
    data_dirs(home).iter().map(|dir| dir.join("applications")).collect()
}

#[derive(Debug, Default)]
pub struct Apps {
    pub list: Vec<App>,
}

impl Apps {
    pub fn scan(dirs: &[PathBuf]) -> Self {
        let mut seen = HashSet::new();
        let mut list = Vec::new();
        for entry in dirs.iter().filter_map(|d| d.read_dir().ok()).flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "desktop") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else { continue };
            if !seen.insert(id.to_owned()) {
                continue;
            }
            if let Some(app) = std::fs::read_to_string(&path).ok().and_then(|t| parse_entry(id, &t)) {
                list.push(app);
            }
        }
        Self { list }
    }

    pub fn resolve(&self, app_id: &str) -> Option<&App> {
        let same = |s: &str| s.eq_ignore_ascii_case(app_id);
        self.list
            .iter()
            .find(|a| same(&a.id))
            .or_else(|| self.list.iter().find(|a| a.wm_class.as_deref().is_some_and(same)))
            .or_else(|| self.list.iter().find(|a| a.id.rsplit('.').next().is_some_and(same)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_field_codes_and_keeps_quoted_arguments() {
        let app = parse_entry(
            "x",
            "[Desktop Entry]\nType=Application\nName=X\nName[vi]=Khác\nIcon=x\nExec=\"/opt/my app/x\" --name \"%c\" --new %U 100%%\n[Desktop Action a]\nExec=no\n",
        )
        .unwrap();
        assert_eq!(app.argv, ["/opt/my app/x", "--name", "X", "--new", "100%"]);
        assert_eq!(app.name, "X");
    }

    #[test]
    fn terminal_apps_run_inside_alacritty() {
        let app = parse_entry("t", "[Desktop Entry]\nName=T\nExec=htop\nTerminal=true\n").unwrap();
        assert_eq!(app.argv, ["alacritty", "-e", "htop"]);
    }

    #[test]
    fn only_apps_meant_for_this_desktop_are_shown() {
        let shown = |more: &str| parse_entry("t", &format!("[Desktop Entry]\nName=T\nExec=t\n{more}\n")).unwrap().shown;
        assert!(shown("") && shown("OnlyShowIn=GNOME;niri;") && shown("NotShowIn=KDE;") && shown("NoDisplay=false"));
        assert!(!shown("NoDisplay=true") && !shown("Hidden=true"));
        assert!(!shown("OnlyShowIn=GNOME;") && !shown("NotShowIn=niri;"));
        let app =
            parse_entry("t", "[Desktop Entry]\nName=T\nExec=t\nGenericName=Web Browser\nKeywords=net;www;\n").unwrap();
        assert_eq!(app.words, "Web Browser;net;www;");
    }

    #[test]
    fn entry_without_exec_is_ignored() {
        assert!(parse_entry("t", "[Desktop Entry]\nName=T\n").is_none());
    }

    #[test]
    fn resolves_by_id_then_class_then_last_part() {
        let app = |id: &str, class: Option<&str>| App {
            id: id.into(),
            name: id.into(),
            icon: String::new(),
            argv: vec![],
            wm_class: class.map(Into::into),
            ..App::default()
        };
        let apps =
            Apps { list: vec![app("org.gnome.Nautilus", None), app("code", Some("Code")), app("Alacritty", None)] };
        assert_eq!(apps.resolve("alacritty").unwrap().id, "Alacritty");
        assert_eq!(apps.resolve("Code").unwrap().id, "code");
        assert_eq!(apps.resolve("nautilus").unwrap().id, "org.gnome.Nautilus");
        assert!(apps.resolve("lạ").is_none());
    }

    #[test]
    fn earlier_directory_wins() {
        let root = std::env::temp_dir().join(format!("niri-shell-apps-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        for (dir, name) in [(&a, "Mới"), (&b, "Cũ")] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("x.desktop"), format!("[Desktop Entry]\nName={name}\nExec=x\n")).unwrap();
        }
        let apps = Apps::scan(&[a, b]);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(apps.list.len(), 1);
        assert_eq!(apps.list[0].name, "Mới");
    }
}
