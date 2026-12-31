use super::{acts, desk::desk, entry::Entry, fade, view::View};
use crate::core::archive;
use gtk::{gdk, gio, glib, prelude::*};
use niri_shell_tongue::say;

pub struct Menu(gio::Menu);

impl Menu {
    pub fn new() -> Self {
        Self(gio::Menu::new())
    }

    pub fn section(&self, items: &[Option<gio::MenuItem>]) {
        let section = gio::Menu::new();
        items.iter().flatten().for_each(|item| section.append_item(item));
        if section.n_items() > 0 {
            self.0.append_section(None, &section);
        }
    }

    pub fn done(self) -> gio::MenuModel {
        self.0.upcast()
    }
}

pub fn item(label: &str, action: &str, accel: &str) -> Option<gio::MenuItem> {
    let item = gio::MenuItem::new(Some(label), Some(&format!("win.{action}")));
    if !accel.is_empty() {
        item.set_attribute_value("accel", Some(&accel.to_variant()));
    }
    Some(item)
}

pub fn with(label: &str, action: &str, target: &str) -> Option<gio::MenuItem> {
    let item = gio::MenuItem::new(Some(label), None);
    item.set_action_and_target_value(Some(&format!("win.{action}")), Some(&target.to_variant()));
    Some(item)
}

fn sub(label: &str, items: &[Option<gio::MenuItem>]) -> Option<gio::MenuItem> {
    let menu = gio::Menu::new();
    items.iter().flatten().for_each(|item| menu.append_item(item));
    (menu.n_items() > 0).then(|| gio::MenuItem::new_submenu(Some(label), &menu))
}

fn when(on: bool, item: Option<gio::MenuItem>) -> Option<gio::MenuItem> {
    item.filter(|_| on)
}

fn templates() -> Option<gio::MenuItem> {
    let folder = glib::user_special_dir(glib::UserDirectory::Templates).filter(|path| *path != glib::home_dir())?;
    let mut files: Vec<std::path::PathBuf> =
        std::fs::read_dir(folder).ok()?.flatten().map(|entry| entry.path()).collect();
    files.retain(|path| {
        path.is_file() && !path.file_name().is_some_and(|name| name.as_encoded_bytes().starts_with(b"."))
    });
    files.sort();
    let items: Vec<Option<gio::MenuItem>> = files
        .iter()
        .take(30)
        .map(|path| with(&path.file_stem()?.to_string_lossy(), "new-document", &gio::File::for_path(path).uri()))
        .collect();
    sub(say!("New Document"), &items)
}

pub fn background(view: &View, reload: bool) -> gio::MenuModel {
    let menu = Menu::new();
    let trash = view.trash();
    menu.section(&[
        item(say!("New Folder…"), "new-folder", "<Shift><Control>n"),
        templates().filter(|_| view.folder().is_some()),
        when(view.folder().is_some(), item(say!("Open With…"), "open-folder-with", "")),
    ]);
    if reload {
        menu.section(&[item(say!("Reload"), "reload", "F5"), item(say!("Copy Location"), "copy-location", "")]);
    }
    menu.section(&[item(say!("Paste"), "paste", "<Control>v"), item(say!("Select All"), "select-all", "<Control>a")]);
    menu.section(&[when(trash, item(say!("Empty Trash…"), "empty-trash", ""))]);
    let terminal = acts::terminal().filter(|_| view.folder().is_some());
    menu.section(&[terminal.and_then(|(name, _)| item(&say!("Open {} Here", name), "terminal", "<Control>period"))]);
    menu.section(&[when(view.folder().is_some(), item(say!("Properties"), "folder-properties", ""))]);
    menu.done()
}

pub fn files(view: &View, entries: &[Entry]) -> gio::MenuModel {
    let menu = Menu::new();
    let prefs = desk().prefs().clone();
    let one = match entries {
        [one] => Some(one),
        _ => None,
    };
    let folders = entries.iter().all(|entry| entry.facts().folder);
    if view.trash() {
        menu.section(&[item(say!("Restore From Trash"), "restore", "")]);
        menu.section(&[item(say!("Delete From Trash…"), "delete", "Delete")]);
        menu.section(&[item(say!("Properties"), "properties", "<Alt>Return")]);
        return menu.done();
    }
    let kind = entries.first().map(|entry| entry.facts().kind.clone()).unwrap_or_default();
    let archives = archive::available() && entries.iter().all(|entry| archive::opens(&entry.facts().kind));
    let app = gio::AppInfo::default_for_type(&kind, false).filter(|app| !acts::own(app));
    if folders && one.is_some() {
        menu.section(&[sub(
            say!("Open"),
            &[
                item(say!("Open"), "open", "Return"),
                item(say!("Open in New Tab"), "open-tab", "<Control>Return"),
                item(say!("Open in New Window"), "open-window", "<Shift>Return"),
                item(say!("Open With…"), "open-with", ""),
            ],
        )]);
    } else if folders {
        menu.section(&[item(say!("Open in New Tabs"), "open-tab", "<Control>Return")]);
    } else {
        let label = app.as_ref().filter(|_| one.is_some());
        let label = label.map_or_else(|| say!("Open").to_owned(), |app| say!("Open With {}", app.display_name()));
        menu.section(&[
            when(!archives || app.is_some(), item(&label, "open", "Return")),
            when(one.is_some(), item(say!("Open With…"), "open-with", "")),
        ]);
    }
    menu.section(&[
        when(archives, item(say!("Extract"), "extract", if app.is_none() { "Return" } else { "" })),
        when(archives, item(say!("Extract to…"), "extract-to", "")),
    ]);
    menu.section(&[
        item(say!("Cut"), "cut", "<Control>x"),
        item(say!("Copy"), "copy", "<Control>c"),
        when(folders && one.is_some(), item(say!("Paste Into Folder"), "paste-into", "")),
        item(say!("Move to…"), "move-to", ""),
        item(say!("Copy to…"), "copy-to", ""),
        when(prefs.link, item(say!("Create Link"), "link", "<Control>m")),
    ]);
    menu.section(&[
        item(say!("Rename…"), "rename", "F2"),
        when(archive::available(), item(say!("Compress…"), "compress", "")),
        when(!folders && acts::mailer().is_some(), item(say!("Email…"), "email", "")),
        item(say!("Move to Trash"), "trash", "Delete"),
        when(prefs.delete, item(say!("Delete Permanently…"), "delete", "<Shift>Delete")),
    ]);
    let starred = entries.iter().all(|entry| desk().stars.borrow().has(&entry.file()));
    menu.section(&[when(
        prefs.grid,
        if starred { item(say!("Unstar"), "unstar", "") } else { item(say!("Star"), "star", "") },
    )]);
    let terminal = acts::terminal().filter(|_| folders && one.is_some());
    menu.section(&[terminal.and_then(|(name, _)| item(&say!("Open in {}", name), "terminal", ""))]);
    let lost = one.is_some() && view.folder().is_none();
    menu.section(&[
        when(lost, item(say!("Open Item Location"), "open-location", "<Control><Alt>o")),
        item(say!("Properties"), "properties", "<Alt>Return"),
    ]);
    menu.done()
}

pub fn pop_up(view: &View, (x, y): (f64, f64)) {
    let chosen = view.selected();
    let menu = if chosen.is_empty() { background(view, false) } else { files(view, &chosen) };
    show(view.upcast_ref(), &menu, (x, y));
}

pub fn give_back(popover: &gtk::Popover, over: &gtk::Widget) {
    let before = over.root().and_then(|root| root.focus()).map(|focus| focus.downgrade());
    popover.connect_closed(move |_| {
        if let Some(focus) = before.as_ref().and_then(glib::WeakRef::upgrade).filter(|focus| focus.is_mapped()) {
            focus.grab_focus();
        }
    });
}

pub fn show(over: &gtk::Widget, menu: &gio::MenuModel, (x, y): (f64, f64)) {
    let popover = gtk::PopoverMenu::from_model(Some(menu));
    popover.set_has_arrow(false);
    popover.set_halign(gtk::Align::Start);
    popover.set_position(gtk::PositionType::Bottom);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    popover.set_parent(over);
    give_back(popover.upcast_ref(), over);
    popover.connect_closed(|popover| {
        let popover = popover.clone();
        fade::after(400, move || popover.unparent());
    });
    popover.popup();
}
