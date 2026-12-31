use crate::{
    columns, fade,
    live::{Items, Line, Live},
    rows,
    store::Store,
};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell::{
    apps::{self, App, Apps},
    autostart::{self, Entry},
};
use niri_shell_tongue::say;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

const AT_ONCE: usize = 4;
const BREATH: Duration = Duration::from_millis(4);

type Entries = Vec<Entry>;
type Lines = Rc<RefCell<Vec<(adw::ActionRow, String)>>>;

fn read() -> Option<Entries> {
    let (own, shared) = autostart::folders();
    Some(autostart::read(&own, &shared))
}

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let live = Live::new(store, read);
    let list = || {
        let live = live.clone();
        Items::new(|entry: &Entry| entry.id.clone(), move |entry| line(&live, entry))
    };
    let (own, shared) = (list(), list());
    let mine = rows::group(say!("Your Apps"), &[columns::framed(&own.stage.stack)]);
    mine.set_description(Some(say!("They open by themselves when you log in")));
    let add = rows::small_button("list-add-symbolic", say!("Add an app"));
    mine.set_header_suffix(Some(&add));
    let adding = live.clone();
    add.connect_clicked(move |button| pick(&adding, button));
    let theirs = rows::group(say!("System"), &[columns::framed(&shared.stage.stack)]);
    theirs.set_description(Some(say!("Leave these on unless you know what they do")));
    let page = columns::page(&[mine.upcast()], &[theirs.upcast()]);
    live.start(&page, move |entries| {
        let (ours, others): (Entries, Entries) = entries.cloned().unwrap_or_default().into_iter().partition(|e| e.own);
        own.show(&ours, say!("No apps yet"));
        shared.show(&others, say!("Nothing here"));
    });
    page
}

fn line(live: &Rc<Live<Entries>>, entry: &Entry) -> Line<Entry> {
    let row = adw::SwitchRow::builder().use_markup(false).build();
    row.set_title(&entry.name);
    row.set_subtitle(&entry.detail);
    row.set_subtitle_lines(2);
    row.add_prefix(&rows::picture(&entry.icon));
    let (turning, id) = (live.clone(), entry.id.clone());
    row.connect_active_notify(move |row| {
        if turning.by_hand() {
            let (id, on) = (id.clone(), row.is_active());
            glib::spawn_future_local(turning.run(move || {
                let (own, shared) = autostart::folders();
                autostart::set(&own, &shared, &id, on).map_err(|error| error.to_string())
            }));
        }
    });
    if entry.own {
        let remove = rows::small_button("user-trash-symbolic", say!("Remove"));
        row.add_suffix(&remove);
        let (live, id) = (live.clone(), entry.id.clone());
        remove.connect_clicked(move |button| {
            button.set_sensitive(false);
            let id = id.clone();
            glib::spawn_future_local(
                live.run(move || autostart::remove(&autostart::folders().0, &id).map_err(|error| error.to_string())),
            );
        });
    }
    (row.clone().upcast(), Box::new(move |entry: &Entry| row.set_active(entry.on)))
}

fn installed() -> Vec<(App, PathBuf)> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let folders = apps::folders(&home);
    let place =
        |app: &App| folders.iter().map(|dir| dir.join(format!("{}.desktop", app.id))).find(|path| path.exists());
    let mut list: Vec<(App, PathBuf)> =
        Apps::scan(&folders).list.into_iter().filter_map(|app| place(&app).map(|path| (app, path))).collect();
    list.sort_by_key(|(app, _)| app.name.to_lowercase());
    list
}

fn pick(live: &Rc<Live<Entries>>, over: &gtk::Button) {
    let search = gtk::SearchEntry::builder().placeholder_text(say!("Search apps")).build();
    let block = rows::group("", &[search.clone().upcast()]);
    let list = rows::group("", &[]);
    list.add_css_class("joined");
    let dialog = rows::card(say!("Add an App"), &[block, list.clone()]);
    dialog.set_content_height(520);
    let lines: Lines = Rc::default();
    let shown = lines.clone();
    search.connect_search_changed(move |search| {
        let wanted = search.text().to_lowercase();
        shown.borrow().iter().for_each(|(row, name)| fade::reveal(row, name.contains(&wanted)));
    });
    let found = lines.clone();
    search.connect_activate(move |search| {
        let wanted = search.text().to_lowercase();
        let first = found.borrow().iter().find(|(_, name)| name.contains(&wanted)).map(|(row, _)| row.clone());
        if let Some(row) = first {
            row.emit_by_name::<()>("activated", &[]);
        }
    });
    dialog.present(Some(over));
    search.grab_focus();

    let live = live.clone();
    glib::spawn_future_local(async move {
        let apps = gio::spawn_blocking(installed).await.unwrap_or_default();
        for few in apps.chunks(AT_ONCE) {
            for (app, path) in few {
                let row = offer(&live, &dialog, app, path);
                let name = app.name.to_lowercase();
                if !name.contains(&search.text().to_lowercase()) {
                    fade::hide(&row);
                }
                list.add(&row);
                lines.borrow_mut().push((row, name));
            }
            glib::timeout_future(BREATH).await;
        }
    });
}

fn offer(live: &Rc<Live<Entries>>, dialog: &adw::Dialog, app: &App, path: &Path) -> adw::ActionRow {
    let row = adw::ActionRow::builder().use_markup(false).activatable(true).build();
    row.set_title(&app.name);
    row.add_prefix(&rows::picture(&app.icon));
    let (live, dialog, path) = (live.clone(), dialog.downgrade(), path.to_owned());
    row.connect_activated(move |_| {
        let path = path.clone();
        glib::spawn_future_local(
            live.run(move || autostart::add(&autostart::folders().0, &path).map_err(|error| error.to_string())),
        );
        if let Some(dialog) = dialog.upgrade() {
            dialog.close();
        }
    });
    row
}
