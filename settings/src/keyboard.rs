use crate::{columns, rows, store::Store};
use adw::prelude::*;
use niri_shell::{
    input::Keyboard,
    system::{self, keylight},
};
use niri_shell_tongue::say;
use std::rc::Rc;

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let now = store.config().input.keyboard.clone();
    let count = |apply: fn(&mut Keyboard, u32)| {
        let store = store.clone();
        move |value: f32| store.change(|c| apply(&mut c.input.keyboard, value.round() as u32))
    };
    let numlock = {
        let store = store.clone();
        move |on: bool| store.change(|c| c.input.keyboard.numlock = on)
    };
    let holding = rows::group(
        say!("Holding a Key"),
        &[
            rows::slider_in(say!("Wait before repeating"), (150.0, 1000.0, 50.0), " ms", now.delay as f32, {
                count(|k, v| k.delay = v)
            }),
            rows::slider_in(say!("Repeat speed"), (5.0, 80.0, 1.0), "/s", now.rate as f32, count(|k, v| k.rate = v)),
            adw::EntryRow::builder().title(say!("Apply, then try it here")).build().upcast(),
        ],
    );
    let login = rows::group(
        say!("At Login"),
        &[rows::switch(say!("Num Lock"), say!("Digits on the number pad work right away"), now.numlock, numlock)
            .upcast()],
    );
    let right: Vec<gtk::Widget> = std::iter::once(login).chain(light(store)).map(|group| group.upcast()).collect();
    columns::page(&[holding.upcast()], &right)
}

fn light(store: &Rc<Store>) -> Option<adw::PreferencesGroup> {
    let light = keylight::read()?;
    let store = store.clone();
    let row = rows::choice(say!("Brightness"), &light.choices(), light.level as usize, {
        let light = light.clone();
        move |level| {
            if let Err(error) = system::tell(&light.set(level as u32)) {
                store.say(&error);
            }
        }
    });
    Some(rows::group(say!("Key Backlight"), &[row]))
}
