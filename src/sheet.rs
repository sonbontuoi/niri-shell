use crate::{glass::Row, render::Painter};
use tiny_skia::PixmapMut;

pub trait Sheet {
    fn size(&self) -> (f32, f32);
    fn step(&mut self, dt: f32) -> bool;
    fn at_rest(&self) -> bool;
    fn close(&mut self);
    fn reopen(&mut self) {}
    fn is_gone(&self) -> bool;
    fn fit(&mut self, _width: f32) {}
    fn measure(&mut self, _painter: &Painter, _scale: f32) {}
    fn seen(&self) -> f32 {
        1.0
    }
    fn top(&self) -> Option<i32> {
        None
    }
    fn plates(&self) -> Option<Vec<Row>> {
        None
    }
    fn is_glass(&self) -> bool {
        true
    }
    fn takes_touch(&self) -> bool {
        false
    }
    fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32);
}

impl<S: Sheet + ?Sized> Sheet for Box<S> {
    fn size(&self) -> (f32, f32) {
        (**self).size()
    }

    fn step(&mut self, dt: f32) -> bool {
        (**self).step(dt)
    }

    fn at_rest(&self) -> bool {
        (**self).at_rest()
    }

    fn close(&mut self) {
        (**self).close();
    }

    fn reopen(&mut self) {
        (**self).reopen();
    }

    fn is_gone(&self) -> bool {
        (**self).is_gone()
    }

    fn fit(&mut self, width: f32) {
        (**self).fit(width);
    }

    fn measure(&mut self, painter: &Painter, scale: f32) {
        (**self).measure(painter, scale);
    }

    fn seen(&self) -> f32 {
        (**self).seen()
    }

    fn top(&self) -> Option<i32> {
        (**self).top()
    }

    fn plates(&self) -> Option<Vec<Row>> {
        (**self).plates()
    }

    fn is_glass(&self) -> bool {
        (**self).is_glass()
    }

    fn takes_touch(&self) -> bool {
        (**self).takes_touch()
    }

    fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        (**self).paint(painter, canvas, scale);
    }
}
