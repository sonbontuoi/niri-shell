use crate::{fade, rows, store::Store};
use adw::prelude::*;
use niri_shell::night::{Night, WARMTH, clock};
use niri_shell_tongue::say;
use std::rc::Rc;

const STEP: u16 = 30;

pub fn group(store: &Rc<Store>) -> adw::PreferencesGroup {
    let now = store.config().night.clone();
    let times: Vec<u16> = (0..1440).step_by(STEP.into()).collect();
    let names: Vec<String> = times.iter().map(|minute| clock(*minute)).collect();
    let time = |title: &str, now: u16, apply: fn(&mut Night, u16)| {
        let (store, times) = (store.clone(), times.clone());
        rows::choice(title, &names, usize::from(now / STEP), move |place| {
            store.change(|c| apply(&mut c.night, times[place]));
        })
    };
    let warm = store.clone();
    let (coldest, warmest) = (f32::from(WARMTH.1), f32::from(WARMTH.0));
    let share = (coldest - f32::from(now.warmth)) / (coldest - warmest);
    let details = [
        time(say!("From"), now.from, |night, minute| night.from = minute),
        time(say!("To"), now.to, |night, minute| night.to = minute),
        rows::percent(say!("Warmth"), share, move |share| {
            let kelvin = coldest - (coldest - warmest) * share;
            warm.change(|c| c.night.warmth = (kelvin / 10.0).round() as u16 * 10);
        }),
    ];
    if !now.on {
        details.iter().for_each(fade::hide);
    }
    let (changing, more) = (store.clone(), details.clone());
    let turn = rows::switch(
        say!("Night Light"),
        say!("Warmer colors in the evening are easier on the eyes"),
        now.on,
        move |on| {
            changing.change(|c| c.night.on = on);
            more.iter().for_each(|row| fade::reveal(row, on));
        },
    );
    store.keep_up(&turn, |turn, config| turn.set_active(config.night.on));
    let mut rows = vec![turn.upcast()];
    rows.extend(details);
    rows::group(say!("Night Light"), &rows)
}
