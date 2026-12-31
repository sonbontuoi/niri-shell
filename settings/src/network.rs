use crate::{
    address::Fields,
    columns, fade, hotspot,
    live::{Items, Line, Live},
    rows,
    store::Store,
    tunnels,
};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell::system::{
    self, Words,
    network::{self, Details, Habits, Lock, Network, Spot, Wired},
    traffic::{self, Traffic, amount},
};
use niri_shell_tongue::{say, word};
use qrcode::{Color, QrCode};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

const SIGNAL: [&str; 4] = ["weak", "ok", "good", "excellent"];

const STRENGTH: [&str; 4] = [word!("Weak"), word!("Fair"), word!("Good"), word!("Excellent")];
const CODE_CORNERS: [(f64, f64); 3] = [(0.0, 0.0), (9.0, 0.0), (0.0, 9.0)];
const CODE_DOTS: [(f64, f64); 7] =
    [(9.0, 9.0), (13.0, 9.0), (11.0, 11.0), (9.0, 13.0), (14.0, 12.0), (12.0, 14.0), (14.0, 14.0)];
static NOTHING: Details = Details {
    address: String::new(),
    gateway: String::new(),
    dns: String::new(),
    address6: String::new(),
    hardware: String::new(),
    card: String::new(),
    profile: String::new(),
};

type Shared<T> = Rc<RefCell<T>>;
type Meters = Rc<RefCell<HashMap<String, Meter>>>;

struct Meter {
    rate: gtk::Label,
    total: adw::ActionRow,
}

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let live = Live::new(store, network::read);
    live.hear(network::listen(), |line| !line.is_empty());
    let switching = live.clone();
    let power = rows::switch(say!("Wi-Fi"), "", false, move |on| {
        if switching.by_hand() {
            switching.order(network::radio(on));
        }
    });
    let joining = live.clone();
    let details: Shared<Details> = Shared::default();
    let known = details.clone();
    let spots = Items::new(|spot: &Spot| spot.name.clone(), move |spot| spot_row(&joining, spot, &known));
    let meters = Meters::default();
    let (building, asking) = (meters.clone(), live.clone());
    let wired = Items::new(|wired: &Wired| wired.device.clone(), move |wired| wired_row(&asking, &building, wired));

    let around = columns::framed(&spots.stage.stack);
    let rescan = rescan_button(&live);
    let wireless = rows::group(say!("Wireless"), &[power.clone().upcast(), around.clone()]);
    let hidden = hidden_button(&live);
    let tools = gtk::Box::builder().spacing(4).build();
    tools.append(&hidden);
    tools.append(&rescan);
    wireless.set_header_suffix(Some(&tools));

    let (private, show_tunnels) = tunnels::group(&live);
    let (sharing, show_sharing) = hotspot::group(&live);
    let cables = rows::group(say!("Wired"), &[wired.stage.stack.clone().upcast()]);
    let page = columns::page(&[wireless.upcast()], &[cables.upcast(), private.upcast(), sharing.upcast()]);
    let before = RefCell::new(None);
    Live::every_second(store, traffic::read).start(&page, move |now| {
        if let Some(now) = now {
            measure(&meters.borrow(), before.replace(Some(now.clone())).as_ref(), now);
        }
    });
    live.start(&page, move |now| {
        let wifi = now.and_then(|now| now.wifi.as_ref());
        details.replace(wifi.map(|wifi| wifi.details.clone()).unwrap_or_default());
        power.set_sensitive(wifi.is_some());
        power.set_active(wifi.is_some_and(|wifi| wifi.on));
        let empty = match wifi {
            None if now.is_none() => say!("NetworkManager does not answer"),
            None => say!("This computer has no Wi-Fi"),
            Some(_) => say!("Looking for networks…"),
        };
        let off = wifi.is_some_and(|wifi| !wifi.on);
        if !off {
            spots.show(wifi.map(|wifi| wifi.spots.as_slice()).unwrap_or_default(), empty);
        }
        fade::reveal(&around, !off);
        fade::reveal(&rescan, wifi.is_some() && !off);
        fade::reveal(&hidden, wifi.is_some() && !off);
        show_sharing(now);
        show_tunnels(now.map(|now| now.tunnels.as_slice()).unwrap_or_default());
        wired.show(now.map(|now| now.wired.as_slice()).unwrap_or_default(), say!("No wired ports"));
    });
    page
}

fn hidden_button(live: &Rc<Live<Network>>) -> gtk::Button {
    let button = rows::small_button("list-add-symbolic", say!("Join a hidden network"));
    let live = live.clone();
    button.connect_clicked(move |button| {
        let (live, button) = (live.clone(), button.clone());
        glib::spawn_future_local(async move {
            let name = adw::EntryRow::builder().title(say!("Name")).activates_default(true).build();
            let password = adw::PasswordEntryRow::builder().title(say!("Password, empty if there is none")).build();
            password.set_activates_default(true);
            let fields = [name.clone().upcast(), password.clone().upcast()];
            let fits = {
                let (name, password) = (name.clone(), password.clone());
                move || !name.text().trim().is_empty() && !(1..8).contains(&password.text().len())
            };
            if rows::ask(&button, say!("Join a hidden network"), "", &fields, fits).await {
                let (name, password) = (name.text().trim().to_owned(), password.text().to_string());
                live.wait(true);
                live.run(move || network::join_new(&name, &password, true)).await;
                live.wait(false);
            }
        });
    });
    fade::hide(&button);
    button
}

fn rescan_button(live: &Rc<Live<Network>>) -> gtk::Stack {
    let button = rows::small_button("view-refresh-symbolic", say!("Scan again"));
    let (stack, scanning) = rows::or_dots(&button, say!("Scanning"));
    let looking = live.clone();
    button.connect_clicked(move |_| {
        let live = looking.clone();
        glib::spawn_future_local(async move {
            live.wait(true);
            live.run(|| system::tell(&network::rescan())).await;
            live.wait(false);
        });
    });
    fade::hide(&stack);
    live.on_wait(scanning);
    stack
}

fn fact(title: &str) -> adw::ActionRow {
    let look = adw::ActionRow::builder().title(title).use_markup(false).subtitle_selectable(true);
    look.css_classes(["property"]).visible(false).build()
}

fn tell(fact: &adw::ActionRow, value: &str) {
    fact.set_subtitle(value);
    fact.set_visible(!value.is_empty());
}

struct Facts([adw::ActionRow; 6]);

impl Facts {
    fn new() -> Self {
        Self(
            [say!("IP address"), say!("Gateway"), "DNS", say!("IPv6 address"), say!("MAC address"), say!("Adapter")]
                .map(fact),
        )
    }

    fn rows(&self) -> Vec<gtk::Widget> {
        self.0.iter().map(|row| row.clone().upcast()).collect()
    }

    fn show(&self, known: &Details) {
        let values = [&known.address, &known.gateway, &known.dns, &known.address6, &known.hardware, &known.card];
        self.0.iter().zip(values).for_each(|(row, value)| tell(row, value));
    }
}

fn wired_row(live: &Rc<Live<Network>>, meters: &Meters, wired: &Wired) -> Line<Wired> {
    let row = adw::ActionRow::builder().title(&wired.device).use_markup(false).activatable(true).build();
    row.add_prefix(&gtk::Image::from_icon_name("network-wired-symbolic"));
    let rate = gtk::Label::builder().css_classes(["numeric", "caption"]).xalign(1.0).justify(gtk::Justification::Right);
    let rate = rate.valign(gtk::Align::Center).build();
    fade::hide(&rate);
    row.add_suffix(&rate);
    let gear = rows::small_button("emblem-system-symbolic", say!("Details"));
    row.add_suffix(&gear);
    row.set_activatable_widget(Some(&gear));

    let (facts, total) = (Facts::new(), fact(say!("Since startup")));
    let mut lines = facts.rows();
    lines.push(total.clone().upcast());
    let fields = Fields::new(live);
    let card = rows::card(&wired.device, &[rows::group("", &lines), fields.group.clone()]);
    let now = Rc::new(RefCell::new(wired.clone()));
    let asked = now.clone();
    gear.connect_clicked(move |gear| {
        fields.open(&asked.borrow().details.profile, asked.borrow().connected);
        card.present(Some(gear));
    });
    meters.borrow_mut().insert(wired.device.clone(), Meter { rate, total });

    let shown = row.clone();
    let update = move |wired: &Wired| {
        let link = wired.link.map(|link| say!("Connected, {} link", traffic::link(link)));
        let plain = if wired.connected { say!("Connected") } else { say!("Cable unplugged") };
        shown.set_subtitle(link.as_deref().unwrap_or(plain));
        facts.show(&wired.details);
        now.replace(wired.clone());
    };
    (row.upcast(), Box::new(update))
}

fn measure(meters: &HashMap<String, Meter>, before: Option<&Traffic>, now: &Traffic) {
    for (device, meter) in meters {
        if let Some((down, up)) = before.and_then(|before| traffic::rate(before, now, device)) {
            meter.rate.set_label(&format!("{}/s ↓\n{}/s ↑", amount(down), amount(up)));
            fade::reveal(&meter.rate, true);
        }
        if let Some(count) = now.of(device) {
            let (received, sent) = (amount(count.received as f64), amount(count.sent as f64));
            tell(&meter.total, &format!("{received} received, {sent} sent"));
        }
    }
}

fn spot_row(live: &Rc<Live<Network>>, spot: &Spot, details: &Shared<Details>) -> Line<Spot> {
    let now = Rc::new(RefCell::new(spot.clone()));
    let row = adw::ActionRow::builder().title(&spot.name).use_markup(false).activatable(true).build();
    let bars = gtk::Image::new();
    let lock = gtk::Image::builder().icon_name("changes-prevent-symbolic").pixel_size(8).valign(gtk::Align::End);
    let lock = lock.opacity(if spot.lock == Lock::Open { 0.0 } else { 1.0 }).margin_bottom(1).build();
    let signal = gtk::Box::builder().spacing(3).valign(gtk::Align::Center).build();
    signal.append(&bars);
    signal.append(&lock);
    row.add_prefix(&signal);
    let busy = Rc::new(rows::busy(&row));
    let code = code_button();
    let gear = rows::small_button("emblem-system-symbolic", say!("Details"));
    row.add_suffix(&code);
    row.add_suffix(&gear);

    let (joining, asked) = (live.clone(), now.clone());
    row.connect_activated(move |row| {
        let (live, spot, row) = (joining.clone(), asked.borrow().clone(), row.clone());
        let busy = busy.clone();
        glib::spawn_future_local(async move { join(&live, spot, &row, &*busy).await });
    });
    let (sharing, asked) = (live.clone(), now.clone());
    code.connect_clicked(move |button| {
        let (live, spot, button) = (sharing.clone(), asked.borrow().clone(), button.clone());
        button.set_sensitive(false);
        glib::spawn_future_local(async move {
            show_code(&live, &spot, &button).await;
            button.set_sensitive(true);
        });
    });
    let card: Shared<Option<SpotCard>> = Shared::default();
    let (opening, asked, open, known) = (live.clone(), now.clone(), card.clone(), details.clone());
    gear.connect_clicked(move |button| {
        if open.borrow().is_some() {
            return;
        }
        let fresh = SpotCard::new(&opening, &asked.borrow());
        fresh.show(&asked.borrow(), &known.borrow());
        let closed = open.clone();
        fresh.dialog.connect_closed(move |_| drop(closed.take()));
        fresh.dialog.present(Some(button));
        open.replace(Some(fresh));
    });

    let (shown, details) = (row.clone(), details.clone());
    let update = move |spot: &Spot| {
        bars.set_icon_name(Some(&format!("network-wireless-signal-{}-symbolic", SIGNAL[usize::from(spot.bars - 1)])));
        shown.set_subtitle(match spot {
            Spot { active: true, .. } => say!("Connected"),
            Spot { known: false, lock: Lock::Company, .. } => say!("Enterprise network, not supported yet"),
            _ => "",
        });
        code.set_visible(spot.known && spot.lock != Lock::Company);
        gear.set_visible(spot.known);
        if let Some(card) = card.borrow().as_ref() {
            card.show(spot, &details.borrow());
        }
        now.replace(spot.clone());
    };
    (row.upcast(), Box::new(update))
}

struct SpotCard {
    dialog: adw::Dialog,
    signal: adw::ActionRow,
    security: adw::ActionRow,
    band: adw::ActionRow,
    facts: Facts,
    _fields: Rc<Fields>,
}

impl SpotCard {
    fn new(live: &Rc<Live<Network>>, spot: &Spot) -> Self {
        let name = &spot.name;
        let [signal, security, band] = [say!("Signal"), say!("Security"), say!("Band")].map(fact);
        let facts = Facts::new();
        let mut lines: Vec<gtk::Widget> = [&signal, &security, &band].map(|row| row.clone().upcast()).into();
        lines.extend(facts.rows());

        let by_hand = Rc::new(Cell::new(false));
        let habit = |title: &str, note: &str, order: fn(&str, bool) -> Words| {
            let (live, name, by_hand) = (live.clone(), name.to_owned(), by_hand.clone());
            rows::switch(title, note, false, move |on| {
                if by_hand.get() {
                    live.order(order(&name, on));
                }
            })
        };
        let automatic = habit(say!("Connect automatically"), "", network::automatic);
        let metered = habit(say!("Metered connection"), say!("Apps may hold back large downloads"), network::metered);
        let habits = rows::group("", &[automatic.clone().upcast(), metered.clone().upcast()]);
        habits.set_sensitive(false);

        let forget = adw::ButtonRow::builder().title(say!("Forget Network")).build();
        forget.add_css_class("destructive-action");
        let fields = Fields::new(live);
        fields.open(name, spot.active);
        let keep = fields.group.clone();
        let groups = [rows::group("", &lines), habits.clone(), keep, rows::group("", &[forget.clone().upcast()])];
        let dialog = rows::card(name, &groups);

        let asked = name.to_owned();
        glib::spawn_future_local(async move {
            if let Ok(Some(now)) = gio::spawn_blocking(move || Habits::of(&asked)).await {
                automatic.set_active(now.automatic);
                metered.set_active(now.metered);
                habits.set_sensitive(true);
                by_hand.set(true);
            }
        });
        let (live, name, card) = (live.clone(), name.to_owned(), dialog.downgrade());
        forget.connect_activated(move |button| {
            let (live, name, card, button) = (live.clone(), name.clone(), card.clone(), button.clone());
            glib::spawn_future_local(async move {
                let question = say!("Forget {}?", name);
                if rows::sure(&button, &question, say!("You will need the password to join it again."), say!("Forget"))
                    .await
                {
                    live.order(network::forget(&name));
                    if let Some(card) = card.upgrade() {
                        card.close();
                    }
                }
            });
        });
        Self { dialog, signal, security, band, facts, _fields: fields }
    }

    fn show(&self, spot: &Spot, details: &Details) {
        tell(&self.signal, say(STRENGTH[usize::from(spot.bars - 1)]));
        tell(&self.security, &spot.security);
        tell(&self.band, &spot.band);
        self.facts.show(if spot.active { details } else { &NOTHING });
    }
}

pub fn code_button() -> gtk::Button {
    let button = rows::small_button("", say!("Share this network"));
    button.set_child(Some(&code_icon()));
    button
}

fn code_icon() -> gtk::DrawingArea {
    let icon = gtk::DrawingArea::builder().content_width(16).content_height(16).halign(gtk::Align::Center).build();
    icon.set_valign(gtk::Align::Center);
    icon.set_draw_func(|icon, cairo, _, _| {
        let ink = icon.color();
        cairo.set_source_rgba(ink.red().into(), ink.green().into(), ink.blue().into(), ink.alpha().into());
        cairo.set_line_width(1.5);
        for (x, y) in CODE_CORNERS {
            cairo.rectangle(x + 0.75, y + 0.75, 5.5, 5.5);
            let _ = cairo.stroke();
            cairo.rectangle(x + 2.5, y + 2.5, 2.0, 2.0);
            let _ = cairo.fill();
        }
        for (x, y) in CODE_DOTS {
            cairo.rectangle(x, y, 2.0, 2.0);
        }
        let _ = cairo.fill();
    });
    icon
}

async fn show_code(live: &Rc<Live<Network>>, spot: &Spot, over: &gtk::Button) {
    let password = match spot.lock {
        Lock::Open => None,
        _ => {
            let name = spot.name.clone();
            let found = gio::spawn_blocking(move || network::password(&name)).await.ok().flatten();
            if found.is_none() {
                return live.store.say(say!("The password of this network is not readable"));
            }
            found
        }
    };
    present_code(&live.store, &spot.name, password.as_deref(), over);
}

pub fn present_code(store: &Store, name: &str, password: Option<&str>, over: &gtk::Button) {
    let Ok(code) = QrCode::new(network::share(name, password)) else {
        return store.say(say!("This network cannot be shared as a code"));
    };
    let picture = gtk::DrawingArea::builder().content_width(240).content_height(240).css_classes(["code"]).build();
    picture.set_halign(gtk::Align::Center);
    let (cells, side) = (code.to_colors(), code.width());
    picture.set_draw_func(move |_, cairo, width, height| {
        let cell = (f64::from(width.min(height)) / (side + 4) as f64).floor();
        let edge = (f64::from(width) - cell * side as f64) / 2.0;
        cairo.set_source_rgb(0.0, 0.0, 0.0);
        for (at, _) in cells.iter().enumerate().filter(|(_, color)| **color == Color::Dark) {
            cairo.rectangle(edge + (at % side) as f64 * cell, edge + (at / side) as f64 * cell, cell, cell);
        }
        let _ = cairo.fill();
    });
    let note = gtk::Label::builder().label(say!("Scan with a phone to join")).css_classes(["dim-label"]).build();
    let inside = gtk::Box::new(gtk::Orientation::Vertical, 14);
    inside.append(&picture);
    inside.append(&note);
    if let Some(password) = password {
        let secret = gtk::Label::builder().label(password).selectable(true).wrap(true).css_classes(["monospace"]);
        inside.append(&secret.wrap_mode(gtk::pango::WrapMode::Char).justify(gtk::Justification::Center).build());
    }
    let group = adw::PreferencesGroup::new();
    group.add(&inside);
    picture.set_focusable(true);
    let card = rows::card(name, &[group]);
    card.set_focus(Some(&picture));
    card.present(Some(over));
}

async fn join(live: &Rc<Live<Network>>, spot: Spot, row: &adw::ActionRow, busy: &dyn Fn(bool)) {
    let name = spot.name.clone();
    let password = match spot.lock {
        _ if spot.active || spot.known => String::new(),
        Lock::Open => String::new(),
        Lock::Company => {
            return live.store.say(say!("This network needs a company account, which is not supported yet"));
        }
        Lock::Password => match ask_password(row, &name).await {
            Some(password) => password,
            None => return,
        },
    };
    row.set_subtitle(if spot.active { say!("Disconnecting") } else { say!("Connecting") });
    busy(true);
    live.run(move || match spot {
        Spot { active: true, .. } => system::tell(&network::leave(&name)),
        Spot { known: true, .. } => system::tell(&network::join_known(&name)),
        _ => network::join_new(&name, &password, false),
    })
    .await;
    busy(false);
}

async fn ask_password(over: &adw::ActionRow, name: &str) -> Option<String> {
    let entry = adw::PasswordEntryRow::builder().title(say!("Password")).activates_default(true).build();
    let typed = entry.clone();
    let answer =
        rows::ask(over, &say!("Join {}", name), "", &[entry.clone().upcast()], move || typed.text().len() >= 8).await;
    answer.then(|| entry.text().to_string())
}
