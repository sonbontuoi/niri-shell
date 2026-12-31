use adw::prelude::*;
use gtk::glib;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub const IN: u32 = 160;
pub const OUT: u32 = 90;
const GONE: &str = "gone";

pub fn fade_in(widget: &impl IsA<gtk::Widget>) {
    animate(widget.upcast_ref(), 0.0, 1.0, IN, || {});
}

pub fn fade_out(widget: &impl IsA<gtk::Widget>, done: impl Fn() + 'static) {
    animate(widget.upcast_ref(), widget.as_ref().opacity(), 0.0, OUT, done);
}

fn animate(widget: &gtk::Widget, from: f64, to: f64, time: u32, done: impl Fn() + 'static) {
    widget.set_opacity(from);
    let target = adw::PropertyAnimationTarget::new(widget, "opacity");
    let animation = adw::TimedAnimation::new(widget, from, to, time, target);
    animation.connect_done(move |_| done());
    animation.play();
}

pub fn hide(widget: &impl IsA<gtk::Widget>) {
    widget.as_ref().add_css_class(GONE);
    widget.as_ref().set_visible(false);
}

pub fn reveal(widget: &impl IsA<gtk::Widget>, on: bool) {
    let widget = widget.as_ref().clone();
    if widget.has_css_class(GONE) != on {
        return;
    }
    if on {
        widget.remove_css_class(GONE);
        widget.set_visible(true);
        fade_in(&widget);
    } else {
        widget.add_css_class(GONE);
        let leaving = widget.clone();
        fade_out(&widget, move || leaving.set_visible(!leaving.has_css_class(GONE)));
    }
}

pub fn dots() -> gtk::Box {
    let look = gtk::Box::builder().spacing(6).halign(gtk::Align::Center).valign(gtk::Align::Center);
    let dots = look.css_classes(["dim-label", "dots"]).build();
    for _ in 0..3 {
        dots.append(&gtk::Box::builder().css_classes(["hop"]).build());
    }
    dots
}

type Change = Box<dyn FnOnce()>;
type Shown = Rc<dyn Fn(bool)>;

#[derive(Clone)]
pub struct Stage {
    pub stack: gtk::Stack,
    next: Rc<RefCell<Option<gtk::Widget>>>,
    changes: Rc<RefCell<Vec<Change>>>,
    busy: Rc<Cell<bool>>,
    held: Rc<Cell<bool>>,
    shown: Rc<RefCell<Option<Shown>>>,
}

impl Stage {
    pub fn new() -> Self {
        let stack = gtk::Stack::builder().vexpand(true).hexpand(true).build();
        Self {
            stack,
            next: Rc::default(),
            changes: Rc::default(),
            busy: Rc::default(),
            held: Rc::default(),
            shown: Rc::default(),
        }
    }

    pub fn add(&self, child: &impl IsA<gtk::Widget>) {
        self.stack.add_child(child);
    }

    pub fn on_shown(&self, shown: impl Fn(bool) + 'static) {
        self.shown.replace(Some(Rc::new(shown)));
    }

    pub fn show(&self, child: &impl IsA<gtk::Widget>) {
        let child = child.as_ref();
        if self.busy.get() || self.stack.visible_child().as_ref() != Some(child) {
            self.next.replace(Some(child.clone()));
            self.start();
        }
    }

    pub fn swap(&self, change: impl FnOnce() + 'static) {
        self.changes.borrow_mut().push(Box::new(change));
        self.start();
    }

    fn start(&self) {
        if self.busy.replace(true) {
            return;
        }
        let focus = self.stack.root().and_then(|root| root.focus());
        self.held.set(self.stack.is_mapped() && focus.is_none_or(|focus| focus.is_ancestor(&self.stack)));
        match self.stack.visible_child().filter(|_| self.stack.is_mapped()) {
            Some(old) => {
                let stage = self.clone();
                fade_out(&old, move || stage.settle());
            }
            None => self.settle(),
        }
    }

    fn settle(&self) {
        if !self.busy.get() {
            return;
        }
        loop {
            let changes = self.changes.take();
            if changes.is_empty() {
                break;
            }
            changes.into_iter().for_each(|change| change());
        }
        if let Some(next) = self.next.take() {
            self.stack.set_visible_child(&next);
        }
        self.busy.set(false);
        if let Some(now) = self.stack.visible_child() {
            fade_in(&now);
        }
        let shown = self.shown.borrow().clone();
        shown.iter().for_each(|shown| shown(self.held.get()));
    }
}

pub fn after(time: u64, run: impl FnOnce() + 'static) -> glib::SourceId {
    glib::timeout_add_local_once(std::time::Duration::from_millis(time), run)
}
