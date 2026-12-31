use crate::{
    anim::Spring,
    render::{self, WHITE, rgba},
    smooth::Shape,
    view::Rect,
};
use tiny_skia::PixmapMut;

const PACE: f32 = 19.0;

#[derive(Debug, Clone)]
pub struct Glide {
    place: [Spring; 5],
    seen: Spring,
}

impl Default for Glide {
    fn default() -> Self {
        Self { place: [Spring::new(0.0, PACE); 5], seen: Spring::new(0.0, 24.0) }
    }
}

impl Glide {
    pub fn aim(&mut self, spot: Option<(Rect, f32)>) {
        self.seen.to(f32::from(spot.is_some()));
        let Some((r, radius)) = spot else { return };
        for (spring, value) in self.place.iter_mut().zip([r.x, r.y, r.w, r.h, radius]) {
            if self.seen.value == 0.0 {
                *spring = Spring::new(value, PACE);
            } else {
                spring.to(value);
            }
        }
    }

    pub fn step(&mut self, dt: f32, motion: bool) -> bool {
        let mut moving = false;
        for spring in self.place.iter_mut().chain([&mut self.seen]) {
            if !motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        }
        moving
    }

    pub fn snap(&mut self) {
        self.step(0.0, false);
    }

    pub fn at_rest(&self) -> bool {
        self.place.iter().chain([&self.seen]).all(Spring::resting)
    }

    pub fn seen(&self) -> f32 {
        self.seen.value.clamp(0.0, 1.0)
    }

    pub fn rect(&self) -> Rect {
        let [x, y, w, h, _] = self.place.map(|spring| spring.value);
        Rect { x, y, w, h }
    }

    pub fn paint(&self, canvas: &mut PixmapMut, from: (f32, f32), strength: f32, scale: f32) {
        let r = self.rect();
        let at = Rect { x: r.x + from.0, y: r.y + from.1, ..r };
        render::fill(canvas, at, self.place[4].value, rgba(WHITE, strength * self.seen()), scale);
    }

    pub fn paint_inside(&self, canvas: &mut PixmapMut, solid: f32, strength: f32, scale: f32) {
        if self.seen() > 0.0 {
            let shape = Shape::new(self.rect(), self.place[4].value, scale);
            shape.fill_inside(canvas, rgba(WHITE, strength * self.seen()), solid);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Rect = Rect { x: 0.0, y: 0.0, w: 40.0, h: 20.0 };
    const B: Rect = Rect { x: 100.0, y: 0.0, w: 60.0, h: 20.0 };

    #[test]
    fn it_appears_in_place_then_slides_to_the_next_item() {
        let mut glide = Glide::default();
        glide.aim(Some((A, 8.0)));
        glide.step(0.02, true);
        assert!(glide.rect() == A && glide.seen() > 0.0 && glide.seen() < 1.0);
        while glide.step(0.02, true) {}
        glide.aim(Some((B, 8.0)));
        glide.step(0.05, true);
        let between = glide.rect();
        assert!(between.x > 10.0 && between.x < 100.0 && between.w > 40.0 && between.w < 60.0);
        assert_eq!(glide.seen(), 1.0);
        while glide.step(0.02, true) {}
        assert!(glide.rect() == B && glide.at_rest());
    }

    #[test]
    fn it_fades_where_it_was_and_does_not_fly_back_later() {
        let mut glide = Glide::default();
        glide.aim(Some((B, 8.0)));
        while glide.step(0.02, true) {}
        glide.aim(None);
        while glide.step(0.02, true) {}
        assert!(glide.rect() == B && glide.seen() == 0.0);
        glide.aim(Some((A, 8.0)));
        assert_eq!(glide.rect(), A);
    }

    #[test]
    fn without_motion_it_jumps() {
        let mut glide = Glide::default();
        glide.aim(Some((A, 8.0)));
        glide.step(0.0, false);
        glide.aim(Some((B, 8.0)));
        assert!(!glide.step(0.0, false) && glide.rect() == B);
    }
}
