use crate::{columns, fade::Stage, rows, store::Store};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell::{
    icons,
    system::look::{self, Look},
};
use niri_shell_tongue::say;
use std::{cell::Cell, path::PathBuf, rc::Rc};

const SIZES: [u32; 5] = [24, 32, 40, 48, 64];
const SIDE: i32 = 40;
const SAMPLES: [&str; 6] =
    ["user-home", "folder-pictures", "web-browser", "utilities-terminal", "text-x-generic", "preferences-system"];

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let now = store.config().look.clone();
    let samples = Stage::replacing();
    samples.stack.add_css_class("roomy");
    samples.show(&rows::waiting());
    show_samples(&samples, store);
    let (shown, source) = (samples.clone(), store.clone());
    let pick_icons = theme(say!("Icons"), &now.icons, look::icon_themes, move |name| {
        source.change(|c| c.look.icons = name);
        show_samples(&shown, &source);
    });
    let source = store.clone();
    let pick_cursor = theme(say!("Pointer"), &now.cursor, look::cursor_themes, move |name| {
        source.change(|c| c.look.cursor = name);
    });
    let mut sizes = SIZES.to_vec();
    if !sizes.contains(&now.cursor_size) {
        sizes.push(now.cursor_size);
        sizes.sort_unstable();
    }
    let place = sizes.iter().position(|size| *size == now.cursor_size).unwrap_or(0);
    let names: Vec<String> = sizes.iter().map(|size| format!("{size} px")).collect();
    let change = |apply: fn(&mut Look, f64)| {
        let store = store.clone();
        move |value: f64| store.change(|c| apply(&mut c.look, value))
    };
    let (resize, scale, animate) = (
        change(|look, size| look.cursor_size = size as u32),
        change(|look, percent| look.text = (percent / 5.0).round() * 0.05),
        change(|look, on| look.animations = on > 0.0),
    );
    let scheme = rows::group(say!("Style"), &[scheme(store, now.dark)]);
    let icons = rows::group(say!("Icons"), &[pick_icons, samples.stack.upcast()]);
    let pointer = rows::group(
        say!("Pointer"),
        &[pick_cursor, rows::choice(say!("Size"), &names, place, move |place| resize(sizes[place].into()))],
    );
    let reading = rows::group(
        say!("Reading"),
        &[
            rows::slider_in(say!("Text size"), (75.0, 150.0, 5.0), "%", (now.text * 100.0) as f32, move |percent| {
                scale(percent.into());
            }),
            rows::switch(
                say!("Animations"),
                say!("Off: windows and panels appear at once"),
                now.animations,
                move |on| {
                    animate(f64::from(u8::from(on)));
                },
            )
            .upcast(),
        ],
    );
    columns::page(&[scheme.upcast(), reading.upcast()], &[icons.upcast(), pointer.upcast()])
}

fn scheme_name(dark: bool) -> &'static str {
    if dark { "dark" } else { "light" }
}

fn scheme(store: &Rc<Store>, dark: bool) -> gtk::Widget {
    let choice = adw::ToggleGroup::builder().halign(gtk::Align::Center).homogeneous(true).build();
    for (name, label, icon) in
        [("light", say!("Light"), "weather-clear-symbolic"), ("dark", say!("Dark"), "weather-clear-night-symbolic")]
    {
        let face = adw::ButtonContent::builder().label(label).icon_name(icon).margin_start(18).margin_end(18).build();
        choice.add(adw::Toggle::builder().name(name).child(&face).build());
    }
    choice.set_active_name(Some(scheme_name(dark)));
    store.keep_up(&choice, |choice, config| choice.set_active_name(Some(scheme_name(config.look.dark))));
    let store = store.clone();
    choice.connect_active_name_notify(move |choice| {
        let dark = choice.active_name().as_deref() == Some("dark");
        store.change(|c| c.look.dark = dark);
    });
    choice.upcast()
}

fn theme(
    title: &str,
    now: &str,
    list: fn(&[PathBuf]) -> Vec<String>,
    change: impl Fn(String) + 'static,
) -> gtk::Widget {
    let row = adw::ComboRow::builder().title(title).model(&gtk::StringList::new(&[now])).build();
    let text = gtk::PropertyExpression::new(gtk::StringObject::static_type(), gtk::Expression::NONE, "string");
    row.set_expression(Some(&text));
    row.set_enable_search(true);
    row.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
    let (filling, now) = (Rc::new(Cell::new(false)), now.to_owned());
    let quiet = filling.clone();
    row.connect_selected_item_notify(move |row| {
        if let Some(name) = row.selected_item().and_downcast::<gtk::StringObject>().filter(|_| !quiet.get()) {
            change(name.string().into());
        }
    });
    let filled = row.clone();
    glib::spawn_future_local(async move {
        let names = gio::spawn_blocking(move || list(&look::icon_folders())).await.unwrap_or_default();
        let Some(place) = names.iter().position(|name| *name == now) else { return };
        filling.set(true);
        filled.set_model(Some(&gtk::StringList::new(&names.iter().map(String::as_str).collect::<Vec<_>>())));
        filled.set_selected(place as u32);
        filling.set(false);
    });
    row.upcast()
}

fn show_samples(stage: &Stage, store: &Rc<Store>) {
    let (stage, store, theme) = (stage.clone(), store.clone(), store.config().look.icons.clone());
    glib::spawn_future_local(async move {
        let name = theme.clone();
        let find = move || SAMPLES.map(|icon| icons::find(&look::icon_folders(), &name, icon, SIDE as u32));
        let Ok(found) = gio::spawn_blocking(find).await else { return };
        if store.config().look.icons != theme {
            return;
        }
        let look = gtk::Box::builder().spacing(18).halign(gtk::Align::Center).margin_top(14).margin_bottom(14);
        let shelf = look.css_classes(["samples"]).build();
        for path in found.iter().flatten() {
            shelf.append(&gtk::Image::builder().file(path.to_string_lossy()).pixel_size(SIDE).build());
        }
        stage.show(&shelf);
    });
}
