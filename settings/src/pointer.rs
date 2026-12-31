use crate::{columns, rows, store::Store};
use adw::prelude::*;
use niri_shell::input::Input;
use niri_shell_tongue::say;
use std::rc::Rc;

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let now = store.config().input.clone();
    let (mouse, pad) = (now.mouse, now.touchpad);
    let flag = |apply: fn(&mut Input, bool)| {
        let store = store.clone();
        move |value: bool| store.change(|c| apply(&mut c.input, value))
    };
    let speed = |apply: fn(&mut Input, f32)| {
        let store = store.clone();
        move |share: f32| store.change(|c| apply(&mut c.input, share * 2.0 - 1.0))
    };
    let share = |speed: f32| f32::midpoint(speed, 1.0);
    let row = |title: &str, detail: &str, on: bool, change: fn(&mut Input, bool)| -> gtk::Widget {
        rows::switch(title, detail, on, flag(change)).into()
    };
    let mouse_rows = rows::group(
        say!("Mouse"),
        &[
            row(say!("Left-handed"), say!("Swap the two buttons"), mouse.left_handed, |i, v| i.mouse.left_handed = v),
            row(say!("Natural scrolling"), say!("The page follows the wheel"), mouse.natural, |i, v| {
                i.mouse.natural = v
            }),
            row(say!("Acceleration"), say!("Faster moves go further"), !mouse.flat, |i, v| i.mouse.flat = !v),
            rows::percent(say!("Pointer speed"), share(mouse.speed), speed(|i, v| i.mouse.speed = v)),
        ],
    );
    let pad_rows = rows::group(
        say!("Touchpad"),
        &[
            row(say!("Touchpad"), "", pad.on, |i, v| i.touchpad.on = v),
            row(say!("Keep on with a mouse plugged in"), "", pad.with_mouse, |i, v| i.touchpad.with_mouse = v),
            row(say!("Keep on while typing"), "", pad.typing, |i, v| i.touchpad.typing = v),
            rows::percent(say!("Pointer speed"), share(pad.speed), speed(|i, v| i.touchpad.speed = v)),
        ],
    );
    let gestures = rows::group(
        say!("Gestures"),
        &[
            row(say!("Tap to click"), "", pad.tap, |i, v| i.touchpad.tap = v),
            row(say!("Two-finger right click"), say!("Off: press the bottom right corner"), pad.fingers, |i, v| {
                i.touchpad.fingers = v;
            }),
            row(say!("Natural scrolling"), say!("The page follows your fingers"), pad.natural, |i, v| {
                i.touchpad.natural = v
            }),
        ],
    );
    columns::page(&[mouse_rows.upcast()], &[pad_rows.upcast(), gestures.upcast()])
}
