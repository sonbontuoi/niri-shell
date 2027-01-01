use crate::{columns, fade, live::Live, rows, store::Store};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell::{
    system::{
        self,
        time::{self, Time},
    },
    world::{self, MOST},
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
        &[rows::group(say!("Top Bar"), &[face]).upcast(), rows::renewing(store, abroad)],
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

fn abroad(store: &Rc<Store>) -> adw::PreferencesGroup {
    let (shelf, held) = rows::shelf();
    let zones = store.config().world.zones.clone();
    zones.iter().for_each(|zone| shelf.append(&spot(store, &held, zone)));
    if zones.is_empty() {
        fade::hide(&held);
    }

    let choices = world::choices();
    let names: Vec<&str> = [say!("Choose")].into_iter().chain(choices.iter().map(|c| c.name.as_str())).collect();
    let adding = adw::ComboRow::builder().title(say!("Add a place")).enable_search(true).build();
    adding.set_subtitle(say!("City or country, in English"));
    let text = gtk::PropertyExpression::new(gtk::StringObject::static_type(), gtk::Expression::NONE, "string");
    adding.set_expression(Some(&text));
    adding.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
    adding.set_model(Some(&gtk::StringList::new(&names)));
    let (source, row) = (store.clone(), held.clone());
    adding.connect_selected_notify(move |adding| {
        let picked = (adding.selected() as usize).checked_sub(1);
        let Some(choice) = picked.and_then(|at| choices.get(at)) else { return };
        adding.set_selected(0);
        if source.config().world.zones.len() >= MOST {
            return source.say(&say!("Up to {} places", MOST));
        }
        let mut added = false;
        source.change(|c| added = c.world.add(&choice.zone));
        if !added {
            return source.say(&say!("{} is already there", world::city(&choice.zone)));
        }
        let chip = spot(&source, &row, &choice.zone);
        shelf.append(&chip);
        fade::reveal(&row, true);
        fade::fade_in(&chip);
    });
    let group = rows::group(say!("World Clock"), &[held.upcast(), adding.upcast()]);
    group.set_description(Some(say!("Beside the workspaces in the top bar, click there to see every place")));
    group
}

fn spot(store: &Rc<Store>, held: &adw::PreferencesRow, zone: &str) -> gtk::Button {
    let (store, held, gone) = (store.clone(), held.clone(), zone.to_owned());
    rows::chip(&world::city(zone), move || {
        store.change(|c| c.world.remove(&gone));
        fade::reveal(&held, !store.config().world.zones.is_empty());
    })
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
