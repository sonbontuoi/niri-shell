use crate::ear::Ear;
use adw::prelude::*;
use gtk::{cairo, glib};
use niri_shell::system::{
    Words,
    level::{Trail, loudness, peak},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const BAR: f64 = 4.0;
const STEP: f64 = 8.0;
const DELAY: f64 = 0.06;
const RIPPLE: f64 = 0.016;

pub struct Meter {
    pub area: gtk::DrawingArea,
    trail: RefCell<Trail>,
    gain: Cell<f32>,
    words: RefCell<Option<Words>>,
    ear: RefCell<Option<Ear>>,
    moving: Cell<bool>,
}

fn now() -> f64 {
    glib::monotonic_time() as f64 / 1e6
}

impl Meter {
    pub fn new(label: &str) -> Rc<Self> {
        let area = gtk::DrawingArea::builder().content_height(36).hexpand(true).build();
        area.update_property(&[gtk::accessible::Property::Label(label)]);
        let meter = Rc::new(Self {
            area: area.clone(),
            trail: RefCell::default(),
            gain: Cell::new(1.0),
            words: RefCell::default(),
            ear: RefCell::default(),
            moving: Cell::default(),
        });
        let drawn = Rc::downgrade(&meter);
        area.set_draw_func(move |_, cairo, width, height| {
            if let Some(meter) = drawn.upgrade() {
                meter.draw(cairo, width.into(), height.into());
            }
        });
        let shown = meter.clone();
        area.connect_map(move |_| shown.listen());
        let hidden = meter.clone();
        area.connect_unmap(move |_| drop(hidden.ear.take()));
        meter
    }

    pub fn follow(self: &Rc<Self>, words: Option<Words>, gain: f32) {
        self.gain.set(gain);
        if *self.words.borrow() == words {
            return;
        }
        self.words.replace(words);
        if self.area.is_mapped() {
            self.listen();
        }
    }

    fn listen(self: &Rc<Self>) {
        self.ear.take();
        let Some((ear, sound)) = self.words.borrow().as_ref().and_then(Ear::open) else { return };
        self.ear.replace(Some(ear));
        let meter = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Ok(bytes) = sound.read_bytes_future(1024, glib::Priority::DEFAULT).await {
                let Some(meter) = meter.upgrade().filter(|_| !bytes.is_empty()) else { break };
                meter.heard(&bytes);
            }
        });
    }

    fn heard(self: &Rc<Self>, bytes: &[u8]) {
        let level = loudness(peak(bytes) * self.gain.get());
        self.trail.borrow_mut().push(now(), level);
        if level == 0.0 || self.moving.replace(true) {
            return;
        }
        let meter = Rc::downgrade(self);
        self.area.add_tick_callback(move |area, _| {
            let Some(meter) = meter.upgrade() else { return glib::ControlFlow::Break };
            area.queue_draw();
            let quiet = !area.is_mapped() || meter.trail.borrow().is_quiet(now());
            meter.moving.set(!quiet);
            if quiet { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
        });
    }

    fn draw(&self, cairo: &cairo::Context, width: f64, height: f64) {
        let color = adw::StyleManager::default().accent_color_rgba();
        let each_side = ((width - BAR) / 2.0 / STEP).floor().max(0.0);
        let (trail, start) = (self.trail.borrow(), now() - DELAY);
        cairo.set_line_width(BAR);
        cairo.set_line_cap(cairo::LineCap::Round);
        for bar in -(each_side as i32)..=each_side as i32 {
            let far = f64::from(bar.abs());
            let calm = 1.0 - (far / (each_side + 1.0)).powi(2);
            let level = f64::from(trail.at(start - far * RIPPLE)) * calm;
            let (x, half) = (width / 2.0 + f64::from(bar) * STEP, level * (height - BAR) / 2.0);
            let strength = f64::from(color.alpha()) * (0.25 + 0.75 * level.sqrt());
            cairo.set_source_rgba(color.red().into(), color.green().into(), color.blue().into(), strength);
            cairo.move_to(x, height / 2.0 - half);
            cairo.line_to(x, height / 2.0 + half + 0.01);
            let _ = cairo.stroke();
        }
    }
}
