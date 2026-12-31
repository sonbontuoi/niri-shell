use crate::{fade, live::Live, rows};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell::system::{
    self,
    address::{Address, Part},
    network::{self, Network},
};
use niri_shell_tongue::say;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub struct Fields {
    pub group: adw::PreferencesGroup,
    live: Rc<Live<Network>>,
    way: adw::ComboRow,
    texts: [adw::EntryRow; 3],
    save: adw::ButtonRow,
    saved: RefCell<Address>,
    profile: RefCell<String>,
    active: Cell<bool>,
    filling: Cell<bool>,
}

impl Fields {
    pub fn new(live: &Rc<Live<Network>>) -> Rc<Self> {
        let way = adw::ComboRow::builder()
            .title("IPv4")
            .model(&gtk::StringList::new(&[say!("Automatic"), say!("Manual")]))
            .build();
        let texts = [say!("Address, like 192.168.1.20/24"), say!("Gateway"), say!("DNS servers, separated by commas")]
            .map(|title| adw::EntryRow::builder().title(title).build());
        let save = adw::ButtonRow::builder().title(say!("Save Address")).sensitive(false).build();
        let [address, gateway, dns] = texts.each_ref().map(|row| row.clone().upcast());
        fade::hide(&address);
        fade::hide(&gateway);
        let fields = Rc::new(Self {
            group: rows::group("", &[way.clone().upcast(), address, gateway, dns, save.clone().upcast()]),
            live: live.clone(),
            way,
            texts,
            save,
            saved: RefCell::default(),
            profile: RefCell::default(),
            active: Cell::default(),
            filling: Cell::default(),
        });
        fields.group.set_sensitive(false);
        let ours = Rc::downgrade(&fields);
        let follow = move || {
            if let Some(fields) = ours.upgrade().filter(|fields| !fields.filling.get()) {
                fields.follow();
            }
        };
        let following = follow.clone();
        fields.way.connect_selected_notify(move |_| following());
        for text in &fields.texts {
            let following = follow.clone();
            text.connect_changed(move |_| following());
        }
        let ours = Rc::downgrade(&fields);
        fields.save.connect_activated(move |_| {
            if let Some(fields) = ours.upgrade() {
                glib::spawn_future_local(async move { fields.keep().await });
            }
        });
        fields
    }

    pub fn open(self: &Rc<Self>, profile: &str, active: bool) {
        self.active.set(active);
        fade::reveal(&self.group, !profile.is_empty());
        self.profile.replace(profile.to_owned());
        let (fields, asked) = (self.clone(), profile.to_owned());
        glib::spawn_future_local(async move {
            let name = asked.clone();
            let found = gio::spawn_blocking(move || Address::of(&name)).await.ok().flatten();
            if let Some(found) = found.filter(|_| *fields.profile.borrow() == asked) {
                fields.fill(found);
            }
        });
    }

    fn fill(&self, address: Address) {
        self.filling.set(true);
        self.way.set_selected(u32::from(address.manual));
        for (row, text) in self.texts.iter().zip([&address.address, &address.gateway, &address.dns]) {
            row.set_text(text);
        }
        self.filling.set(false);
        self.saved.replace(address);
        self.group.set_sensitive(true);
        self.follow();
    }

    fn written(&self) -> Address {
        let [address, gateway, dns] = self.texts.each_ref().map(|row| row.text().trim().to_owned());
        Address { manual: self.way.selected() == 1, address, gateway, dns }
    }

    fn follow(&self) {
        let now = self.written();
        let wrong = now.wrong();
        for (row, part) in self.texts.iter().zip([Part::Address, Part::Gateway, Part::Dns]) {
            if wrong == Some(part) && !row.text().is_empty() {
                row.add_css_class("error");
            } else {
                row.remove_css_class("error");
            }
        }
        fade::reveal(&self.texts[0], now.manual);
        fade::reveal(&self.texts[1], now.manual);
        self.save.set_sensitive(wrong.is_none() && now != *self.saved.borrow());
    }

    async fn keep(self: Rc<Self>) {
        let (now, name, active) = (self.written(), self.profile.borrow().clone(), self.active.get());
        self.group.set_sensitive(false);
        let order = now.set(&name);
        let done = self.live.run(move || {
            system::tell(&order)?;
            if active { system::tell(&network::join_known(&name)) } else { Ok(()) }
        });
        if done.await {
            self.saved.replace(now);
        }
        self.group.set_sensitive(true);
        self.way.grab_focus();
        self.follow();
    }
}
