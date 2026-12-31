use crate::{
    live::{Items, Line, Live},
    rows,
};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell::system::{
    self,
    network::{self, Network},
    vpn::{self, Door, Key, Tunnel},
};
use niri_shell_tongue::say;
use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub fn group(live: &Rc<Live<Network>>) -> (adw::PreferencesGroup, impl Fn(&[Tunnel]) + 'static) {
    let source = live.clone();
    let items = Items::new(|tunnel: &Tunnel| tunnel.name.clone(), move |tunnel| line(&source, tunnel));
    let group = rows::group("VPN", &[items.stage.stack.clone().upcast()]);
    let add = rows::small_button("list-add-symbolic", say!("Add from an OpenVPN or WireGuard file"));
    group.set_header_suffix(Some(&add));
    let live = live.clone();
    add.connect_clicked(move |button| {
        let (live, button) = (live.clone(), button.clone());
        glib::spawn_future_local(async move { import(&live, &button).await });
    });
    (group, move |tunnels| items.show(tunnels, say!("No VPN yet")))
}

async fn import(live: &Rc<Live<Network>>, button: &gtk::Button) {
    let kinds = gtk::FileFilter::new();
    kinds.set_name(Some(say!("OpenVPN and WireGuard")));
    for kind in ["ovpn", "conf"] {
        kinds.add_suffix(kind);
    }
    let dialog = gtk::FileDialog::builder().title(say!("Add a VPN")).default_filter(&kinds).build();
    let window = button.root().and_downcast::<gtk::Window>();
    let Ok(file) = dialog.open_future(window.as_ref()).await else { return };
    if let Some(path) = file.path() {
        live.run(move || system::tell(&vpn::import(&path)?)).await;
    }
}

async fn connect(live: Rc<Live<Network>>, name: String, row: adw::ActionRow, switch: gtk::Switch) {
    let looked = gio::spawn_blocking(move || {
        let door = vpn::door(&name);
        let key = vpn::remembered(&door);
        (door, key)
    });
    let Ok((mut door, mut known)) = looked.await else { return };
    let mut note = "";
    loop {
        let key = match known.take() {
            Some(key) => key,
            None => match ask_key(&row, &door, note).await {
                Some(key) => key,
                None => return live.quietly(|| switch.set_active(false)),
            },
        };
        row.set_subtitle(say!("Connecting"));
        let refused = Arc::new(AtomicBool::new(false));
        let (told, tried, typed) = (refused.clone(), door.clone(), key.user.clone());
        live.run(move || {
            told.store(!vpn::enter(&tried, &key)?, Ordering::Relaxed);
            Ok(())
        })
        .await;
        if !refused.load(Ordering::Relaxed) {
            return;
        }
        row.set_subtitle("");
        door.user = door.user.map(|_| typed);
        note = say!("The VPN did not accept this name and password.");
    }
}

async fn ask_key(over: &adw::ActionRow, door: &Door, note: &str) -> Option<Key> {
    let user = adw::EntryRow::builder().title(say!("User name")).activates_default(true).build();
    user.set_text(door.user.as_deref().unwrap_or_default());
    let secret = |name: &&str| {
        let title = if *name == vpn::PASSWORD { say!("Password") } else { say!("Password of the key file") };
        adw::PasswordEntryRow::builder().title(title).activates_default(true).build()
    };
    let secrets: Vec<_> = door.secrets.iter().map(secret).collect();
    let keep = adw::SwitchRow::builder().title(say!("Remember")).active(true).build();
    let named = door.user.is_some();
    let mut fields: Vec<gtk::Widget> = named.then(|| user.clone().upcast()).into_iter().collect();
    fields.extend(secrets.iter().map(|row| row.clone().upcast()));
    fields.push(keep.clone().upcast());
    let fits = {
        let (user, secrets) = (user.clone(), secrets.clone());
        move || (!named || !user.text().trim().is_empty()) && secrets.iter().all(|row| !row.text().is_empty())
    };
    let agreed = rows::ask(over, &say!("Join {}", door.name), note, &fields, fits).await;
    agreed.then(|| Key {
        user: user.text().trim().to_owned(),
        secrets: secrets.iter().map(|row| row.text().to_string()).collect(),
        keep: keep.is_active(),
    })
}

fn line(live: &Rc<Live<Network>>, tunnel: &Tunnel) -> Line<Tunnel> {
    let remove = rows::small_button("user-trash-symbolic", say!("Remove"));
    let (row, switch) = rows::switch_after(&tunnel.name, &remove);
    switch.set_active(tunnel.on);
    row.add_prefix(&gtk::Image::from_icon_name("network-vpn-symbolic"));
    let (turning, name, told) = (live.clone(), tunnel.name.clone(), row.downgrade());
    switch.connect_active_notify(move |switch| {
        let Some(row) = told.upgrade().filter(|_| turning.by_hand()) else { return };
        if switch.is_active() {
            glib::spawn_future_local(connect(turning.clone(), name.clone(), row, switch.clone()));
        } else {
            row.set_subtitle(say!("Disconnecting"));
            turning.order(network::leave(&name));
        }
    });
    let (live, name) = (live.clone(), tunnel.name.clone());
    remove.connect_clicked(move |button| {
        let (live, name, button) = (live.clone(), name.clone(), button.clone());
        glib::spawn_future_local(async move {
            let question = say!("Remove {}?", name);
            if rows::sure(&button, &question, say!("You will need its file to add it again."), say!("Remove")).await {
                live.run(move || vpn::remove(&name)).await;
            }
        });
    });
    let shown = row.clone();
    let update = move |now: &Tunnel| {
        switch.set_active(now.on);
        shown.set_subtitle(if now.on { say!("Connected") } else { "" });
    };
    (row.upcast(), Box::new(update))
}
