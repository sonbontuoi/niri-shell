use super::{
    desk::desk,
    drawn::{LINK, drawn},
    entry::Entry,
    fade::{fade_in, fade_out},
    painter::Wish,
    slot::Slot,
};
use crate::core::{columns::Column, format};
use gtk::{glib, pango, prelude::*};
use niri_shell_tongue::say;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub const EDGE: i32 = 6;
const NAME: i32 = 190;

fn picture(pixels: i32) -> (gtk::Overlay, impl Fn(Option<&Entry>)) {
    let icon = gtk::Image::builder().pixel_size(pixels).build();
    let photo = gtk::Picture::builder().can_shrink(true).css_classes(["photo"]).visible(false);
    let photo = photo.build();
    let link = drawn(LINK);
    link.set_visible(false);
    link.set_css_classes(&["emblem"]);
    link.set_halign(gtk::Align::End);
    link.set_valign(gtk::Align::End);
    link.set_pixel_size((pixels / 4).clamp(8, 32));
    let both = gtk::Overlay::builder().child(&icon).width_request(pixels).height_request(pixels).build();
    both.set_halign(gtk::Align::Center);
    both.set_valign(gtk::Align::Center);
    both.add_overlay(&photo);
    both.add_overlay(&link);
    both.connect_get_child_position(|both, child| {
        let picture = child.downcast_ref::<gtk::Picture>()?.paintable()?;
        let (wide, tall) = (f64::from(both.width()), f64::from(both.height()));
        let (width, height) =
            (f64::from(picture.intrinsic_width().max(1)), f64::from(picture.intrinsic_height().max(1)));
        let scale = (wide / width).min(tall / height).min(1.0);
        let side = |length: f64| (length * scale).round().max(1.0) as i32;
        let (width, height) = (side(width), side(height));
        Some(gtk::gdk::Rectangle::new((both.width() - width) / 2, (both.height() - height) / 2, width, height))
    });
    let wish: RefCell<Option<Wish>> = RefCell::default();
    let waited = Cell::new(false);
    let holder = both.clone();
    let draw = move |entry: Option<&Entry>| {
        let Some(entry) = entry else {
            wish.take();
            waited.set(false);
            photo.set_visible(false);
            photo.set_paintable(gtk::gdk::Paintable::NONE);
            icon.set_opacity(1.0);
            return;
        };
        icon.set_from_gicon(&entry.icon());
        link.set_visible(entry.facts().link);
        let on = desk().prefs().thumbnails;
        if let Some(texture) = entry.picture().filter(|_| on) {
            photo.set_paintable(Some(&texture));
            if !photo.is_visible() {
                photo.set_visible(true);
                if waited.take() {
                    fade_in(&photo);
                    fade_out(&icon, || {});
                } else {
                    photo.set_opacity(1.0);
                    icon.set_opacity(0.0);
                }
            }
        }
        let wanted = pixels * holder.scale_factor();
        if on && wish.borrow().is_none() && entry.picture_size() < wanted {
            waited.set(true);
            wish.replace(desk().painter.want(entry, wanted));
        }
    };
    (both, draw)
}

fn mood(widget: &gtk::Widget, entry: &Entry) {
    let class = |name: &str, on: bool| if on { widget.add_css_class(name) } else { widget.remove_css_class(name) };
    class("cut", desk().is_cut(&entry.uri()));
    class("leaving", entry.leaving().get());
    if entry.fresh().take() {
        fade_in(widget);
    }
}

pub fn width(pixels: i32) -> i32 {
    match pixels {
        0..=48 => 96,
        49..=96 => pixels + 48,
        _ => pixels + 32,
    }
}

pub fn grid(pixels: i32) -> Slot {
    let (image, draw) = picture(pixels);
    let name = gtk::Label::builder().wrap(true).wrap_mode(pango::WrapMode::WordChar).lines(3).max_width_chars(1);
    let name = name.ellipsize(pango::EllipsizeMode::Middle).justify(gtk::Justification::Center).build();
    let cell = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).width_request(width(pixels));
    let cell = cell.halign(gtk::Align::Center).valign(gtk::Align::Start).css_classes(["cell"]).build();
    cell.append(&image);
    cell.append(&name);
    let shown = cell.clone();
    Slot::new(&cell, move |entry| {
        draw(entry);
        if let Some(entry) = entry {
            name.set_text(&entry.facts().name);
            mood(shown.upcast_ref(), entry);
        }
    })
}

pub fn name(pixels: i32) -> Slot {
    let (image, draw) = picture(pixels);
    let label = |classes: &[&str]| {
        let label = gtk::Label::builder().xalign(0.0).ellipsize(pango::EllipsizeMode::Middle).single_line_mode(true);
        label.css_classes(classes.to_vec()).build()
    };
    let (name, place) = (label(&[]), label(&["caption", "dim-label"]));
    let words = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).build();
    words.append(&name);
    words.append(&place);
    let cell = gtk::Box::builder().spacing(EDGE).halign(gtk::Align::Start).width_request(NAME).build();
    cell.append(&image);
    cell.append(&words);
    let shown = cell.clone();
    Slot::new(&cell, move |entry| {
        draw(entry);
        if let Some(entry) = entry {
            name.set_text(&entry.facts().name);
            place.set_text(&entry.facts().place);
            place.set_visible(!entry.facts().place.is_empty());
            mood(shown.upcast_ref(), entry);
        }
    })
}

fn words(tell: impl Fn(&Entry) -> String + 'static) -> Slot {
    let label = gtk::Label::builder().xalign(0.0).css_classes(["dim-label", "numeric"]).single_line_mode(true).build();
    let shown = label.clone();
    Slot::new(&label, move |entry| {
        if let Some(entry) = entry {
            shown.set_text(&tell(entry));
            mood(shown.upcast_ref(), entry);
        }
    })
}

fn when(time: i64) -> String {
    glib::DateTime::now_local().map(|now| format::when(time, &now)).unwrap_or_default()
}

pub fn fact(column: Column, stamped: Rc<Cell<bool>>) -> Slot {
    match column {
        Column::Size => words(|entry| format::size(&entry.facts())),
        Column::Kind => words(|entry| format::kind(&entry.facts())),
        Column::Owner => words(|entry| entry.facts().owner.clone()),
        Column::Group => words(|entry| entry.facts().group.clone()),
        Column::Mode => words(|entry| format::rights(entry.facts().mode, entry.facts().folder)),
        Column::Accessed => words(|entry| when(entry.facts().accessed)),
        Column::Created => words(|entry| when(entry.facts().created)),
        Column::Modified => {
            words(move |entry| when(if stamped.get() { entry.facts().stamp } else { entry.facts().modified }))
        }
        Column::Star => star(),
    }
}

fn star() -> Slot {
    let button = gtk::Button::builder().css_classes(["flat", "circular", "star"]).valign(gtk::Align::Center).build();
    let now: Rc<RefCell<Option<glib::WeakRef<Entry>>>> = Rc::default();
    let own = now.clone();
    button.connect_clicked(move |_| {
        if let Some(entry) = own.borrow().as_ref().and_then(glib::WeakRef::upgrade) {
            let on = !desk().stars.borrow().has(&entry.file());
            desk().star(&[entry], on);
        }
    });
    let shown = button.clone();
    Slot::new(&button, move |entry| {
        now.replace(entry.map(ObjectExt::downgrade));
        if let Some(entry) = entry {
            let on = desk().stars.borrow().has(&entry.file());
            shown.set_icon_name(if on { "starred-symbolic" } else { "non-starred-symbolic" });
            shown.set_tooltip_text(Some(if on { say!("Unstar") } else { say!("Star") }));
            if on {
                shown.add_css_class("on")
            } else {
                shown.remove_css_class("on")
            }
            mood(shown.upcast_ref(), entry);
        }
    })
}

pub fn picture_of(entry: &Entry, pixels: i32) -> gtk::Overlay {
    let (image, draw) = picture(pixels);
    let draw = Rc::new(draw);
    draw(Some(entry));
    let again = draw.clone();
    let handler = RefCell::new(Some(entry.on_touch(move |entry| again(Some(entry)))));
    let entry = entry.clone();
    image.connect_unrealize(move |_| {
        if let Some(handler) = handler.take() {
            entry.disconnect(handler);
        }
    });
    image
}
