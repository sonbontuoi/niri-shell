use crate::{columns, rows, store::Store};
use adw::prelude::*;
use gtk::pango;
use niri_shell_tongue::say;
use std::rc::Rc;

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let now = store.config().dock.clone();
    let on = |apply: fn(&mut niri_shell::config::DockStyle, f32)| {
        let store = store.clone();
        move |value: f32| store.change(|c| apply(&mut c.dock, value))
    };
    let flag = |apply: fn(&mut niri_shell::config::DockStyle, bool)| {
        let store = store.clone();
        move |value: bool| store.change(|c| apply(&mut c.dock, value))
    };

    let font = gtk::FontDialogButton::builder()
        .dialog(&gtk::FontDialog::builder().title(say!("Choose a Font for the Dock")).build())
        .level(gtk::FontLevel::Family)
        .use_font(true)
        .valign(gtk::Align::Center)
        .font_desc(&pango::FontDescription::from_string(if now.font == "sans-serif" { "Sans" } else { &now.font }))
        .build();
    let changed = store.clone();
    font.connect_font_desc_notify(move |button| {
        if let Some(family) = button.font_desc().and_then(|desc| desc.family()) {
            changed.change(|c| c.dock.font = family.to_string());
        }
    });
    let font_row = adw::ActionRow::builder().title(say!("Font")).activatable_widget(&font).build();
    font_row.add_suffix(&font);

    let look = rows::group(
        say!("Look"),
        &[
            rows::slider(say!("Icon size"), (32.0, 96.0, 2.0), now.icon, on(|d, v| d.icon = v)),
            rows::slider(say!("Corner radius"), (0.0, 36.0, 1.0), now.radius, on(|d, v| d.radius = v)),
            rows::slider(say!("Text size"), (10.0, 20.0, 1.0), now.text, on(|d, v| d.text = v)),
            font_row.upcast(),
        ],
    );
    let glass = rows::glass((now.solid, on(|d, v| d.solid = v)), (now.blur, flag(|d, v| d.blur = v)), None);
    let behavior = rows::group(
        say!("Behavior"),
        &[
            rows::switch(
                say!("Only on the main display"),
                say!("The one marked as main in Displays"),
                now.only_main,
                flag(|d, v| d.only_main = v),
            )
            .upcast(),
            rows::switch(
                say!("Hide automatically"),
                say!("Only when a window covers it. Move the pointer to the bottom edge to bring it back"),
                now.auto_hide,
                flag(|d, v| d.auto_hide = v),
            )
            .upcast(),
            rows::switch(
                say!("Show Apps button"),
                say!("At the end of the dock. Super+D opens the same panel"),
                now.apps_button,
                flag(|d, v| d.apps_button = v),
            )
            .upcast(),
            rows::switch(
                say!("Show app names"),
                say!("When the pointer is over an icon"),
                now.names,
                flag(|d, v| d.names = v),
            )
            .upcast(),
        ],
    );
    columns::page(&[look.upcast(), glass.upcast()], &[behavior.upcast()])
}
