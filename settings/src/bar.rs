use crate::{columns, fade, rows, store::Store};
use adw::prelude::*;
use niri_shell::{config::BarStyle, limits::Account};
use niri_shell_tongue::say;
use std::rc::Rc;

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let now = store.config().bar.clone();
    let on = |apply: fn(&mut BarStyle, f32)| {
        let store = store.clone();
        move |value: f32| store.change(|c| apply(&mut c.bar, value))
    };
    let flag = |apply: fn(&mut BarStyle, bool)| {
        let store = store.clone();
        move |value: bool| store.change(|c| apply(&mut c.bar, value))
    };
    let shapes = [say!("Separate islands"), say!("One long bar")].map(str::to_owned);
    let shape = store.clone();
    let shape = rows::choice(say!("Shape"), &shapes, usize::from(!now.islands), move |place| {
        shape.change(|c| c.bar.islands = place == 0);
    });

    let haze = store.clone();
    let mist = store.config().glass.mist;
    let mist = rows::percent(say!("Blur strength"), mist, move |mist| haze.change(|c| c.glass.mist = mist));
    let solid = (now.solid, on(|b, v| b.solid = v));
    let glass = rows::glass(solid, (now.blur, flag(|b, v| b.blur = v)), Some(mist));
    glass.set_description(Some(say!("Panels use the same opacity, and the dock the same blur strength")));

    let layout = rows::group(
        say!("Layout"),
        &[
            rows::switch(say!("Show the top bar"), "", now.on, flag(|b, v| b.on = v)).upcast(),
            rows::switch(
                say!("Only on the main display"),
                say!("The one marked as main in Displays"),
                now.only_main,
                flag(|b, v| b.only_main = v),
            )
            .upcast(),
            rows::switch(
                say!("Input language button"),
                say!("Shows EN or VI, click it to switch"),
                now.typing,
                flag(|b, v| b.typing = v),
            )
            .upcast(),
            rows::switch(
                say!("Background apps"),
                say!("Icons of apps that keep running, such as chat and sync. Right-click for their menu"),
                now.tray,
                flag(|b, v| b.tray = v),
            )
            .upcast(),
        ],
    );
    let look = rows::group(
        say!("Look"),
        &[
            shape,
            rows::slider(say!("Height"), (26.0, 48.0, 1.0), now.height, on(|b, v| b.height = v)),
            rows::slider(say!("Corner radius"), (0.0, 24.0, 1.0), now.radius, on(|b, v| b.radius = v)),
            rows::slider(say!("Gap above"), (0.0, 24.0, 1.0), now.margin, on(|b, v| b.margin = v)),
            rows::slider(say!("Gap at the sides"), (0.0, 48.0, 2.0), now.side, on(|b, v| b.side = v)),
            rows::slider(say!("Text size"), (10.0, 18.0, 1.0), now.text, on(|b, v| b.text = v)),
        ],
    );
    let rings = accounts(store);
    columns::page(&[layout.upcast(), glass.upcast()], &[look.upcast(), rings.upcast()])
}

fn accounts(store: &Rc<Store>) -> adw::PreferencesGroup {
    let (shelf, held) = rows::shelf();
    for account in &store.config().bar.accounts {
        shelf.append(&chip(store, account));
    }
    let entry =
        adw::EntryRow::builder().title(say!("Add by command name, such as claude2")).show_apply_button(true).build();
    let store = store.clone();
    entry.connect_apply(move |entry| {
        let Some(account) = Account::from_command(&entry.text()) else {
            return store.say(say!("Use only letters, digits and - _ ."));
        };
        if store.config().bar.accounts.iter().any(|known| known.name == account.name) {
            return store.say(&say!("{} is already there", account.name));
        }
        let chip = chip(&store, &account);
        shelf.append(&chip);
        fade::fade_in(&chip);
        store.change(|c| c.bar.accounts.push(account));
        entry.set_text("");
    });
    let group = rows::group(say!("AI Accounts"), &[held.upcast(), entry.upcast()]);
    group.set_description(Some(say!("One ring each in the bar")));
    group
}

fn chip(store: &Rc<Store>, account: &Account) -> gtk::Button {
    let (store, name) = (store.clone(), account.name.clone());
    rows::chip(account.shown(), move || store.change(|c| c.bar.accounts.retain(|known| known.name != name)))
}
