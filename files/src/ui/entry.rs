use crate::core::facts::Facts;
use gtk::{gdk, gio, glib, prelude::*, subclass::prelude::*};
use std::cell::{Cell, Ref, RefCell};

mod imp {
    use super::*;
    use std::sync::OnceLock;

    #[derive(Default)]
    pub struct Entry {
        pub facts: RefCell<Option<Facts>>,
        pub picture: RefCell<Option<(gdk::Texture, i32)>>,
        pub shown: Cell<u32>,
        pub fresh: Cell<bool>,
        pub leaving: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Entry {
        const NAME: &'static str = "NsfEntry";
        type Type = super::Entry;
    }

    impl ObjectImpl for Entry {
        fn signals() -> &'static [glib::subclass::Signal] {
            static SIGNALS: OnceLock<Vec<glib::subclass::Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| vec![glib::subclass::Signal::builder("touched").build()])
        }
    }
}

glib::wrapper! {
    pub struct Entry(ObjectSubclass<imp::Entry>);
}

impl Entry {
    pub fn new(facts: Facts) -> Self {
        let entry: Self = glib::Object::new();
        entry.imp().facts.replace(Some(facts));
        entry
    }

    pub fn facts(&self) -> Ref<'_, Facts> {
        Ref::map(self.imp().facts.borrow(), |facts| facts.as_ref().expect("an entry always has its facts"))
    }

    pub fn change(&self, change: impl FnOnce(&mut Facts)) {
        self.imp().facts.borrow_mut().as_mut().map(change);
        self.touch();
    }

    pub fn file(&self) -> gio::File {
        self.facts().file.clone()
    }

    pub fn uri(&self) -> String {
        self.facts().file.uri().into()
    }

    pub fn touch(&self) {
        self.emit_by_name::<()>("touched", &[]);
    }

    pub fn on_touch(&self, run: impl Fn(&Self) + 'static) -> glib::SignalHandlerId {
        self.connect_local("touched", false, move |values| {
            if let Some(entry) = values.first().and_then(|value| value.get::<Self>().ok()) {
                run(&entry);
            }
            None
        })
    }

    pub fn picture(&self) -> Option<gdk::Texture> {
        self.imp().picture.borrow().as_ref().map(|(texture, _)| texture.clone())
    }

    pub fn picture_size(&self) -> i32 {
        self.imp().picture.borrow().as_ref().map_or(0, |(_, size)| *size)
    }

    pub fn set_picture(&self, picture: Option<(gdk::Texture, i32)>) {
        self.imp().picture.replace(picture);
        self.touch();
    }

    pub fn forget_picture(&self) {
        self.imp().picture.take();
    }

    pub fn shown(&self) -> &Cell<u32> {
        &self.imp().shown
    }

    pub fn fresh(&self) -> &Cell<bool> {
        &self.imp().fresh
    }

    pub fn leaving(&self) -> &Cell<bool> {
        &self.imp().leaving
    }

    pub fn icon(&self) -> gio::Icon {
        let facts = self.facts();
        let names: Vec<&str> = facts.icons.iter().map(String::as_str).collect();
        let usual = if facts.folder { "folder" } else { "text-x-generic" };
        if names.is_empty() { gio::ThemedIcon::new(usual) } else { gio::ThemedIcon::from_names(&names) }.upcast()
    }
}
