use crate::{
    columns,
    live::{Items, Line, Live},
    meter::Meter,
    rows,
    store::Store,
};
use adw::prelude::*;
use gtk::glib;
use niri_shell::{
    alerts::{self, Voice},
    system::{
        self,
        sound::{self, Device, Kind, Sound},
    },
};
use niri_shell_tongue::say;
use std::{cell::RefCell, path::PathBuf, rc::Rc};

fn alert_row(store: &Rc<Store>) -> adw::ComboRow {
    let alerts = Rc::new(alerts::all());
    let names: Vec<&str> = std::iter::once(say!("None")).chain(alerts.iter().map(|alert| alert.name)).collect();
    let row = adw::ComboRow::builder().title(say!("Notification sound")).model(&gtk::StringList::new(&names)).build();
    row.set_subtitle(say!("Played when a notification pops up"));
    let known = alerts.clone();
    let place = move |file: Option<&PathBuf>| {
        file.and_then(|file| known.iter().position(|alert| alert.file == *file)).map_or(0, |at| at as u32 + 1)
    };
    row.set_selected(place(store.config().sound.alert.as_ref()));
    let (source, voice) = (store.clone(), RefCell::new(Voice::default()));
    row.connect_selected_notify(move |row| {
        let picked =
            (row.selected() as usize).checked_sub(1).and_then(|at| alerts.get(at)).map(|alert| alert.file.clone());
        if picked != source.config().sound.alert {
            if let Some(file) = &picked {
                voice.borrow_mut().say(file);
            }
            source.change(|config| config.sound.alert = picked);
        }
    });
    let (shown, source) = (row.clone(), Rc::downgrade(store));
    store.on_reset(move || {
        if let Some(store) = source.upgrade() {
            shown.set_selected(place(store.config().sound.alert.as_ref()));
        }
    });
    row
}

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let live = Live::new(store, sound::read);
    live.hear(sound::listen(), sound::is_news);
    let (output, input) = (Side::new(&live, Kind::Output), Side::new(&live, Kind::Input));
    let on = store.config().sound.on_change;
    let changing = store.clone();
    let chirp =
        rows::switch(say!("Volume change sound"), say!("Play a short sound with the volume keys"), on, move |on| {
            changing.change(|config| config.sound.on_change = on);
        });
    let (shown, source) = (chirp.clone(), store.clone());
    store.on_reset(move || shown.set_active(source.config().sound.on_change));
    let alerts = rows::group(say!("Alerts"), &[alert_row(store).upcast(), chirp.upcast()]);
    let page = columns::page(
        &[output.group(say!("Output")).upcast(), alerts.upcast()],
        &[input.group(say!("Input")).upcast()],
    );
    live.start(&page, move |now| {
        output.show(now.map(|sound| sound.outputs.as_slice()));
        input.show(now.map(|sound| sound.inputs.as_slice()));
    });
    page
}

struct Side {
    live: Rc<Live<Sound>>,
    kind: Kind,
    volume: adw::ActionRow,
    scale: gtk::Scale,
    mute: gtk::ToggleButton,
    meter: Rc<Meter>,
    devices: Rc<Items<Device>>,
    node: Rc<RefCell<String>>,
}

impl Side {
    fn new(live: &Rc<Live<Sound>>, kind: Kind) -> Rc<Self> {
        let node = Rc::new(RefCell::new(String::new()));
        let heard = node.clone();
        let scale = rows::dial(live, (0.0, 100.0, 5.0), move |percent| {
            let words = sound::set_volume(kind, &heard.borrow(), percent);
            move || system::tell(&words)
        });
        let mute = gtk::ToggleButton::builder().css_classes(["flat", "circular"]).valign(gtk::Align::Center).build();
        let volume = adw::ActionRow::builder().title(say!("Volume")).sensitive(false).build();
        volume.add_suffix(&rows::with_number(&scale, "%"));
        volume.add_suffix(&mute);

        let anchor = gtk::CheckButton::new();
        let choosing = live.clone();
        let devices =
            Items::new(|device: &Device| device.id.clone(), move |device| device_row(&choosing, kind, &anchor, device));

        let meter = Meter::new(say!("Sound level"));
        let side = Rc::new(Self { live: live.clone(), kind, volume, scale, mute, meter, devices, node });
        let muted = side.clone();
        side.mute.connect_toggled(move |mute| {
            muted.draw_mute();
            if muted.live.by_hand() {
                muted.live.order(sound::set_muted(kind, &muted.node.borrow(), mute.is_active()));
            }
        });
        side.draw_mute();
        side
    }

    fn group(&self, title: &str) -> adw::PreferencesGroup {
        let level = adw::PreferencesRow::builder().activatable(false).focusable(false).child(&self.meter.area).build();
        level.add_css_class("level");
        rows::group(title, &[self.volume.clone().upcast(), level.upcast(), self.devices.stage.stack.clone().upcast()])
    }

    fn draw_mute(&self) {
        let (icon, tip) = match (self.kind, self.mute.is_active()) {
            (Kind::Output, false) => ("audio-volume-high-symbolic", say!("Mute")),
            (Kind::Output, true) => ("audio-volume-muted-symbolic", say!("Unmute")),
            (Kind::Input, false) => ("audio-input-microphone-symbolic", say!("Mute microphone")),
            (Kind::Input, true) => ("microphone-disabled-symbolic", say!("Unmute microphone")),
        };
        self.mute.set_icon_name(icon);
        self.mute.set_tooltip_text(Some(tip));
    }

    fn show(&self, devices: Option<&[Device]>) {
        let empty = if devices.is_some() { say!("No devices") } else { say!("The sound system does not answer") };
        let devices = devices.unwrap_or_default();
        self.devices.show(devices, empty);
        let chosen = devices.iter().find(|device| device.chosen);
        self.volume.set_sensitive(chosen.is_some());
        if let Some(device) = chosen {
            self.node.replace(device.node.clone().unwrap_or_default());
            self.scale.set_value(device.volume.into());
            self.mute.set_active(device.muted);
        }
        let gain = match (self.kind, chosen) {
            (_, Some(device)) if device.muted => 0.0,
            (Kind::Output, Some(device)) => (device.volume as f32 / 100.0).powi(3),
            _ => 1.0,
        };
        self.meter.follow(chosen.and_then(|device| device.echo.as_deref()).map(sound::level), gain);
    }
}

fn device_row(live: &Rc<Live<Sound>>, kind: Kind, anchor: &gtk::CheckButton, device: &Device) -> Line<Device> {
    let check = gtk::CheckButton::builder().group(anchor).valign(gtk::Align::Center).build();
    let row = adw::ActionRow::builder().use_markup(false).activatable_widget(&check).build();
    row.add_prefix(&check);
    let busy = Rc::new(rows::busy(&row));
    let now = Rc::new(RefCell::new(device.clone()));
    let (live, asked) = (live.clone(), now.clone());
    check.connect_toggled(move |check| {
        if !live.by_hand() || !check.is_active() {
            return;
        }
        let (live, device, busy) = (live.clone(), asked.borrow().clone(), busy.clone());
        glib::spawn_future_local(async move {
            busy(true);
            live.run(move || sound::choose(kind, &device)).await;
            busy(false);
        });
    });
    let shown = row.clone();
    let update = move |device: &Device| {
        shown.set_title(&device.title);
        shown.set_subtitle(&device.detail);
        check.set_active(device.chosen);
        now.replace(device.clone());
    };
    (row.upcast(), Box::new(update))
}
