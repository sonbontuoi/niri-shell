use crate::pill::{Pill, Spot};
use adw::{prelude::*, subclass::prelude::*};
use gtk::{gdk, glib, graphene, gsk};
use std::cell::{Cell, RefCell};

const SLIDE: u32 = 240;
const FADE: u32 = 190;
const MAKE_WAY: u32 = 80;
const STRENGTH: f32 = 0.07;
const TILTS: &str = "tilts";
const LEAVING: &str = "tilting-out";
const CELL: &str = "cell";
const LOUD: [&str; 3] = ["suggested-action", "destructive-action", "opaque"];

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Window {
        pub pill: Cell<Pill>,
        pub over: glib::WeakRef<gtk::Widget>,
        pub pointer: Cell<Option<(f64, f64)>>,
        pub share: Cell<f32>,
        pub seen: Cell<f32>,
        pub motions: RefCell<Option<[adw::TimedAnimation; 2]>>,
        pub looking: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Window {
        const NAME: &'static str = "NiriShellWindow";
        type Type = super::Window;
        type ParentType = adw::ApplicationWindow;
    }

    impl ObjectImpl for Window {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().follow_pointer();
        }
    }

    impl WidgetImpl for Window {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.parent_snapshot(snapshot);
            self.obj().paint(snapshot);
        }
    }

    impl WindowImpl for Window {}
    impl ApplicationWindowImpl for Window {}
    impl AdwApplicationWindowImpl for Window {}
}

glib::wrapper! {
    pub struct Window(ObjectSubclass<imp::Window>)
        @extends adw::ApplicationWindow, gtk::ApplicationWindow, gtk::Window, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager,
            gtk::gio::ActionGroup, gtk::gio::ActionMap;
}

impl Window {
    pub fn new(app: &adw::Application, title: &str, (width, height): (i32, i32)) -> Self {
        let window: Self = glib::Object::builder()
            .property("application", app)
            .property("title", title)
            .property("default-width", width)
            .property("default-height", height)
            .build();
        window.add_css_class("glow");
        window
    }

    fn follow_pointer(&self) {
        let [slide, fade] = [(SLIDE, true), (FADE, false)].map(|(time, slides)| {
            let window = self.downgrade();
            let target = adw::CallbackAnimationTarget::new(move |value| {
                let Some(window) = window.upgrade() else { return };
                let inner = window.imp();
                if slides { &inner.share } else { &inner.seen }.set(value as f32);
                window.queue_draw();
            });
            let motion = adw::TimedAnimation::new(self, 0.0, 1.0, time, target);
            motion.set_easing(adw::Easing::EaseOutQuad);
            motion
        });
        self.imp().motions.replace(Some([slide, fade]));

        let pointer = gtk::EventControllerMotion::new();
        pointer.set_propagation_phase(gtk::PropagationPhase::Capture);
        let window = self.downgrade();
        let look = move |at| {
            let Some(window) = window.upgrade() else { return };
            window.imp().pointer.set(at);
            window.look();
        };
        let left = look.clone();
        let moved = look.clone();
        pointer.connect_enter(move |_, x, y| look(Some((x, y))));
        pointer.connect_motion(move |_, x, y| moved(Some((x, y))));
        pointer.connect_leave(move |_| left(None));
        self.add_controller(pointer);
        self.connect_visible_dialog_notify(|window| {
            if let Some(dialog) = window.visible_dialog().filter(|dialog| !dialog.has_css_class(TILTS)) {
                dialog.add_css_class(TILTS);
                dialog.connect_closed(|dialog| dialog.add_css_class(LEAVING));
            }
            window.fade(0.0, MAKE_WAY);
            window.look_again();
        });
    }

    fn look(&self) {
        let inner = self.imp();
        let under = inner.pointer.get().and_then(|(x, y)| self.pick(x, y, gtk::PickFlags::DEFAULT));
        let found = under.and_then(|widget| self.button_of(widget));
        let old = inner.over.upgrade();
        let lit = self.fading_to() > 0.0;
        let Some((widget, spot)) = found else {
            return if lit {
                self.fade(0.0, FADE)
            };
        };
        if lit && old.as_ref() == Some(&widget) {
            return;
        }
        let mut pill = inner.pill.get();
        if inner.seen.get() == 0.0 {
            pill.appear(spot);
        } else {
            pill.leave_for(spot);
        }
        inner.pill.set(pill);
        inner.over.set(Some(&widget));
        inner.share.set(0.0);
        if let Some([slide, _]) = &*inner.motions.borrow() {
            slide.reset();
            slide.play();
        }
        if !lit {
            self.fade(1.0, FADE);
        }
    }

    fn fading_to(&self) -> f64 {
        let motions = self.imp().motions.borrow();
        motions.as_ref().filter(|[_, fade]| fade.state() != adw::AnimationState::Idle).map_or(0.0, |m| m[1].value_to())
    }

    fn fade(&self, to: f64, time: u32) {
        let seen = self.imp().seen.get();
        if let Some([_, fade]) = &*self.imp().motions.borrow() {
            fade.reset();
            fade.set_value_from(seen.into());
            fade.set_value_to(to);
            fade.set_duration(time);
            fade.play();
        }
    }

    fn button_of(&self, under: gtk::Widget) -> Option<(gtk::Widget, Spot)> {
        let mut widget = Some(under);
        while let Some(here) = widget {
            if here.downcast_ref::<gtk::Window>().is_some() {
                return None;
            }
            if answers(&here) {
                let spot = self.spot(&here)?;
                return Some((here, spot));
            }
            widget = here.parent();
        }
        None
    }

    fn spot(&self, widget: &gtk::Widget) -> Option<Spot> {
        let mut place = widget.compute_bounds(self)?;
        if is_table_row(widget) {
            place = widget.first_child()?.compute_bounds(self)?.union(&widget.last_child()?.compute_bounds(self)?);
        }
        let (inset, round) = shape(widget, place.height());
        let (w, h) = (place.width() - inset * 2.0, place.height() - inset * 2.0);
        Some(Spot { x: place.x() + inset, y: place.y() + inset, w, h, round })
    }

    fn paint(&self, snapshot: &gtk::Snapshot) {
        let inner = self.imp();
        let seen = inner.seen.get();
        if seen <= 0.0 {
            return;
        }
        let widget = inner.over.upgrade().filter(gtk::Widget::is_mapped);
        let mut pill = inner.pill.get();
        let target = widget.as_ref().and_then(|widget| self.spot(widget));
        if inner.share.get() >= 1.0 && target.is_none_or(|target| pill.has_moved(target)) {
            self.look_again();
        }
        let at = target.map_or(pill.at(), |target| pill.settle(target, inner.share.get()));
        inner.pill.set(pill);

        let room = widget.and_then(|widget| widget.ancestor(gtk::ScrolledWindow::static_type()));
        let room = room.and_then(|scrolled| scrolled.compute_bounds(self));
        let room = room.unwrap_or_else(|| graphene::Rect::new(0.0, 0.0, self.width() as f32, self.height() as f32));
        let place = graphene::Rect::new(at.x, at.y, at.w, at.h);
        let ink = self.color();
        let color = gdk::RGBA::new(ink.red(), ink.green(), ink.blue(), STRENGTH * seen);
        snapshot.push_clip(&room);
        snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(place, at.round));
        snapshot.append_color(&color, &place);
        snapshot.pop();
        snapshot.pop();
    }

    fn look_again(&self) {
        if self.imp().looking.replace(true) {
            return;
        }
        let window = self.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(window) = window.upgrade() {
                window.imp().looking.set(false);
                window.look();
            }
        });
    }
}

fn is_table_row(widget: &gtk::Widget) -> bool {
    widget.css_name() == "row" && widget.parent().is_some_and(|parent| parent.css_name() == "listview")
}

fn answers(widget: &gtk::Widget) -> bool {
    if !widget.is_sensitive() {
        return false;
    }
    if let Some(row) = widget.downcast_ref::<gtk::ListBoxRow>() {
        return row.is_activatable();
    }
    if widget.is::<gtk::FlowBoxChild>() || widget.has_css_class(CELL) || is_table_row(widget) {
        return true;
    }
    let quiet = !LOUD.iter().any(|class| widget.has_css_class(class));
    let bare = || widget.has_css_class("flat") || widget.ancestor(adw::HeaderBar::static_type()).is_some();
    (widget.is::<gtk::Button>()) && quiet && bare()
}

fn shape(widget: &gtk::Widget, height: f32) -> (f32, f32) {
    let round = ["circular", "pill"].iter().any(|class| widget.has_css_class(class));
    let sits_in_card = || widget.parent().is_some_and(|list| list.has_css_class("boxed-list"));
    match () {
        () if round => (0.0, height / 2.0),
        () if widget.is::<gtk::FlowBoxChild>() => (0.0, 16.0),
        () if widget.has_css_class(CELL) => (0.0, 12.0),
        () if widget.is::<gtk::ListBoxRow>() && sits_in_card() => (4.0, 9.0),
        () => (0.0, 9.0),
    }
}
