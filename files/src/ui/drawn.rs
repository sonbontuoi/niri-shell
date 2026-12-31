use gtk::{gdk, glib, gsk, prelude::*, subclass::prelude::*};
use std::cell::OnceCell;

pub const FIND_HERE: &str = "M 3 1 C 1.35 1 0 2.35 0 4 L 0 12 C 0 13.65 1.35 15 3 15 L 6.6 15 L 6.6 13 L 3 13 C 2.45 13 2 12.55 2 12 L 2 7 L 14 7 L 14 7.6 C 14.8 8.1 15.45 8.75 16 9.5 L 16 6 C 16 4.35 14.65 3 13 3 L 8.4 3 L 6.7 1.3 C 6.5 1.1 6.25 1 6 1 Z M 10.75 7.75 C 8.7 7.75 7.25 9.3 7.25 11.25 C 7.25 13.2 8.7 14.75 10.75 14.75 C 11.35 14.75 11.9 14.6 12.4 14.35 L 14.05 16 L 15.5 14.55 L 13.85 12.9 C 14.1 12.4 14.25 11.85 14.25 11.25 C 14.25 9.3 12.7 7.75 10.75 7.75 Z M 10.75 9.55 C 11.75 9.55 12.45 10.3 12.45 11.25 C 12.45 12.2 11.75 12.95 10.75 12.95 C 9.75 12.95 9.05 12.2 9.05 11.25 C 9.05 10.3 9.75 9.55 10.75 9.55 Z";
pub const NETWORK: &str = "M 4 1 L 12 1 C 13.1 1 14 1.9 14 3 L 14 5.5 C 14 7.4 12.4 9 10.5 9 L 9 9 L 9 10.4 C 9.7 10.7 10.3 11.3 10.6 12 L 15 12 L 15 14 L 10.6 14 C 10.2 15.2 9.2 16 8 16 C 6.8 16 5.8 15.2 5.4 14 L 1 14 L 1 12 L 5.4 12 C 5.7 11.3 6.3 10.7 7 10.4 L 7 9 L 5.5 9 C 3.6 9 2 7.4 2 5.5 L 2 3 C 2 1.9 2.9 1 4 1 Z M 4 3 L 4 5.5 C 4 6.3 4.7 7 5.5 7 L 10.5 7 C 11.3 7 12 6.3 12 5.5 L 12 3 Z M 8 12 C 7.4 12 7 12.4 7 13 C 7 13.6 7.4 14 8 14 C 8.6 14 9 13.6 9 13 C 9 12.4 8.6 12 8 12 Z";
pub const FILTER: &str = "M 1 2 L 15 2 L 15 4 L 1 4 Z M 3 7 L 13 7 L 13 9 L 3 9 Z M 6 12 L 10 12 L 10 14 L 6 14 Z";
pub const LINK: &str = "M 6 2 L 14 2 L 14 10 L 11.2 7.2 C 8 9 5.5 11 4 14.5 C 1.5 10 4.5 6.5 8.4 4.4 Z";
pub const AWAY: &str = "M 9 1 L 15 1 L 15 7 L 12.9 4.9 L 7.7 10.1 L 5.9 8.3 L 11.1 3.1 Z M 3 3 L 7 3 L 7 5 L 3 5 L 3 13 L 11 13 L 11 9 L 13 9 L 13 13 C 13 14.1 12.1 15 11 15 L 3 15 C 1.9 15 1 14.1 1 13 L 1 5 C 1 3.9 1.9 3 3 3 Z";

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Drawn {
        pub path: OnceCell<gsk::Path>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Drawn {
        const NAME: &'static str = "NsfDrawn";
        type Type = super::Drawn;
        type Interfaces = (gdk::Paintable, gtk::SymbolicPaintable);
    }

    impl ObjectImpl for Drawn {}

    impl PaintableImpl for Drawn {
        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            self.snapshot_symbolic(snapshot, width, height, &[gdk::RGBA::WHITE]);
        }

        fn intrinsic_width(&self) -> i32 {
            16
        }

        fn intrinsic_height(&self) -> i32 {
            16
        }
    }

    impl SymbolicPaintableImpl for Drawn {
        fn snapshot_symbolic(&self, snapshot: &gdk::Snapshot, width: f64, height: f64, colors: &[gdk::RGBA]) {
            let (Some(snapshot), Some(path)) = (snapshot.downcast_ref::<gtk::Snapshot>(), self.path.get()) else {
                return;
            };
            snapshot.save();
            snapshot.scale(width as f32 / 16.0, height as f32 / 16.0);
            snapshot.append_fill(path, gsk::FillRule::EvenOdd, colors.first().unwrap_or(&gdk::RGBA::WHITE));
            snapshot.restore();
        }
    }
}

glib::wrapper! {
    pub struct Drawn(ObjectSubclass<imp::Drawn>) @implements gdk::Paintable, gtk::SymbolicPaintable;
}

pub fn drawn(path: &str) -> gtk::Image {
    let drawn: Drawn = glib::Object::new();
    if let Ok(path) = gsk::Path::parse(path) {
        let _ = drawn.imp().path.set(path);
    }
    gtk::Image::from_paintable(Some(&drawn))
}
