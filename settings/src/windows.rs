use crate::{columns, rows, store::Store};
use adw::prelude::*;
use niri_shell::config::{Corner, Windows};
use niri_shell_tongue::say;
use std::rc::Rc;

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let now = store.config().windows.clone();
    let on = |apply: fn(&mut Windows, f32)| {
        let store = store.clone();
        move |value: f32| store.change(|c| apply(&mut c.windows, value))
    };
    let flag = |apply: fn(&mut Windows, bool)| {
        let store = store.clone();
        move |value: bool| store.change(|c| apply(&mut c.windows, value))
    };
    let spots = rows::group(say!("Hot Corners"), &[corners(store)]);
    spots.set_description(Some(say!("Push the pointer into a ticked corner to open the overview, same as Super+O")));
    let fresh = rows::group(
        say!("New Windows"),
        &[rows::switch(
            say!("Floating"),
            say!("For the first window on a workspace. Later ones follow the selected window, press Super+G to switch"),
            now.floating,
            flag(|w, v| w.floating = v),
        )
        .upcast()],
    );
    let gaps = rows::group(
        say!("Gaps When Tiled"),
        &[
            rows::slider(say!("Between windows"), (0.0, 48.0, 2.0), now.gap, on(|w, v| w.gap = v)),
            rows::slider(say!("To the screen edge"), (0.0, 48.0, 2.0), now.edge, on(|w, v| w.edge = v)),
        ],
    );
    let look = rows::group(
        say!("Look"),
        &[
            rows::slider(say!("Corner radius"), (0.0, 24.0, 1.0), now.radius, on(|w, v| w.radius = v)),
            rows::switch(say!("Tilt windows as they open and close"), "", now.tilt, flag(|w, v| w.tilt = v)).upcast(),
            rows::switch(say!("Outline the selected window"), "", now.ring, flag(|w, v| w.ring = v)).upcast(),
        ],
    );
    columns::page(&[spots.upcast(), fresh.upcast()], &[gaps.upcast(), look.upcast()])
}

fn corners(store: &Rc<Store>) -> gtk::Widget {
    let glass = gtk::Box::builder().width_request(272).height_request(153).css_classes(["glass"]).build();
    let screen = gtk::Overlay::builder().child(&glass).halign(gtk::Align::Center).margin_top(8).build();
    for corner in Corner::ALL {
        let (side, end, tip) = match corner {
            Corner::TopLeft => (gtk::Align::Start, gtk::Align::Start, say!("Top left")),
            Corner::TopRight => (gtk::Align::End, gtk::Align::Start, say!("Top right")),
            Corner::BottomLeft => (gtk::Align::Start, gtk::Align::End, say!("Bottom left")),
            Corner::BottomRight => (gtk::Align::End, gtk::Align::End, say!("Bottom right")),
        };
        let look = gtk::CheckButton::builder().halign(side).valign(end).tooltip_text(tip).css_classes(["corner"]);
        let tick = look.active(store.config().windows.corners.contains(&corner)).build();
        tick.update_property(&[gtk::accessible::Property::Label(tip)]);
        let store = store.clone();
        tick.connect_toggled(move |tick| store.change(|c| c.windows.set_corner(corner, tick.is_active())));
        screen.add_overlay(&tick);
    }
    screen.upcast()
}
