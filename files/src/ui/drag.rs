use super::{entry::Entry, fade, jobs, slot::Slot, view::View};
use crate::{core::place::Place, work::Task};
use gtk::{gdk, gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const LINGER: u64 = 900;

pub type Spot = (Option<gtk::Widget>, Option<Place>);

fn all() -> gdk::DragAction {
    gdk::DragAction::COPY | gdk::DragAction::MOVE | gdk::DragAction::LINK
}

pub fn attach(view: &View, list: &gtk::Widget) {
    let find = {
        let (view, list) = (view.downgrade(), list.downgrade());
        move |x: f64, y: f64| -> Spot {
            let Some((view, list)) = view.upgrade().zip(list.upgrade()) else { return (None, None) };
            let slot = Slot::at(&list, x, y).filter(|slot| slot.entry().is_some_and(|entry| entry.facts().folder));
            let inside = slot.as_ref().and_then(Slot::entry).map(|entry| Place::Folder(entry.file()));
            let here = if view.searching().is_some() { None } else { Some(view.place()) };
            (slot.and_upcast(), if view.trash() { Some(Place::Trash) } else { inside.or(here) })
        }
    };
    let open = view.downgrade();
    let target = target(find, move |place| {
        if let Some(view) = open.upgrade() {
            view.go(place);
        }
    });
    list.add_controller(target);
}

pub fn liftable(view: &View, slot: Slot) -> Slot {
    if let Some(cell) = slot.first_child() {
        cell.add_controller(source(view));
    }
    slot
}

fn source(view: &View) -> gtk::DragSource {
    let source = gtk::DragSource::builder().actions(all()).build();
    source.connect_prepare(glib::clone!(
        #[weak]
        view,
        #[upgrade_or]
        None,
        move |source, _, _| {
            let slot = source.widget()?.parent().and_downcast::<Slot>()?;
            view.point_at(Some(&slot));
            let files: Vec<gio::File> = view.selected().iter().map(Entry::file).collect();
            let mut face = slot.first_child();
            while let Some(inner) =
                face.as_ref().filter(|face| !face.is::<gtk::Overlay>()).and_then(|face| face.first_child())
            {
                face = Some(inner);
            }
            if let Some(face) = face {
                let picture = gtk::WidgetPaintable::new(Some(&face)).current_image();
                source.set_icon(Some(&picture), face.width() / 2, face.height() / 2);
            }
            (!files.is_empty()).then(|| gdk::ContentProvider::for_value(&gdk::FileList::from_array(&files).to_value()))
        }
    ));
    source
}

fn disk(file: &gio::File) -> Option<glib::GString> {
    let info = file.query_info("id::filesystem", gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE);
    info.ok()?.attribute_string("id::filesystem")
}

fn fitting(files: &[gio::File], place: &Place, allowed: gdk::DragAction) -> gdk::DragAction {
    let Some(first) = files.first() else { return gdk::DragAction::empty() };
    let into = match place {
        Place::Trash => return allowed & gdk::DragAction::MOVE,
        Place::Folder(into) => into,
        _ => return gdk::DragAction::empty(),
    };
    let still = files.iter().all(|file| file.has_parent(Some(into)));
    let circular = files.iter().any(|file| file.equal(into) || into.has_prefix(file));
    if circular || (still && allowed.contains(gdk::DragAction::MOVE)) {
        return gdk::DragAction::empty();
    }
    let near = disk(first).is_some_and(|disk_id| Some(disk_id) == disk(into));
    let order = if near {
        [gdk::DragAction::MOVE, gdk::DragAction::COPY, gdk::DragAction::LINK]
    } else {
        [gdk::DragAction::COPY, gdk::DragAction::MOVE, gdk::DragAction::LINK]
    };
    order.into_iter().find(|action| allowed.contains(*action)).unwrap_or(gdk::DragAction::empty())
}

pub fn target(find: impl Fn(f64, f64) -> Spot + 'static, open: impl Fn(Place) + 'static) -> gtk::DropTarget {
    let target = gtk::DropTarget::new(gdk::FileList::static_type(), all());
    target.set_preload(true);
    let (find, open) = (Rc::new(find), Rc::new(open));
    let round = Rc::new(Cell::new(0u32));
    let light = {
        let round = round.clone();
        let hover: RefCell<Option<gtk::Widget>> = RefCell::default();
        Rc::new(move |slot: Option<gtk::Widget>, place: Option<Place>| {
            let old = hover.replace(slot.clone());
            if old == slot {
                return;
            }
            round.set(round.get() + 1);
            old.iter().for_each(|slot| slot.remove_css_class("drop"));
            let Some(slot) = slot else { return };
            slot.add_css_class("drop");
            let (round, open, mine) = (round.clone(), open.clone(), round.get());
            fade::after(LINGER, move || {
                if let Some(place) = place.filter(|_| round.get() == mine) {
                    open(place);
                }
            });
        })
    };
    let (look, glow) = (find.clone(), light.clone());
    let judge = Rc::new(move |target: &gtk::DropTarget, x: f64, y: f64| {
        let (slot, place) = look(x, y);
        let files = target.value_as::<gdk::FileList>().map(|list| list.files());
        let allowed = target.current_drop().map_or(all(), |drop| drop.actions());
        let action = match (&files, &place) {
            (Some(files), Some(place)) => fitting(files, place, allowed),
            (None, Some(_)) => gdk::DragAction::COPY,
            _ => gdk::DragAction::empty(),
        };
        let lit = !action.is_empty() && slot.is_some();
        glow(slot.filter(|_| lit), place.filter(|_| lit));
        action
    });
    let again = judge.clone();
    target.connect_enter(move |target, x, y| judge(target, x, y));
    target.connect_motion(move |target, x, y| again(target, x, y));
    let glow = light.clone();
    target.connect_leave(move |_| glow(None, None));
    target.connect_drop(move |target, value, x, y| {
        let (_, place) = find(x, y);
        light(None, None);
        let (Ok(list), Some(place)) = (value.get::<gdk::FileList>(), place) else { return false };
        let files = list.files();
        let allowed = target.current_drop().map_or(all(), |drop| drop.actions());
        let action = fitting(&files, &place, allowed);
        let task = match (&place, action) {
            (Place::Trash, gdk::DragAction::MOVE) => Task::Trash(files),
            (Place::Folder(into), gdk::DragAction::MOVE) => Task::Move { files, into: into.clone() },
            (Place::Folder(into), gdk::DragAction::COPY) => Task::Copy { files, into: into.clone() },
            (Place::Folder(into), gdk::DragAction::LINK) => Task::Link { files, into: into.clone() },
            _ => return false,
        };
        jobs::start(task);
        true
    });
    target
}
