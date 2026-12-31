use crate::{
    columns,
    fade::{self, Stage},
    rows,
    store::Store,
};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell_tongue::{say, word};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

struct Kind {
    title: &'static str,
    types: &'static [&'static str],
    family: Option<&'static str>,
}

static KINDS: [Kind; 9] = [
    Kind {
        title: word!("Web"),
        types: &["x-scheme-handler/https", "x-scheme-handler/http", "text/html", "application/xhtml+xml"],
        family: None,
    },
    Kind { title: word!("Mail"), types: &["x-scheme-handler/mailto"], family: None },
    Kind { title: word!("Calendar"), types: &["text/calendar"], family: None },
    Kind { title: word!("Files"), types: &["inode/directory"], family: None },
    Kind { title: word!("Text"), types: &["text/plain"], family: None },
    Kind { title: "PDF", types: &["application/pdf"], family: None },
    Kind { title: word!("Photos"), types: &["image/png"], family: Some("image/") },
    Kind { title: word!("Music"), types: &["audio/mpeg"], family: Some("audio/") },
    Kind { title: word!("Video"), types: &["video/mp4"], family: Some("video/") },
];
const UNSET: &str = word!("Not chosen");

impl Kind {
    fn within(&self, opens: &[String]) -> Vec<String> {
        let named = self.types.iter().copied().filter(|kind| opens.iter().any(|open| open == kind));
        let family = opens
            .iter()
            .map(String::as_str)
            .filter(|open| self.family.is_some_and(|family| open.starts_with(family)) && !self.types.contains(open));
        named.chain(family).map(str::to_owned).collect()
    }
}

fn strays(kinds: &[String], chosen: &str, opener: impl Fn(&str) -> Option<(String, String)>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (id, name) in kinds.iter().filter_map(|kind| opener(kind)) {
        if id != chosen && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

fn opener(kind: &str) -> Option<gio::AppInfo> {
    gio::AppInfo::default_for_type(kind, false)
}

fn id(app: &gio::AppInfo) -> String {
    app.id().map(String::from).unwrap_or_default()
}

fn opens(app: &gio::AppInfo) -> Vec<String> {
    app.supported_types().iter().map(ToString::to_string).collect()
}

struct Choice {
    kind: &'static Kind,
    row: adw::ComboRow,
    face: Stage,
    gather: gtk::Button,
    apps: RefCell<Vec<gio::AppInfo>>,
    chosen: RefCell<Option<gio::AppInfo>>,
    filling: Cell<bool>,
}

impl Choice {
    fn new(store: &Rc<Store>, kind: &'static Kind) -> Rc<Self> {
        let row = adw::ComboRow::builder().title(say(kind.title)).use_markup(false).build();
        let face = Stage::replacing();
        row.add_prefix(&face.stack);
        let gather = gtk::Button::builder().label(say!("Use for All")).valign(gtk::Align::Center).build();
        fade::hide(&gather);
        gather.add_css_class("pill-small");
        row.add_suffix(&gather);
        let choice = Rc::new(Self {
            kind,
            row,
            face,
            gather,
            apps: RefCell::default(),
            chosen: RefCell::default(),
            filling: Cell::new(false),
        });
        let (ours, told) = (choice.clone(), store.clone());
        choice.row.connect_selected_notify(move |row| {
            if ours.filling.get() {
                return;
            }
            let picked = ours.apps.borrow().get(row.selected() as usize).cloned();
            ours.give(&told, picked);
        });
        let (ours, told) = (choice.clone(), store.clone());
        choice.gather.connect_clicked(move |_| {
            let chosen = ours.chosen.borrow().clone();
            ours.give(&told, chosen);
        });
        choice
    }

    fn give(self: &Rc<Self>, store: &Rc<Store>, app: Option<gio::AppInfo>) {
        let kinds = app.as_ref().map(|app| self.kind.within(&opens(app))).unwrap_or_default();
        let failed = app.and_then(|app| kinds.iter().find_map(|kind| app.set_as_default_for_type(kind).err()));
        if let Some(error) = failed {
            store.say(error.message());
        }
        let ours = self.clone();
        glib::idle_add_local_once(move || ours.follow());
    }

    fn follow(&self) {
        let main = self.kind.types[0];
        let chosen = opener(main);
        let mut apps: Vec<gio::AppInfo> = gio::AppInfo::all_for_type(main);
        apps.retain(|app| app.should_show() || chosen.as_ref().is_some_and(|chosen| id(chosen) == id(app)));
        apps.sort_by_key(|app| app.display_name().to_lowercase());
        apps.dedup_by_key(|app| id(app));
        let place = chosen.as_ref().and_then(|chosen| apps.iter().position(|app| id(app) == id(chosen)));
        let mut names: Vec<String> = apps.iter().map(|app| app.display_name().into()).collect();
        if place.is_none() {
            names.push(say(UNSET).to_owned());
        }
        self.filling.set(true);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        self.row.set_model(Some(&gtk::StringList::new(&names)));
        self.row.set_selected(place.unwrap_or(apps.len()) as u32);
        self.filling.set(false);
        self.row.set_sensitive(!apps.is_empty());
        self.wear(chosen.as_ref(), apps.is_empty());
        self.apps.replace(apps);
        self.chosen.replace(chosen);
    }

    fn wear(&self, chosen: Option<&gio::AppInfo>, nobody: bool) {
        if self.chosen.borrow().as_ref().map(id) != chosen.map(id) || self.face.stack.visible_child().is_none() {
            let face = gtk::Image::from_icon_name("application-x-executable-symbolic");
            if let Some(icon) = chosen.and_then(|app| app.icon()) {
                face.set_from_gicon(&icon);
            }
            face.set_pixel_size(32);
            self.face.show(&face);
        }
        let others = chosen.map_or_else(Vec::new, |app| {
            let known = |kind: &str| opener(kind).map(|app| (id(&app), app.display_name().into()));
            strays(&self.kind.within(&opens(app)), &id(app), known)
        });
        let told = match nobody {
            true => say!("No app here can open this").to_owned(),
            false if others.is_empty() => String::new(),
            false => say!("Some of these open in {}", others.join(", ")),
        };
        self.row.set_subtitle(&told);
        fade::reveal(&self.gather, !others.is_empty());
    }
}

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let choices: Vec<Rc<Choice>> = KINDS.iter().map(|kind| Choice::new(store, kind)).collect();
    let rows: Vec<gtk::Widget> = choices.iter().map(|choice| choice.row.clone().upcast()).collect();
    let (first, second) = rows.split_at(rows.len().div_ceil(2));
    let page = columns::page(&[rows::group("", first).upcast()], &[rows::group("", second).upcast()]);
    page.connect_map(move |_| choices.iter().for_each(|choice| choice.follow()));
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(list: &[&str]) -> Vec<String> {
        list.iter().map(|kind| (*kind).to_owned()).collect()
    }

    #[test]
    fn an_app_only_gets_what_it_can_open() {
        let brave = owned(&["text/html", "x-scheme-handler/http", "x-scheme-handler/https", "image/png"]);
        assert_eq!(KINDS[0].within(&brave), owned(&["x-scheme-handler/https", "x-scheme-handler/http", "text/html"]));
        assert!(KINDS[1].within(&brave).is_empty());
    }

    #[test]
    fn a_family_takes_every_sibling_once() {
        let viewer = owned(&["image/jpeg", "image/png", "application/pdf", "image/webp"]);
        assert_eq!(KINDS[6].within(&viewer), owned(&["image/png", "image/jpeg", "image/webp"]));
    }

    #[test]
    fn the_ones_that_open_elsewhere_are_named_once() {
        let opener = |kind: &str| match kind {
            "a" => Some(("fire".to_owned(), "Firefox".to_owned())),
            "b" | "c" => Some(("brave".to_owned(), "Brave".to_owned())),
            _ => None,
        };
        assert_eq!(strays(&owned(&["a", "b", "c", "d"]), "fire", opener), ["Brave"]);
        assert!(strays(&owned(&["a"]), "fire", opener).is_empty());
    }
}
