use crate::{
    fade,
    live::Live,
    network::{code_button, present_code},
    rows,
};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell::system::{
    hotspot,
    network::{self, Network},
};
use niri_shell_tongue::say;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Default)]
struct Now {
    saved: Cell<bool>,
    joined: RefCell<Option<String>>,
    asking: Cell<bool>,
}

pub fn group(live: &Rc<Live<Network>>) -> (adw::PreferencesGroup, impl Fn(Option<&Network>) + 'static) {
    let now = Rc::new(Now::default());
    let code = code_button();
    fade::hide(&code);
    let (row, switch) = rows::switch_after(say!("Share This Connection over Wi-Fi"), &code);
    let (turning, state) = (live.clone(), now.clone());
    switch.connect_active_notify(move |switch| {
        if turning.by_hand() && !state.asking.get() {
            let (live, state, switch) = (turning.clone(), state.clone(), switch.clone());
            glib::spawn_future_local(async move { turn(&live, &state, &switch).await });
        }
    });
    let source = live.clone();
    code.connect_clicked(move |button| {
        let (live, button) = (source.clone(), button.clone());
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(|| Some((hotspot::name()?, network::password(hotspot::PROFILE)))).await;
            match found.ok().flatten() {
                Some((name, password)) => present_code(&live.store, &name, password.as_deref(), &button),
                None => live.store.say(say!("The hotspot does not answer")),
            }
        });
    });
    let group = rows::group(say!("Hotspot"), &[row.clone().upcast()]);
    let shown = group.clone();
    let show = move |network: Option<&Network>| {
        let wifi = network.and_then(|network| network.wifi.as_ref()).filter(|wifi| wifi.on);
        let hotspot = network.and_then(|network| network.hotspot);
        let on = hotspot == Some(true);
        now.saved.set(hotspot.is_some());
        now.joined
            .replace(wifi.and_then(|wifi| wifi.spots.iter().find(|spot| spot.active)).map(|spot| spot.name.clone()));
        fade::reveal(&shown, wifi.is_some());
        fade::reveal(&code, on);
        if !now.asking.get() {
            switch.set_active(on);
            row.set_subtitle(if on {
                say!("On, scan the code to join")
            } else {
                say!("Phones and laptops nearby can use it")
            });
        }
    };
    (group, show)
}

async fn turn(live: &Rc<Live<Network>>, now: &Now, switch: &gtk::Switch) {
    if !switch.is_active() {
        return live.order(network::leave(hotspot::PROFILE));
    }
    let joined = now.joined.borrow().clone();
    if let Some(joined) = joined {
        now.asking.set(true);
        let detail = say!("Wi-Fi leaves {} while the hotspot is on.", joined);
        let agreed = rows::sure(switch, say!("Turn on the hotspot?"), &detail, say!("Turn On")).await;
        if !agreed {
            switch.set_active(false);
        }
        now.asking.set(false);
        if !agreed {
            return;
        }
    }
    let host = std::fs::read_to_string("/etc/hostname").unwrap_or_default();
    live.order(hotspot::start(now.saved.get(), &host));
}
