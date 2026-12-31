use crate::{frame::PAGE, places};
use adw::prelude::*;
use gtk::glib;
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

const BEAT: Duration = Duration::from_millis(2);
const STAY: Duration = Duration::from_millis(700);
const LATE: f32 = 14.0;

#[derive(Default)]
struct Beat {
    last: Cell<Option<Instant>>,
    worst: Cell<f32>,
    late: Cell<u32>,
}

impl Beat {
    fn tick(&self) {
        let gap = self.last.replace(Some(Instant::now())).map_or(0.0, |last| last.elapsed().as_secs_f32() * 1000.0);
        self.worst.set(self.worst.get().max(gap));
        self.late.set(self.late.get() + u32::from(gap > LATE));
    }
}

pub fn walk(app: &adw::Application) {
    let (app, beat) = (app.clone(), Rc::new(Beat::default()));
    let pulse = beat.clone();
    glib::timeout_add_local_full(BEAT, glib::Priority::HIGH, move || {
        pulse.tick();
        glib::ControlFlow::Continue
    });
    glib::spawn_future_local(async move {
        glib::timeout_future(2 * STAY).await;
        for turn in 1..=2 {
            for (_, place) in places::all() {
                (beat.worst.take(), beat.late.take());
                app.activate_action(PAGE, Some(&place.id.to_variant()));
                glib::timeout_future(STAY).await;
                println!("lần {turn} {} khựng {:.0} ms, {} nhịp trễ", place.id, beat.worst.get(), beat.late.get());
            }
        }
        println!("hết");
    });
}
