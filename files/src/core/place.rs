use gtk::{gio, glib, prelude::*};
use niri_shell_tongue::{say, word};
use std::path::Path;

#[derive(Clone, Debug)]
pub enum Place {
    Folder(gio::File),
    Recent,
    Starred,
    Trash,
    Network,
}

impl PartialEq for Place {
    fn eq(&self, other: &Self) -> bool {
        match (self.file(), other.file()) {
            (Some(own), Some(other)) => own.equal(other),
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Crumb {
    pub title: String,
    pub icon: Option<&'static str>,
    pub place: Place,
}

const SPECIAL: [(&str, &str, &str, Place); 4] = [
    ("recent:///", word!("Recent"), "document-open-recent-symbolic", Place::Recent),
    ("starred:///", word!("Starred"), "starred-symbolic", Place::Starred),
    ("network:///", word!("Network"), "network-workgroup-symbolic", Place::Network),
    ("trash:///", word!("Trash"), "user-trash-symbolic", Place::Trash),
];

impl Place {
    pub fn home() -> Self {
        Self::Folder(gio::File::for_path(glib::home_dir()))
    }

    pub fn parse(text: &str, base: &gio::File, home: &Path) -> Self {
        let text = text.trim();
        if let Some((.., place)) = SPECIAL.into_iter().find(|(uri, ..)| text.starts_with(uri.trim_end_matches('/'))) {
            return place;
        }
        if text.contains("://") {
            return Self::Folder(gio::File::for_uri(text));
        }
        let inside = text.strip_prefix('~').filter(|rest| rest.is_empty() || rest.starts_with('/'));
        Self::Folder(match inside {
            Some(rest) => gio::File::for_path(home.join(rest.trim_start_matches('/'))),
            None => base.resolve_relative_path(text),
        })
    }

    pub fn file(&self) -> Option<&gio::File> {
        match self {
            Self::Folder(file) => Some(file),
            _ => None,
        }
    }

    pub fn address(&self) -> String {
        match (self, self.file()) {
            (_, Some(file)) => file.parse_name().into(),
            _ => SPECIAL.iter().find(|(.., place)| place == self).map(|(uri, ..)| (*uri).into()).unwrap_or_default(),
        }
    }

    pub fn parent(&self) -> Option<Self> {
        self.file()?.parent().map(Self::Folder)
    }

    pub fn crumbs(&self, home: &Path, mounts: &[(gio::File, String)]) -> Vec<Crumb> {
        let Some(file) = self.file() else {
            let known = SPECIAL.iter().filter(|(.., place)| place == self);
            let crumb = |(_, title, icon, place): &(&str, &'static str, &'static str, Self)| Crumb {
                title: say(title).into(),
                icon: Some(icon),
                place: place.clone(),
            };
            return known.map(crumb).collect();
        };
        let mut crumbs = Vec::new();
        let mut next = Some(file.clone());
        let home = gio::File::for_path(home);
        while let Some(file) = next {
            let root = if file.equal(&home) {
                Some((say!("Home").to_owned(), "user-home-symbolic"))
            } else if let Some((_, name)) = mounts.iter().find(|(root, _)| root.equal(&file)) {
                Some((name.clone(), "drive-harddisk-symbolic"))
            } else {
                None
            };
            next = file.parent().filter(|_| root.is_none());
            let root = root.or_else(|| next.is_none().then(|| (origin(&file), "drive-harddisk-symbolic")));
            let (title, icon) = match root {
                Some((title, icon)) => (title, Some(icon)),
                None => (file.basename().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(), None),
            };
            crumbs.push(Crumb { title, icon, place: Self::Folder(file) });
        }
        crumbs.reverse();
        crumbs
    }

    pub fn title(&self, home: &Path, mounts: &[(gio::File, String)]) -> String {
        self.crumbs(home, mounts).pop().map(|crumb| crumb.title).unwrap_or_default()
    }
}

fn origin(file: &gio::File) -> String {
    if file.is_native() {
        return "/".into();
    }
    let uri = file.uri();
    uri.split("://").nth(1).and_then(|rest| rest.split('/').next()).unwrap_or(&uri).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "/home/me";

    fn folder(path: &str) -> Place {
        Place::Folder(gio::File::for_path(path))
    }

    fn titles(place: &Place) -> Vec<String> {
        let mounts = [(gio::File::for_path("/run/media/me/USB"), "Stick".to_owned())];
        place.crumbs(Path::new(HOME), &mounts).into_iter().map(|crumb| crumb.title).collect()
    }

    #[test]
    fn typed_text_becomes_a_place() {
        let parse = |text: &str| Place::parse(text, &gio::File::for_path("/srv/data"), Path::new(HOME));
        assert_eq!(parse("~"), folder("/home/me"));
        assert_eq!(parse(" ~/Music "), folder("/home/me/Music"));
        assert_eq!(parse("/etc/"), folder("/etc"));
        assert_eq!(parse("sub/dir"), folder("/srv/data/sub/dir"));
        assert_eq!(parse("../x"), folder("/srv/x"));
        assert_eq!(parse("file:///a%20b"), folder("/a b"));
        assert_eq!(parse("trash:///"), Place::Trash);
        assert_eq!(parse("recent:///"), Place::Recent);
        assert_eq!(parse("starred:///"), Place::Starred);
        assert_eq!(parse("network:///"), Place::Network);
    }

    #[test]
    fn addresses_read_back() {
        for place in [folder("/a b/c"), Place::Trash, Place::Recent, Place::Starred, Place::Network] {
            let text = place.address();
            assert_eq!(Place::parse(&text, &gio::File::for_path("/"), Path::new(HOME)), place, "{text}");
        }
        assert_eq!(folder("/a b/c").address(), "/a b/c");
    }

    #[test]
    fn the_path_starts_at_home_at_the_drive_or_at_the_root() {
        assert_eq!(titles(&folder("/home/me")), ["Home"]);
        assert_eq!(titles(&folder("/home/me/Projects/alpha")), ["Home", "Projects", "alpha"]);
        assert_eq!(titles(&folder("/home/meo/x")), ["/", "home", "meo", "x"]);
        assert_eq!(titles(&folder("/run/media/me/USB/music")), ["Stick", "music"]);
        assert_eq!(titles(&folder("/")), ["/"]);
        assert_eq!(titles(&Place::Trash), ["Trash"]);
    }

    #[test]
    fn every_crumb_leads_to_its_folder() {
        let crumbs = folder("/home/me/Projects/alpha").crumbs(Path::new(HOME), &[]);
        assert_eq!(crumbs[1].place, folder("/home/me/Projects"));
        assert!(crumbs[0].icon.is_some() && crumbs[1].icon.is_none());
    }

    #[test]
    fn going_up_stops_at_the_root() {
        assert_eq!(folder("/a/b").parent(), Some(folder("/a")));
        assert_eq!(folder("/").parent(), None);
        assert_eq!(Place::Trash.parent(), None);
    }
}
