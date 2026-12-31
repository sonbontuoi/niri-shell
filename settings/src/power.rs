use crate::{columns, live::Live, rows, store::Store};
use adw::prelude::*;
use niri_shell::{
    rest::{self, Button, Lid, Power},
    system::{
        self,
        power::{self, Cell, Mode, Supplies, Supply},
    },
};
use niri_shell_tongue::say;
use std::rc::Rc;

const LIMITS: (f64, f64, f64) = (40.0, 100.0, 1.0);

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let live = Live::new(store, power::read);
    live.hear(power::listen(), power::is_news);
    let (battery, show_battery) = battery(&live);
    let (modes, show_modes) = modes(&live);
    let own = rows::renewing(store, |store| columns::stacked(&habits(store)));
    let page = columns::page(&[battery.upcast(), modes.upcast()], &[own]);
    live.start(&page, move |now| {
        show_battery(now);
        show_modes(now);
    });
    page
}

fn battery(live: &Rc<Live<Supplies>>) -> (adw::PreferencesGroup, impl Fn(Option<&Supplies>) + 'static) {
    let charge = adw::ActionRow::builder().title(say!("Charge")).build();
    let percent = gtk::Label::builder().css_classes(["numeric"]).build();
    charge.add_suffix(&percent);
    let health = adw::ActionRow::builder().title(say!("Health")).build();
    let limit =
        adw::ActionRow::builder().title(say!("Stop charging at")).subtitle(say!("80% keeps the battery young")).build();
    let dial = rows::dial(live, LIMITS, |percent| move || system::tell(&power::set_limit(percent)));
    limit.add_suffix(&rows::with_number(&dial, "%"));
    let fill = adw::ButtonRow::builder().title(say!("Charge to 100% this time")).build();
    let filling = live.clone();
    fill.connect_activated(move |_| {
        filling.order(power::fill_once());
        filling.store.say(say!("Charging to 100% once"));
    });
    let group = rows::group(
        say!("Battery"),
        &[charge.clone().upcast(), health.clone().upcast(), limit.clone().upcast(), fill.clone().upcast()],
    );
    let shown = group.clone();
    let show = move |now: Option<&Supplies>| {
        let (cell, control) = (now.and_then(|now| now.cell.as_ref()), now.and_then(|now| now.control.as_ref()));
        shown.set_visible(cell.is_some());
        if let Some(cell) = cell {
            percent.set_label(&format!("{}%", cell.percent));
            charge.set_subtitle(cell.state);
            health.set_subtitle(&health_of(cell));
        }
        health.set_visible(cell.is_some_and(|cell| cell.health.is_some()));
        limit.set_visible(control.is_some());
        fill.set_visible(control.is_some_and(|control| control.limit < 100));
        if let Some(control) = control {
            dial.set_value(control.limit.into());
        }
    };
    (group, show)
}

fn health_of(cell: &Cell) -> String {
    let left = cell.health.map(|health| say!("{}% of the original capacity", health)).unwrap_or_default();
    cell.cycles.map_or(left.clone(), |cycles| say!("{}, {} charge cycles", left, cycles))
}

fn modes(live: &Rc<Live<Supplies>>) -> (adw::PreferencesGroup, impl Fn(Option<&Supplies>) + 'static) {
    let names: Vec<String> = Mode::ALL.map(|mode| mode.name().to_owned()).into();
    let row = |title: &str, supply: Supply| {
        let live = live.clone();
        rows::choice(title, &names, 0, move |place| {
            if live.by_hand() {
                live.order(power::set_mode_for(supply, Mode::ALL[place]));
            }
        })
    };
    let supplies = [
        (say!("Now"), Supply::Now),
        (say!("When plugged in"), Supply::Plugged),
        (say!("When on battery"), Supply::Battery),
    ];
    let rows = supplies.map(|(title, supply)| row(title, supply));
    let group = rows::group(say!("Power Mode"), &rows);
    let shown = group.clone();
    let show = move |now: Option<&Supplies>| {
        let control = now.and_then(|now| now.control.as_ref());
        shown.set_visible(control.is_some());
        let Some(control) = control else { return };
        for (row, mode) in rows.iter().zip([control.now, control.plugged, control.battery]) {
            if let Some(row) = row.downcast_ref::<adw::ComboRow>() {
                row.set_selected(mode as u32);
            }
        }
    };
    (group, show)
}

fn habits(store: &Rc<Store>) -> [gtk::Widget; 2] {
    let now = store.config().power.clone();
    let wait = |title: &str, choices: &'static [u32], now: u32, apply: fn(&mut Power, u32)| {
        let store = store.clone();
        let names: Vec<String> = choices.iter().map(|seconds| rest::span(*seconds)).collect();
        rows::choice(title, &names, rest::nearest(choices, now), move |place| {
            store.change(|c| apply(&mut c.power, choices[place]));
        })
    };
    let pick = |title: &str, names: Vec<String>, place: usize, apply: fn(&mut Power, usize)| {
        let store = store.clone();
        rows::choice(title, &names, place, move |place| store.change(|c| apply(&mut c.power, place)))
    };
    let buttons = Button::ALL.map(|(_, name)| say(name).to_owned()).into();
    let lids = Lid::ALL.map(|(_, name)| say(name).to_owned()).into();
    let button = Button::ALL.iter().position(|(button, _)| *button == now.button).unwrap_or(0);
    let lid = Lid::ALL.iter().position(|(lid, _)| *lid == now.lid).unwrap_or(0);
    let screens = wait(say!("Turn off the screens after"), &rest::SCREEN, now.screen_off, |p, v| p.screen_off = v);
    if let Some(row) = screens.downcast_ref::<adw::ComboRow>() {
        row.set_subtitle(say!("Not during a film or a call"));
    }
    let idle = rows::group(
        say!("When You Are Away"),
        &[
            screens,
            wait(say!("Lock after"), &rest::SCREEN, now.lock, |p, v| p.lock = v),
            rows::switch(
                say!("Lock before suspending"),
                say!("Ask for the password when the computer wakes up"),
                now.lock_first,
                {
                    let store = store.clone();
                    move |on| store.change(|c| c.power.lock_first = on)
                },
            )
            .upcast(),
            wait(say!("Suspend on battery after"), &rest::SLEEP, now.sleep_battery, |p, v| p.sleep_battery = v),
            wait(say!("Suspend when plugged in after"), &rest::SLEEP, now.sleep_plugged, |p, v| p.sleep_plugged = v),
        ],
    );
    let pressed = rows::group(
        say!("Buttons"),
        &[
            pick(say!("Power button"), buttons, button, |p, place| p.button = Button::ALL[place].0),
            pick(say!("Closing the lid"), lids, lid, |p, place| p.lid = Lid::ALL[place].0),
        ],
    );
    [idle.upcast(), pressed.upcast()]
}
