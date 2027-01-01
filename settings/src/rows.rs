use crate::{
    fade::{self, Stage},
    live::Live,
    store::Store,
};
use adw::prelude::*;
use gtk::glib;
use niri_shell_tongue::say;

use std::{cell::Cell, rc::Rc};

const ROOM: i32 = 8;
const DIGITS: usize = 4;

pub fn dots() -> gtk::Box {
    let dots = gtk::Box::builder().spacing(4).halign(gtk::Align::Center).valign(gtk::Align::Center).build();
    for _ in 0..3 {
        dots.append(&gtk::Box::builder().css_classes(["hop"]).build());
    }
    dots
}

pub fn waiting() -> gtk::Box {
    let dots = dots();
    dots.set_margin_top(22);
    dots.set_margin_bottom(22);
    dots.update_property(&[gtk::accessible::Property::Label(say!("Loading"))]);
    dots
}

pub fn or_dots(button: &gtk::Button, tip: &str) -> (gtk::Stack, impl Fn(bool) + Clone + 'static) {
    let (faces, button, dots) = (Stage::keeping(), button.clone(), dots());
    dots.set_tooltip_text(Some(tip));
    faces.show(&button);
    faces.stack.add_child(&dots);
    (faces.stack.clone(), move |busy| if busy { faces.show(&dots) } else { faces.show(&button) })
}

pub fn busy(row: &adw::ActionRow) -> impl Fn(bool) + 'static {
    let (row, dots) = (row.clone(), dots());
    dots.set_margin_end(6);
    fade::hide(&dots);
    row.add_suffix(&dots);
    move |on| {
        row.set_sensitive(!on);
        fade::reveal(&dots, on);
    }
}

fn leave_the_wheel_to_the_page(scale: &gtk::Scale) {
    let controllers: Vec<_> = scale.observe_controllers().into_iter().flatten().collect();
    for wheel in controllers.iter().filter_map(|c| c.downcast_ref::<gtk::EventControllerScroll>()) {
        scale.remove_controller(wheel);
    }
}

fn track((from, to, step): (f64, f64, f64)) -> gtk::Scale {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, from, to, step);
    scale.add_css_class("track");
    leave_the_wheel_to_the_page(&scale);
    scale
}

pub fn with_number(scale: &gtk::Scale, unit: &'static str) -> gtk::Box {
    let number = gtk::Label::builder()
        .width_chars((DIGITS + unit.len()) as i32)
        .xalign(1.0)
        .css_classes(["numeric", "dim-label"])
        .build();
    let tell = move |scale: &gtk::Scale, number: &gtk::Label| number.set_text(&format!("{:.0}{unit}", scale.value()));
    tell(scale, &number);
    let shown = number.clone();
    scale.connect_value_changed(move |scale| tell(scale, &shown));
    let both = gtk::Box::builder().spacing(6).valign(gtk::Align::Center).build();
    both.append(&number);
    both.append(scale);
    both
}

pub fn dial<T: PartialEq + Send + 'static, J: FnOnce() -> Result<(), String> + Send + 'static>(
    live: &Rc<Live<T>>,
    (from, to, step): (f64, f64, f64),
    order: impl Fn(u32) -> J + 'static,
) -> gtk::Scale {
    let scale = track((from, to, step));
    let (live, order) = (live.clone(), Rc::new(order));
    let (wanted, sending) = (Rc::new(Cell::new(None)), Rc::new(Cell::new(false)));
    scale.connect_value_changed(move |scale| {
        if !live.by_hand() {
            return;
        }
        wanted.set(Some(scale.value().round() as u32));
        if sending.replace(true) {
            return;
        }
        let (live, order, wanted, sending) = (live.clone(), order.clone(), wanted.clone(), sending.clone());
        glib::spawn_future_local(async move {
            while let Some(percent) = wanted.take() {
                live.run(order(percent)).await;
            }
            sending.set(false);
        });
    });
    scale
}

pub fn group(title: &str, rows: &[gtk::Widget]) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title(title).build();
    for row in rows {
        group.add(row);
    }
    group
}

pub fn renewing<W: IsA<gtk::Widget>>(store: &Rc<Store>, build: impl Fn(&Rc<Store>) -> W + 'static) -> gtk::Widget {
    let stage = Stage::replacing();
    stage.show(&build(store));
    let (shown, source) = (stage.clone(), store.clone());
    store.on_reset(move || shown.show(&build(&source)));
    stage.stack.upcast()
}

pub fn card(title: &str, groups: &[adw::PreferencesGroup]) -> adw::Dialog {
    let page = adw::PreferencesPage::new();
    groups.iter().for_each(|group| page.add(group));
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&page));
    adw::Dialog::builder().title(title).content_width(440).follows_content_size(false).child(&view).build()
}

pub fn shelf() -> (adw::WrapBox, adw::PreferencesRow) {
    let shelf = adw::WrapBox::builder().child_spacing(6).line_spacing(6).css_classes(["chips"]).build();
    let held = adw::PreferencesRow::builder().activatable(false).focusable(false).child(&shelf).build();
    (shelf, held)
}

pub fn chip(name: &str, remove: impl Fn() + 'static) -> gtk::Button {
    let face = gtk::Box::builder().spacing(8).build();
    face.append(&gtk::Label::new(Some(name)));
    face.append(&gtk::Image::from_icon_name("window-close-symbolic"));
    let tip = say!("Remove {}", name);
    let chip = gtk::Button::builder().child(&face).tooltip_text(tip).css_classes(["pill-small", "chip"]).build();
    chip.connect_clicked(move |chip| {
        chip.set_sensitive(false);
        remove();
        let gone = chip.clone();
        fade::fade_out(chip, move || {
            if let Some(shelf) = gone.parent().and_downcast::<adw::WrapBox>() {
                shelf.remove(&gone);
            }
        });
    });
    chip
}

pub fn list() -> gtk::ListBox {
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    list.set_margin_top(ROOM);
    list.set_margin_bottom(ROOM);
    list.set_margin_start(ROOM);
    list.set_margin_end(ROOM);
    list
}

pub fn slider(title: &str, range: (f64, f64, f64), value: f32, change: impl Fn(f32) + 'static) -> gtk::Widget {
    slider_in(title, range, "", value, change)
}

pub fn percent(title: &str, share: f32, change: impl Fn(f32) + 'static) -> gtk::Widget {
    slider_in(title, (0.0, 100.0, 1.0), "%", share * 100.0, move |value| change(value.round() / 100.0))
}

pub fn slider_in(
    title: &str,
    range: (f64, f64, f64),
    unit: &'static str,
    value: f32,
    change: impl Fn(f32) + 'static,
) -> gtk::Widget {
    let scale = track(range);
    scale.set_value(value.into());
    scale.connect_value_changed(move |scale| change(scale.value() as f32));
    let row = adw::ActionRow::builder().title(title).build();
    row.add_suffix(&with_number(&scale, unit));
    row.upcast()
}

pub fn glass(
    (solid, change): (f32, impl Fn(f32) + 'static),
    (blur, flip): (bool, impl Fn(bool) + 'static),
    more: Option<gtk::Widget>,
) -> adw::PreferencesGroup {
    let blur = switch(say!("Blur what is behind"), "", blur, flip);
    let hazy: Vec<gtk::Widget> = std::iter::once(blur.upcast()).chain(more).collect();
    let greyed = hazy.clone();
    let follow = move |solid: f32| greyed.iter().for_each(|row| row.set_sensitive(solid < 1.0));
    follow(solid);
    let solid = percent(say!("Opacity"), solid, move |value| {
        follow(value);
        change(value);
    });
    let all: Vec<gtk::Widget> = std::iter::once(solid).chain(hazy).collect();
    group(say!("Glass"), &all)
}

pub fn switch(title: &str, subtitle: &str, on: bool, change: impl Fn(bool) + 'static) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder().title(title).subtitle(subtitle).active(on).build();
    row.connect_active_notify(move |row| change(row.is_active()));
    row
}

pub fn switch_after(title: &str, button: &gtk::Button) -> (adw::ActionRow, gtk::Switch) {
    let row = adw::ActionRow::builder().title(title).use_markup(false).build();
    let switch = gtk::Switch::builder().valign(gtk::Align::Center).build();
    row.add_suffix(button);
    row.add_suffix(&switch);
    row.set_activatable_widget(Some(&switch));
    (row, switch)
}

pub fn choice(title: &str, options: &[String], selected: usize, change: impl Fn(usize) + 'static) -> gtk::Widget {
    let names: Vec<&str> = options.iter().map(String::as_str).collect();
    let row = adw::ComboRow::builder().title(title).model(&gtk::StringList::new(&names)).build();
    row.set_selected(selected as u32);
    row.connect_selected_notify(move |row| change(row.selected() as usize));
    row.upcast()
}

pub fn picture(icon: &str) -> gtk::Image {
    let image = if icon.starts_with('/') { gtk::Image::from_file(icon) } else { gtk::Image::from_icon_name(icon) };
    if icon.is_empty() {
        image.set_icon_name(Some("application-x-executable"));
    }
    image.set_pixel_size(32);
    image
}

pub fn small_button(icon: &str, tip: &str) -> gtk::Button {
    let look = gtk::Button::builder().icon_name(icon).tooltip_text(tip).css_classes(["flat", "circular"]);
    look.valign(gtk::Align::Center).build()
}

pub async fn sure(over: &impl IsA<gtk::Widget>, question: &str, detail: &str, yes: &str) -> bool {
    let dialog = adw::AlertDialog::new(Some(question), Some(detail));
    dialog.add_responses(&[("no", say!("Cancel")), ("yes", yes)]);
    dialog.set_response_appearance("yes", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("no"));
    dialog.set_close_response("no");
    dialog.choose_future(Some(over)).await == "yes"
}

pub async fn ask(
    over: &impl IsA<gtk::Widget>,
    title: &str,
    note: &str,
    fields: &[gtk::Widget],
    fits: impl Fn() -> bool + Clone + 'static,
) -> bool {
    let dialog = adw::AlertDialog::new(Some(title), Some(note).filter(|note| !note.is_empty()));
    dialog.set_extra_child(Some(&group("", fields)));
    dialog.add_responses(&[("no", say!("Cancel")), ("join", say!("Join"))]);
    dialog.set_response_appearance("join", adw::ResponseAppearance::Suggested);
    dialog.set_response_enabled("join", fits());
    dialog.set_default_response(Some("join"));
    dialog.set_close_response("no");
    let editable = |field: &gtk::Widget| field.dynamic_cast_ref::<gtk::Editable>().cloned();
    let blank = |field: &&gtk::Widget| editable(field).is_some_and(|field| field.text().is_empty());
    dialog.set_focus(fields.iter().find(blank).or(fields.first()));
    for field in fields.iter().filter_map(editable) {
        let (checked, fits) = (dialog.downgrade(), fits.clone());
        field.connect_changed(move |_| {
            if let Some(dialog) = checked.upgrade() {
                dialog.set_response_enabled("join", fits());
            }
        });
    }
    dialog.choose_future(Some(over)).await == "join"
}
