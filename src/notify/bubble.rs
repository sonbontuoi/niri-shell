use super::card::{Card, Part, TALLEST};
use crate::{
    anim::{Fade, Spring, clear},
    flip::{Flip, Hinge, Swing, fades},
    glass::Row,
    glide::Glide,
    render::Painter,
    sheet::Sheet,
    view::Rect,
};
use tiny_skia::PixmapMut;

pub const WIDTH: f32 = 372.0;
pub const GAP: f32 = 8.0;
pub const MOST: usize = 3;
const MARGIN: f32 = 12.0;
const RADIUS: f32 = 20.0;

pub struct Bubble {
    card: Fade<Card>,
    height: Spring,
    swing: Swing,
    top: Spring,
    over: Spring,
    glide: Glide,
    motion: bool,
}

impl Bubble {
    pub fn new(card: Card, top: f32, motion: bool) -> Self {
        Self {
            height: Spring::new(card.height(), 18.0),
            card: Fade::new(card),
            swing: Swing::new(15.0, 21.0),
            top: Spring::new(top, 18.0),
            over: Spring::new(0.0, 24.0),
            glide: Glide::default(),
            motion,
        }
    }

    fn place(&self) -> Rect {
        Rect { x: MARGIN, y: MARGIN, w: self.card.now.width, h: self.height.value }
    }

    fn sheet(&self) -> Flip {
        Flip::swung(self.place(), Hinge::Top, &self.swing, fades())
    }

    pub fn id(&self) -> u32 {
        self.card.now.id
    }

    pub fn height(&self) -> f32 {
        self.height.target()
    }

    pub fn change(&mut self, card: Card) {
        self.height.to(card.height());
        self.card.set(card);
    }

    pub fn move_to(&mut self, top: f32) {
        self.top.to(top);
    }

    pub fn is_closing(&self) -> bool {
        self.swing.is_closing()
    }

    pub fn is_pointed(&self) -> bool {
        self.over.target() > 0.0
    }

    pub fn point(&mut self, at: Option<(f32, f32)>) {
        let part = at.and_then(|(x, y)| self.card.now.part(self.place(), x, y));
        self.over.to(f32::from(part.is_some()));
        self.glide.aim(part.and_then(|part| self.card.now.spot(self.place(), part)));
    }

    pub fn part(&self, x: f32, y: f32) -> Option<Part> {
        self.card.now.part(self.place(), x, y).filter(|_| !self.is_closing())
    }
}

impl Sheet for Bubble {
    fn size(&self) -> (f32, f32) {
        (self.card.now.width + MARGIN * 2.0, TALLEST.ceil() + MARGIN * 2.0)
    }

    fn step(&mut self, dt: f32) -> bool {
        let motion = self.motion;
        let mut moving = self.swing.step(dt, motion) | self.glide.step(dt, motion) | self.card.step(dt, motion);
        for spring in [&mut self.top, &mut self.over, &mut self.height] {
            if !motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        }
        moving
    }

    fn at_rest(&self) -> bool {
        self.swing.at_rest()
            && self.glide.at_rest()
            && self.card.before.is_none()
            && [&self.top, &self.over, &self.height].into_iter().all(Spring::resting)
    }

    fn close(&mut self) {
        self.swing.close();
    }

    fn is_gone(&self) -> bool {
        self.swing.is_gone()
    }

    fn top(&self) -> Option<i32> {
        Some((self.top.value - MARGIN).round() as i32)
    }

    fn seen(&self) -> f32 {
        self.swing.shown()
    }

    fn plates(&self) -> Option<Vec<Row>> {
        Some(self.sheet().rows(RADIUS))
    }

    fn takes_touch(&self) -> bool {
        true
    }

    fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let place = self.place();
        let (amount, over) = (self.card.amount(), self.over.value.clamp(0.0, 1.0));
        let old = self.card.before.as_ref().map(|card| (card, clear(amount)));
        let cards = old.into_iter().chain([(&self.card.now, clear(1.0 - amount))]);
        cards.clone().for_each(|(card, seen)| card.paint_ground(canvas, place, seen, scale));
        self.glide.paint(canvas, (0.0, 0.0), 0.14, scale);
        cards.for_each(|(card, seen)| card.paint(painter, canvas, place, (seen, over), scale));
        self.sheet().paint(canvas, RADIUS, painter.tint, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notify::Note;

    #[test]
    fn it_comes_moves_down_and_leaves() {
        let note = Note { id: 1, title: "a".into(), ..Note::default() };
        let mut bubble = Bubble::new(Card::new(&note, WIDTH, &Painter::default()), 42.0, true);
        assert_eq!(bubble.top(), Some(30));
        while bubble.step(1.0 / 60.0) {}
        assert!(bubble.at_rest() && bubble.seen() == 1.0);
        bubble.move_to(142.0);
        bubble.step(1.0 / 60.0);
        assert!((31..130).contains(&bubble.top().unwrap()));
        bubble.point(Some((40.0, 40.0)));
        assert!(bubble.is_pointed() && bubble.part(40.0, 40.0) == Some(Part::Body));
        bubble.point(None);
        bubble.close();
        assert!(!bubble.is_pointed() && bubble.part(40.0, 40.0).is_none());
        while bubble.step(1.0 / 60.0) {}
        assert!(bubble.is_gone() && bubble.top() == Some(130));
    }

    #[test]
    fn new_words_fade_in_while_the_bubble_grows() {
        let card = |body: &str| {
            let note = Note { id: 1, title: "a".into(), body: body.into(), ..Note::default() };
            Card::new(&note, WIDTH, &Painter::default())
        };
        let mut bubble = Bubble::new(card("b"), 42.0, true);
        while bubble.step(1.0 / 60.0) {}
        let (size, low) = (bubble.size(), bubble.sheet().rect().h);
        bubble.change(card("b\nc\nd"));
        assert!(!bubble.at_rest() && bubble.sheet().rect().h == low);
        bubble.step(1.0 / 60.0);
        let growing = bubble.sheet().rect().h;
        while bubble.step(1.0 / 60.0) {}
        let high = bubble.sheet().rect().h;
        assert!(low < growing && growing < high && bubble.height() == high);
        assert_eq!(bubble.size(), size);
        assert!(high + MARGIN * 2.0 <= size.1);
        bubble.change(card("b\nc\nd"));
        assert!(bubble.at_rest());
    }
}
