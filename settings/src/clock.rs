use crate::{columns, live::Live, rows, store::Store};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell::system::{
    self,
    time::{self, Time},
};
use niri_shell_tongue::say;
use std::{cell::RefCell, rc::Rc};

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let live = Live::new(store, time::read);
    let automatic = adw::SwitchRow::builder().title(say!("Set the time automatically")).subtitle(" ").build();
    let setting = live.clone();
    automatic.connect_active_notify(move |row| {
        if setting.by_hand() {
            let words = time::set_automatic(row.is_active());
            glib::spawn_future_local(setting.run(move || system::tell(&words)));
        }
    });

    let names: Rc<RefCell<Vec<String>>> = Rc::default();
    let zone = adw::ComboRow::builder().title(say!("Time zone")).enable_search(true).build();
    let text = gtk::PropertyExpression::new(gtk::StringObject::static_type(), gtk::Expression::NONE, "string");
    zone.set_expression(Some(&text));
    zone.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
    let (moving, known) = (live.clone(), names.clone());
    zone.connect_selected_notify(move |row| {
        let picked = known.borrow().get(row.selected() as usize).cloned();
        if let Some(picked) = picked.filter(|_| moving.by_hand()) {
            let words = time::set_zone(&picked);
            glib::spawn_future_local(moving.run(move || system::tell(&words)));
        }
    });

    let place = |store: &Store| u32::from(store.config().bar.twelve);
    let changing = store.clone();
    let faces = [say!("24-hour"), say!("12-hour")].map(str::to_owned);
    let face = rows::choice(say!("Clock"), &faces, place(store) as usize, move |at| {
        changing.change(|c| c.bar.twelve = at == 1);
    });
    if let Some(row) = face.downcast_ref::<adw::ComboRow>() {
        let (row, source) = (row.clone(), Rc::downgrade(store));
        store.on_reset(move || {
            if let Some(store) = source.upgrade() {
                row.set_selected(u32::from(store.config().bar.twelve));
            }
        });
    }

    let page = columns::page(
        &[rows::group(say!("Time"), &[automatic.clone().upcast(), zone.clone().upcast()]).upcast()],
        &[rows::group(say!("Top Bar"), &[face]).upcast()],
    );
    live.start(&page, move |now| {
        let Some(now) = now else { return };
        automatic.set_active(now.automatic);
        automatic.set_subtitle(told(now));
        if names.borrow().is_empty() {
            offer(&zone, &names, now.zone.clone());
        } else {
            select(&zone, &names.borrow(), &now.zone);
        }
    });
    page
}

fn told(now: &Time) -> &'static str {
    match (now.automatic, now.synced) {
        (true, true) => say!("In step with the internet"),
        (true, false) => say!("Waiting for the internet"),
        (false, _) => say!("This computer keeps its own time"),
    }
}

fn select(row: &adw::ComboRow, names: &[String], zone: &str) {
    if let Some(at) = names.iter().position(|name| name == zone) {
        row.set_selected(at as u32);
    }
}

fn offer(row: &adw::ComboRow, names: &Rc<RefCell<Vec<String>>>, zone: String) {
    let (row, names) = (row.clone(), names.clone());
    glib::spawn_future_local(async move {
        let all = gio::spawn_blocking(time::zones).await.unwrap_or_default();
        let shown: Vec<&str> = all.iter().map(String::as_str).collect();
        row.set_model(Some(&gtk::StringList::new(&shown)));
        select(&row, &all, &zone);
        names.replace(all);
    });
}
