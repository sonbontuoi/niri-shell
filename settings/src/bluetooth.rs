use crate::{
    columns,
    live::{Items, Line, Live},
    rows,
    store::Store,
};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell::system::bluetooth::{self, Bluetooth, Gadget};
use niri_shell_tongue::say;
use std::{cell::RefCell, rc::Rc};

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let live = Live::new(store, bluetooth::read);
    live.hear(bluetooth::listen(), bluetooth::is_news);
    let switching = live.clone();
    let power = rows::switch(say!("Bluetooth"), "", false, move |on| {
        if switching.by_hand() {
            glib::spawn_future_local(switching.run(move || bluetooth::power(on)));
        }
    });
    let items = || {
        let live = live.clone();
        Items::new(|gadget: &Gadget| gadget.address.clone(), move |gadget| gadget_row(&live, gadget))
    };
    let (paired, fresh) = (items(), items());

    let search = gtk::Button::builder().label(say!("Search")).css_classes(["flat"]).build();
    let (search_or_dots, searching) = rows::or_dots(&search, say!("Searching"));
    search.connect_clicked(move |_| {
        let searching = searching.clone();
        glib::spawn_future_local(async move {
            searching(true);
            let _ = gio::spawn_blocking(bluetooth::search).await;
            searching(false);
        });
    });
    let around = rows::group(say!("Nearby"), &[columns::framed(&fresh.stage.stack)]);
    around.set_header_suffix(Some(&search_or_dots));

    let known = rows::group(say!("Paired"), &[paired.stage.stack.clone().upcast()]);
    let page = columns::page(
        &[rows::group(say!("This Computer"), &[power.clone().upcast()]).upcast(), known.upcast()],
        &[around.clone().upcast()],
    );
    live.start(&page, move |now| {
        let on = now.is_some_and(|now| now.on);
        power.set_sensitive(now.is_some());
        power.set_active(on);
        power.set_subtitle(if now.is_some() { "" } else { say!("This computer has no Bluetooth") });
        around.set_sensitive(on);
        let (old, new): (Vec<Gadget>, Vec<Gadget>) =
            now.map(|now| now.devices.clone()).unwrap_or_default().into_iter().partition(|gadget| gadget.paired);
        paired.show(&old, say!("No paired devices"));
        fresh.show(
            &new,
            if on { say!("Put the device in pairing mode, then press Search") } else { say!("Bluetooth is off") },
        );
    });
    page
}

fn gadget_row(live: &Rc<Live<Bluetooth>>, gadget: &Gadget) -> Line<Gadget> {
    let now = Rc::new(RefCell::new(gadget.clone()));
    let row = adw::ActionRow::builder().title(&gadget.name).use_markup(false).activatable(true).build();
    row.add_prefix(&gtk::Image::from_icon_name("bluetooth-symbolic"));
    let forget = rows::small_button("user-trash-symbolic", say!("Forget"));
    forget.set_visible(gadget.paired);
    let busy = Rc::new(rows::busy(&row));
    row.add_suffix(&forget);

    let (joining, asked) = (live.clone(), now.clone());
    row.connect_activated(move |row| {
        let (live, gadget, busy) = (joining.clone(), asked.borrow().clone(), busy.clone());
        row.set_subtitle(match gadget {
            Gadget { connected: true, .. } => say!("Disconnecting"),
            Gadget { paired: true, .. } => say!("Connecting"),
            _ => say!("Pairing"),
        });
        busy(true);
        glib::spawn_future_local(async move {
            live.run(move || match gadget.paired {
                true => bluetooth::connect(&gadget.address, !gadget.connected),
                false => bluetooth::pair(&gadget.address),
            })
            .await;
            busy(false);
        });
    });
    let (forgetting, asked) = (live.clone(), now.clone());
    forget.connect_clicked(move |button| {
        let (live, gadget, button) = (forgetting.clone(), asked.borrow().clone(), button.clone());
        glib::spawn_future_local(async move {
            let question = say!("Forget {}?", gadget.name);
            if rows::sure(&button, &question, say!("You will have to pair it again to use it."), say!("Forget")).await {
                live.run(move || bluetooth::forget(&gadget.address)).await;
            }
        });
    });

    let shown = row.clone();
    let update = move |gadget: &Gadget| {
        shown.set_subtitle(&match (gadget.connected, gadget.battery) {
            (true, Some(battery)) => say!("Connected, battery {}%", battery),
            (true, None) => say!("Connected").to_owned(),
            (false, _) => String::new(),
        });
        now.replace(gadget.clone());
    };
    (row.upcast(), Box::new(update))
}
