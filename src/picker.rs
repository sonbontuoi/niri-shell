use crate::{
    anim::Spring,
    flip::{Flip, Hinge, Swing, fades},
    glass::Row,
    glide::Glide,
    project::Tile,
    render::{self, Painter, TEXT, WHITE},
    sheet::Sheet,
    view::Rect,
};
use tiny_skia::PixmapMut;

const MARGIN: f32 = 14.0;
const PAD: f32 = 12.0;
const TILE: (f32, f32) = (148.0, 136.0);
const GAP: f32 = 8.0;
const GLYPH: f32 = 48.0;
const RADIUS: f32 = 24.0;

pub const ICONS: [(&str, &[u8]); 4] = [
    ("project-join", include_bytes!("icons/join.svg")),
    ("project-mirror", include_bytes!("icons/mirror.svg")),
    ("project-external", include_bytes!("icons/external.svg")),
    ("project-laptop", include_bytes!("icons/laptop.svg")),
];

pub struct Picker {
    tiles: Vec<Tile>,
    chosen: usize,
    moved: bool,
    open: Swing,
    slide: Spring,
    near: Vec<Spring>,
    hover: Vec<Spring>,
    glide: Glide,
    motion: bool,
}

impl Picker {
    pub fn new(tiles: Vec<Tile>, now: usize, motion: bool) -> Self {
        Self {
            chosen: now,
            moved: false,
            open: Swing::new(15.0, 21.0),
            slide: Spring::new(now as f32, 24.0),
            near: (0..tiles.len()).map(|index| Spring::new(f32::from(index == now), 24.0)).collect(),
            hover: vec![Spring::new(0.0, 26.0); tiles.len()],
            glide: Glide::default(),
            tiles,
            motion,
        }
    }

    pub fn chosen(&self) -> usize {
        self.chosen
    }

    pub fn tile(&self) -> Option<&Tile> {
        self.tiles.get(self.chosen)
    }

    pub fn was_moved(&self) -> bool {
        self.moved
    }

    pub fn is_closing(&self) -> bool {
        self.open.is_closing()
    }

    pub fn turn(&mut self, by: isize) {
        let count = self.tiles.len().max(1) as isize;
        self.choose((self.chosen as isize + by).rem_euclid(count) as usize);
    }

    pub fn choose(&mut self, index: usize) {
        self.moved = true;
        self.chosen = index;
        self.slide.to(index as f32);
        for (at, near) in self.near.iter_mut().enumerate() {
            near.to(f32::from(at == index));
        }
    }

    pub fn place(&self, index: usize) -> Rect {
        Rect { x: MARGIN + PAD + (TILE.0 + GAP) * index as f32, y: MARGIN + PAD, w: TILE.0, h: TILE.1 }
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        (0..self.tiles.len()).find(|index| self.place(*index).has(x, y))
    }

    pub fn point(&mut self, at: Option<usize>) {
        for (index, hover) in self.hover.iter_mut().enumerate() {
            hover.to(f32::from(at == Some(index)));
        }
        self.glide.aim(at.map(|index| (self.place(index), 15.0)));
    }

    pub fn shown(&self) -> f32 {
        self.open.shown()
    }

    fn sheet(&self) -> Flip {
        let (w, h) = self.size();
        let whole = Rect { x: MARGIN, y: MARGIN, w: w - MARGIN * 2.0, h: h - MARGIN * 2.0 };
        Flip::swung(whole, Hinge::Top, &self.open, fades())
    }

    pub fn mark(&self) -> f32 {
        self.place(0).x + (TILE.0 + GAP) * self.slide.value
    }
}

impl Sheet for Picker {
    fn size(&self) -> (f32, f32) {
        let count = self.tiles.len().max(1) as f32;
        (count * (TILE.0 + GAP) - GAP + (PAD + MARGIN) * 2.0, TILE.1 + (PAD + MARGIN) * 2.0)
    }

    fn step(&mut self, dt: f32) -> bool {
        let mut moving = self.glide.step(dt, self.motion) | self.open.step(dt, self.motion);
        for spring in std::iter::once(&mut self.slide).chain(&mut self.near).chain(&mut self.hover) {
            if !self.motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        }
        moving
    }

    fn at_rest(&self) -> bool {
        std::iter::once(&self.slide).chain(&self.near).chain(&self.hover).all(Spring::resting)
            && self.glide.at_rest()
            && self.open.at_rest()
    }

    fn close(&mut self) {
        self.open.close();
    }

    fn reopen(&mut self) {
        self.open.open();
    }

    fn is_gone(&self) -> bool {
        self.open.is_gone()
    }

    fn seen(&self) -> f32 {
        self.open.shown()
    }

    fn plates(&self) -> Option<Vec<Row>> {
        Some(self.sheet().rows(RADIUS))
    }

    fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let mark = Rect { x: self.mark(), ..self.place(0) };
        render::fill(canvas, mark, 15.0, render::rgba(WHITE, 0.15), scale);
        self.glide.paint(canvas, (0.0, 0.0), 0.07, scale);

        for (index, tile) in self.tiles.iter().enumerate() {
            let place = self.place(index);
            let (near, hover) = (self.near[index].value.clamp(0.0, 1.0), self.hover[index].value.clamp(0.0, 1.0));
            let seen = 0.62 + 0.38 * near.max(hover);
            let glyph = Rect { x: place.x + (place.w - GLYPH) / 2.0, y: place.y + 22.0, w: GLYPH, h: GLYPH };
            painter.glyph(canvas, tile.glyph, glyph, seen, scale);
            for (text, size, below, seen) in [(&tile.label, 14.0, 94.0, seen), (&tile.note, 11.5, 113.0, seen * 0.65)] {
                let text = render::shortened(painter, text, size, TILE.0 - 16.0);
                let x = place.x + (place.w - painter.measure(&text, size)) / 2.0;
                painter.text(canvas, &text, (x, place.y + below), size, (TEXT, seen), scale);
            }
        }
        self.sheet().paint(canvas, RADIUS, painter.tint, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker(now: usize) -> Picker {
        let tile = |label: &str| Tile {
            label: label.into(),
            note: "LG".into(),
            glyph: ICONS[0].0,
            names: vec![label.into()],
            mirror: false,
        };
        Picker::new(["Join", "Mirror", "Only"].map(tile).into(), now, true)
    }

    fn settle(picker: &mut Picker) {
        for _ in 0..400 {
            picker.step(1.0 / 60.0);
        }
    }

    #[test]
    fn it_opens_on_the_choice_in_use_and_waits() {
        let picker = picker(1);
        assert_eq!((picker.chosen(), picker.was_moved()), (1, false));
    }

    #[test]
    fn stepping_goes_round() {
        let mut picker = picker(1);
        picker.turn(1);
        assert_eq!((picker.chosen(), picker.was_moved()), (2, true));
        picker.turn(1);
        assert_eq!(picker.chosen(), 0);
        picker.turn(-1);
        assert_eq!(picker.chosen(), 2);
    }

    #[test]
    fn every_tile_answers_a_click_inside_the_panel() {
        let picker = picker(0);
        let (width, height) = picker.size();
        for index in 0..3 {
            let r = picker.place(index);
            assert_eq!(picker.hit(r.x + r.w / 2.0, r.y + r.h / 2.0), Some(index));
            assert!(r.x > 0.0 && r.x + r.w < width && r.y > 0.0 && r.y + r.h < height);
        }
        assert_eq!(picker.hit(2.0, 2.0), None);
    }

    #[test]
    fn the_mark_glides_and_the_panel_fades_both_ways() {
        let mut picker = picker(0);
        assert!(picker.step(1.0 / 60.0));
        assert!(picker.shown() > 0.0 && picker.shown() < 1.0);
        settle(&mut picker);
        picker.turn(1);
        picker.step(1.0 / 60.0);
        let between = picker.mark();
        assert!(between > picker.place(0).x && between < picker.place(1).x);
        settle(&mut picker);
        assert!(picker.mark() == picker.place(1).x && picker.at_rest());
        picker.close();
        picker.step(0.05);
        assert!(picker.shown() < 1.0 && !picker.is_gone());
        settle(&mut picker);
        assert!(picker.is_gone());
    }

    #[test]
    fn without_motion_it_is_there_at_once() {
        let mut picker = Picker { motion: false, ..picker(0) };
        picker.step(1.0 / 60.0);
        assert_eq!(picker.shown(), 1.0);
    }

    #[test]
    fn all_drawings_can_be_read() {
        for (name, svg) in ICONS {
            assert!(crate::icons::drawn(svg, 48).is_some_and(|d| d.data().iter().any(|b| *b > 0)), "{name}");
        }
    }
}
