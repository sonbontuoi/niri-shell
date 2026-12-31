use adw::prelude::*;
use std::{cell::RefCell, rc::Rc, time::Duration};

const IN: u32 = 130;
const OUT: u32 = 60;
pub const SWITCH: Duration = Duration::from_millis((IN + OUT) as u64);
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

#[derive(Clone)]
pub struct Stage {
    pub stack: gtk::Stack,
    next: Rc<RefCell<Option<gtk::Widget>>>,
    keeps: bool,
}

impl Stage {
    pub fn replacing() -> Self {
        Self::new(false)
    }

    pub fn keeping() -> Self {
        Self::new(true)
    }

    fn new(keeps: bool) -> Self {
        Self { stack: gtk::Stack::builder().vhomogeneous(keeps).build(), next: Rc::default(), keeps }
    }

    pub fn show(&self, child: &impl IsA<gtk::Widget>) {
        let child = child.as_ref();
        if child.parent().is_none() {
            self.stack.add_child(child);
        }
        let waiting = self.next.replace(Some(child.clone())).is_some();
        let old = self.stack.visible_child().filter(|old| old != child);
        match old {
            _ if waiting => {}
            Some(old) => {
                let stage = self.clone();
                fade_out(&old, move || stage.settle());
            }
            None => drop(self.next.take()),
        }
    }

    fn settle(&self) {
        let Some(next) = self.next.take() else { return };
        self.stack.set_visible_child(&next);
        fade_in(&next);
        let mut child = self.stack.first_child().filter(|_| !self.keeps);
        while let Some(widget) = child {
            child = widget.next_sibling();
            if widget != next {
                self.stack.remove(&widget);
            }
        }
    }
}
