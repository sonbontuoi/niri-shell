use super::{
    desk::desk,
    drag,
    fade::{self, fade_in, fade_out},
};
use crate::core::place::{Crumb, Place};
use gtk::{gdk, gio, glib, prelude::*};
use niri_shell_tongue::say;
use std::{cell::RefCell, rc::Rc};

const LONG: i32 = 28;

pub type Go = Rc<dyn Fn(Place, bool)>;

pub struct Pathbar {
    pub root: gtk::Box,
    pub menu: gtk::MenuButton,
    crumbs: gtk::Box,
    scrolled: gtk::ScrolledWindow,
    shown: Rc<RefCell<Vec<Crumb>>>,
    go: Go,
    ask: Rc<dyn Fn()>,
}

impl Pathbar {
    pub fn new(go: Go, ask: Rc<dyn Fn()>) -> Self {
        let crumbs = gtk::Box::builder().build();
        let scrolled = gtk::ScrolledWindow::builder().child(&crumbs).hexpand(true).css_classes(["crumbs"]);
        let scrolled = scrolled.vscrollbar_policy(gtk::PolicyType::Never).hscrollbar_policy(gtk::PolicyType::External);
        let scrolled = scrolled.min_content_width(60).build();
        let menu = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .tooltip_text(say!("Current Folder Menu"))
            .build();
        menu.set_css_classes(&["flat", "crumb-menu"]);
        let root = gtk::Box::builder().css_classes(["pathbar"]).hexpand(true).valign(gtk::Align::Center).build();
        root.append(&scrolled);
        root.append(&menu);
        scrolled.hadjustment().connect_changed(|side| side.set_value(side.upper() - side.page_size()));
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let side = scrolled.hadjustment();
        wheel.connect_scroll(move |_, _, step| {
            side.set_value(side.value() + step * 40.0);
            glib::Propagation::Stop
        });
        scrolled.add_controller(wheel);
        scrolled.set_cursor_from_name(Some("text"));
        scrolled.set_tooltip_text(Some(say!("Enter Location")));
        let click = gtk::GestureClick::builder().button(gdk::BUTTON_PRIMARY).build();
        let blank = ask.clone();
        click.connect_released(move |_, _, _, _| blank());
        scrolled.add_controller(click);
        Self { root, menu, crumbs, scrolled, shown: Rc::default(), go, ask }
    }

    pub fn show(&self, place: &Place) {
        let new = place.crumbs(&glib::home_dir(), &desk().mounts());
        if *self.shown.borrow() == new {
            return;
        }
        let same = self.shown.borrow().iter().zip(&new).take_while(|(old, new)| old == new).count();
        let mut keep = self.crumbs.first_child();
        for _ in 0..same {
            keep = keep.and_then(|child| child.next_sibling());
        }
        while let Some(old) = keep {
            keep = old.next_sibling();
            let crumbs = self.crumbs.clone();
            old.set_can_target(false);
            if old.has_css_class("going") {
                continue;
            }
            old.add_css_class("going");
            let gone = old.clone();
            fade_out(&old, move || crumbs.remove(&gone));
        }
        for (at, crumb) in new.iter().enumerate().skip(same) {
            let button = self.crumb(crumb, at > 0);
            self.crumbs.append(&button);
            fade_in(&button);
        }
        self.shown.replace(new);
        self.mark();
        let side = self.scrolled.hadjustment();
        fade::after(u64::from(fade::OUT) + 30, move || side.set_value(side.upper() - side.page_size()));
    }

    fn mark(&self) {
        let last = self.shown.borrow().len();
        let mut child = self.crumbs.first_child();
        let mut at = 0;
        while let Some(now) = child {
            child = now.next_sibling();
            if now.has_css_class("going") {
                continue;
            }
            at += 1;
            if at == last { now.add_css_class("current") } else { now.remove_css_class("current") }
        }
    }

    fn crumb(&self, crumb: &Crumb, slash: bool) -> gtk::Box {
        let both = gtk::Box::builder().css_classes(["crumb"]).build();
        if slash {
            both.append(&gtk::Label::builder().label("/").css_classes(["slash"]).build());
        }
        let face = gtk::Box::builder().spacing(6).build();
        if let Some(icon) = crumb.icon {
            face.append(&gtk::Image::from_icon_name(icon));
        }
        let name = gtk::Label::builder().label(&crumb.title);
        let long = crumb.title.chars().count() > LONG as usize;
        let name = if long {
            name.ellipsize(gtk::pango::EllipsizeMode::Middle).width_chars(LONG).max_width_chars(LONG)
        } else {
            name
        };
        face.append(&name.build());
        let button = gtk::Button::builder().child(&face).css_classes(["flat"]).build();
        button.update_property(&[gtk::accessible::Property::Label(&crumb.title)]);
        button.set_cursor_from_name(Some("default"));
        let (go, ask, place) = (self.go.clone(), self.ask.clone(), crumb.place.clone());
        button.connect_clicked(glib::clone!(
            #[weak]
            both,
            move |_| if both.has_css_class("current") { ask() } else { go(place.clone(), false) }
        ));
        let middle = gtk::GestureClick::builder().button(gdk::BUTTON_MIDDLE).build();
        let (go, place) = (self.go.clone(), crumb.place.clone());
        middle.connect_pressed(move |_, _, _, _| go(place.clone(), true));
        button.add_controller(middle);
        let (weak, place, go) = (button.downgrade(), crumb.place.clone(), self.go.clone());
        let find = move |_, _| (weak.upgrade().and_upcast(), Some(place.clone()));
        button.add_controller(drag::target(find, move |place| go(place, false)));
        both.append(&button);
        both
    }
}

pub struct Address {
    pub root: gtk::Box,
    pub entry: gtk::Entry,
}

fn finish(text: &str, base: &gio::File) -> Option<String> {
    let (head, tail) = text.rsplit_once('/').map_or(("", text), |(head, tail)| (head, tail));
    let folder = match head {
        "" if text.starts_with('/') => gio::File::for_path("/"),
        head => Place::parse(head, base, &glib::home_dir()).file()?.clone(),
    };
    let inside = folder.enumerate_children(
        "standard::name,standard::type",
        gio::FileQueryInfoFlags::NONE,
        gio::Cancellable::NONE,
    );
    let names = inside.ok()?.map_while(Result::ok).filter(|info| info.file_type() == gio::FileType::Directory);
    let names = names.map(|info| info.name().to_string_lossy().into_owned());
    let mut names: Vec<String> =
        names.filter(|name| name.starts_with(tail) && (!name.starts_with('.') || tail.starts_with('.'))).collect();
    names.sort();
    let first = names.first()?.clone();
    let shared = names.iter().fold(first.clone(), |shared, name| {
        shared.chars().zip(name.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a).collect()
    });
    let end = if names.len() == 1 { format!("{first}/") } else { shared };
    (end.len() > tail.len()).then(|| end[tail.len()..].to_owned())
}

impl Address {
    pub fn new(
        base: impl Fn() -> gio::File + 'static,
        go: impl Fn(Place) + 'static,
        close: impl Fn() + 'static,
        left: impl Fn() + 'static,
    ) -> Self {
        let entry = gtk::Entry::builder().hexpand(true).build();
        entry.set_input_purpose(gtk::InputPurpose::Url);
        let stop = gtk::Button::builder().icon_name("window-close-symbolic").tooltip_text(say!("Cancel")).build();
        let root = gtk::Box::builder().css_classes(["linked"]).hexpand(true).valign(gtk::Align::Center).build();
        root.append(&entry);
        root.append(&stop);
        let (close, base) = (Rc::new(close), Rc::new(base));
        let shut = close.clone();
        stop.connect_clicked(move |_| shut());
        let from = base.clone();
        entry.connect_activate(move |entry| {
            if !entry.text().trim().is_empty() {
                go(Place::parse(&entry.text(), &from(), &glib::home_dir()));
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak]
            entry,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, held| {
                if key == gdk::Key::Escape {
                    close();
                    return glib::Propagation::Stop;
                }
                if key != gdk::Key::Tab || !held.is_empty() {
                    return glib::Propagation::Proceed;
                }
                let end = i32::from(entry.text_length());
                entry.set_position(end);
                if let Some(more) = finish(&entry.text(), &base()) {
                    let mut at = end;
                    entry.insert_text(&more, &mut at);
                }
                entry.set_position(-1);
                glib::Propagation::Stop
            }
        ));
        entry.add_controller(keys);
        let focus = gtk::EventControllerFocus::new();
        let left = Rc::new(left);
        focus.connect_leave(move |_| {
            let left = left.clone();
            glib::idle_add_local_once(move || left());
        });
        entry.add_controller(focus);
        Self { root, entry }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scratch::Scratch;

    #[test]
    fn tab_completes_folder_names() {
        let scratch = Scratch::new();
        for name in ["Projects", "Proton", "Music", ".hidden"] {
            scratch.folder(name);
        }
        scratch.write("Movie.mkv", "x");
        let at = |text: &str| finish(&format!("{}/{text}", scratch.0.display()), &gio::File::for_path("/"));
        assert_eq!(at("Mu").as_deref(), Some("sic/"));
        assert_eq!(at("P").as_deref(), Some("ro"));
        assert_eq!(at("Mo"), None);
        assert_eq!(at(".h").as_deref(), Some("idden/"));
        assert_eq!(finish("Proj", &scratch.gio("")).as_deref(), Some("ects/"));
    }
}
