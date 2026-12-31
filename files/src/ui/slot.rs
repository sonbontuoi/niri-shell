use super::entry::Entry;
use gtk::{glib, prelude::*, subclass::prelude::*};
use std::cell::{OnceCell, RefCell};

type Draw = Box<dyn Fn(Option<&Entry>)>;

mod imp {
    use super::*;
    use adw::subclass::prelude::*;

    #[derive(Default)]
    pub struct Slot {
        pub entry: RefCell<Option<(Entry, glib::SignalHandlerId)>>,
        pub item: glib::WeakRef<gtk::ListItem>,
        pub draw: OnceCell<Draw>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Slot {
        const NAME: &'static str = "NsfSlot";
        type Type = super::Slot;
        type ParentType = adw::Bin;
    }

    impl ObjectImpl for Slot {}
    impl WidgetImpl for Slot {}
    impl BinImpl for Slot {}
}

glib::wrapper! {
    pub struct Slot(ObjectSubclass<imp::Slot>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Slot {
    pub fn new(child: &impl IsA<gtk::Widget>, draw: impl Fn(Option<&Entry>) + 'static) -> Self {
        use adw::prelude::BinExt;
        let slot: Self = glib::Object::new();
        slot.set_child(Some(child));
        let _ = slot.imp().draw.set(Box::new(draw));
        slot
    }

    pub fn show(&self, entry: Option<Entry>) {
        if let Some((old, handler)) = self.imp().entry.take() {
            old.disconnect(handler);
            old.shown().set(old.shown().get().saturating_sub(1));
            self.redraw(None);
        }
        let Some(entry) = entry else { return };
        entry.shown().set(entry.shown().get() + 1);
        let slot = self.downgrade();
        let handler = entry.on_touch(move |entry| {
            if let Some(slot) = slot.upgrade() {
                slot.redraw(Some(entry));
            }
        });
        self.redraw(Some(&entry));
        self.imp().entry.replace(Some((entry, handler)));
    }

    fn redraw(&self, entry: Option<&Entry>) {
        if let Some(draw) = self.imp().draw.get() {
            draw(entry);
        }
    }

    pub fn entry(&self) -> Option<Entry> {
        self.imp().entry.borrow().as_ref().map(|(entry, _)| entry.clone())
    }

    pub fn position(&self) -> Option<u32> {
        self.imp().item.upgrade().map(|item| item.position()).filter(|at| *at != gtk::INVALID_LIST_POSITION)
    }

    pub fn take_focus(&self) {
        let above = std::iter::successors(self.parent(), |widget| widget.parent());
        if let Some(item) = above.take(3).find(|widget| matches!(widget.css_name().as_str(), "child" | "row")) {
            item.grab_focus();
        }
    }

    pub fn holds(view: &gtk::Widget, x: f64, y: f64) -> bool {
        let mut widget = view.pick(x, y, gtk::PickFlags::DEFAULT);
        while let Some(now) = widget.filter(|now| now != view) {
            widget = now.parent();
            if widget.as_ref().is_some_and(|above| above.is::<Self>()) {
                return true;
            }
        }
        false
    }

    pub fn at(view: &gtk::Widget, x: f64, y: f64) -> Option<Self> {
        let mut widget = view.pick(x, y, gtk::PickFlags::DEFAULT);
        while let Some(now) = widget.filter(|now| now != view) {
            if let Some(slot) = now.downcast_ref::<Self>() {
                return Some(slot.clone());
            }
            if let Some(slot) = first_inside(&now, 3) {
                return Some(slot);
            }
            widget = now.parent();
        }
        None
    }
}

fn first_inside(widget: &gtk::Widget, depth: u32) -> Option<Slot> {
    if matches!(widget.css_name().as_str(), "listview" | "gridview" | "columnview" | "header" | "viewport")
        || depth == 0
    {
        return None;
    }
    let child = widget.first_child()?;
    child.downcast::<Slot>().or_else(|child| first_inside(&child, depth - 1).ok_or(child)).ok()
}

pub fn factory(make: impl Fn() -> Slot + 'static) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let slot = make();
        slot.imp().item.set(Some(item));
        item.set_child(Some(&slot));
    });
    let child =
        |item: &glib::Object| item.downcast_ref::<gtk::ListItem>().and_then(|item| item.child()).and_downcast::<Slot>();
    factory.connect_bind(move |_, item| {
        let Some(list_item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let entry = list_item.item().and_downcast::<Entry>();
        if let Some(entry) = &entry {
            list_item.set_accessible_label(&entry.facts().name);
        }
        if let Some(slot) = child(item) {
            slot.show(entry);
        }
    });
    factory.connect_unbind(move |_, item| {
        if let Some(slot) = child(item) {
            slot.show(None);
        }
    });
    factory
}
