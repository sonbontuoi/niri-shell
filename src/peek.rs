use crate::{
    dock::Open,
    flap::MARGIN,
    flip::{Flip, Hinge, Swing, fades},
    glass::Row,
    glide::Glide,
    render::{self, ACCENT, Painter, TEXT, WHITE},
    sheet::Sheet,
    view::Rect,
};
use niri_shell_tongue::say;
use tiny_skia::PixmapMut;

const PAD: f32 = 6.0;
const LINE: f32 = 36.0;
const SIDE: f32 = 14.0;
const DOT: f32 = 6.0;
const LETTERS: f32 = 13.5;
const NOTE: f32 = 11.5;
const LEAST: f32 = 200.0;
const MOST: f32 = 400.0;
const RADIUS: f32 = 14.0;

pub struct Peek {
    pub app: String,
    rows: Vec<Open>,
    width: f32,
    open: Swing,
    glide: Glide,
    motion: bool,
}

fn note(row: &Open) -> &'static str {
    if row.away { say!("Minimized") } else { "" }
}

fn beside(painter: &Painter, row: &Open) -> f32 {
    let width = painter.measure(note(row), NOTE);
    if width > 0.0 { width + SIDE } else { 0.0 }
}

impl Peek {
    pub fn new(app: String, rows: Vec<Open>, painter: &Painter, motion: bool) -> Self {
        let needs = |row: &Open| painter.measure(&row.title, LETTERS) + beside(painter, row);
        let widest = rows.iter().map(needs).fold(0.0, f32::max) + PAD * 2.0 + SIDE * 2.0 + DOT + 10.0;
        let width = widest.clamp(LEAST, MOST).ceil();
        Self { app, rows, width, open: Swing::new(17.0, 22.0), glide: Glide::default(), motion }
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn is_closing(&self) -> bool {
        self.open.is_closing()
    }

    pub fn learn(&mut self, rows: Vec<Open>) -> bool {
        let changed = self.rows != rows;
        self.rows = rows;
        changed
    }

    pub fn lists_the_same(&self, rows: &[Open]) -> bool {
        self.rows.iter().map(|row| row.id).eq(rows.iter().map(|row| row.id))
    }

    fn line(&self, index: usize) -> Rect {
        Rect { x: MARGIN + PAD, y: MARGIN + PAD + index as f32 * LINE, w: self.width - PAD * 2.0, h: LINE }
    }

    fn over(&self, x: f32, y: f32) -> Option<usize> {
        (0..self.rows.len()).find(|index| self.line(*index).has(x, y))
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<u64> {
        self.over(x, y).map(|index| self.rows[index].id)
    }

    pub fn point(&mut self, at: Option<(f32, f32)>) {
        let over = at.and_then(|(x, y)| self.over(x, y));
        self.glide.aim(over.map(|index| (self.line(index), 9.0)));
    }

    fn flip(&self) -> Flip {
        let whole = Rect { x: MARGIN, y: MARGIN, w: self.width, h: self.size().1 - MARGIN * 2.0 };
        Flip::swung(whole, Hinge::Bottom, &self.open, fades())
    }
}

impl Sheet for Peek {
    fn size(&self) -> (f32, f32) {
        (self.width + MARGIN * 2.0, self.rows.len() as f32 * LINE + (PAD + MARGIN) * 2.0)
    }

    fn step(&mut self, dt: f32) -> bool {
        self.glide.step(dt, self.motion) | self.open.step(dt, self.motion)
    }

    fn at_rest(&self) -> bool {
        self.glide.at_rest() && self.open.at_rest()
    }

    fn close(&mut self) {
        self.glide.aim(None);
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
        Some(self.flip().rows(RADIUS))
    }

    fn takes_touch(&self) -> bool {
        true
    }

    fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        self.glide.paint(canvas, (0.0, 0.0), 0.11, scale);
        for (index, row) in self.rows.iter().enumerate() {
            let line = self.line(index);
            let dot = Rect { x: line.x + SIDE, y: line.y + (line.h - DOT) / 2.0, w: DOT, h: DOT };
            let (color, lit) = if row.now { (ACCENT, 0.95) } else { (WHITE, if row.away { 0.25 } else { 0.7 }) };
            render::fill(canvas, dot, DOT / 2.0, render::rgba(color, lit), scale);
            let (left, right) = (dot.x + DOT + 10.0, line.x + line.w - SIDE);
            let base = line.y + line.h * 0.63;
            let title = render::shortened(painter, &row.title, LETTERS, right - left - beside(painter, row));
            painter.text(canvas, &title, (left, base), LETTERS, (TEXT, if row.away { 0.65 } else { 1.0 }), scale);
            let far = right - painter.measure(note(row), NOTE);
            painter.text(canvas, note(row), (far, base), NOTE, (TEXT, 0.5), scale);
        }
        self.flip().paint(canvas, RADIUS, painter.tint, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peek(count: u64) -> Peek {
        let row = |id| Open { id, title: format!("số {id}"), now: id == 1, away: id == 2 };
        Peek::new("foot".into(), (1..=count).map(row).collect(), &Painter::default(), false)
    }

    #[test]
    fn each_line_leads_to_its_window() {
        let peek = peek(3);
        let middle = |index| {
            let line = peek.line(index);
            (line.x + line.w / 2.0, line.y + line.h / 2.0)
        };
        let hit = |(x, y): (f32, f32)| peek.hit(x, y);
        assert_eq!([hit(middle(0)), hit(middle(1)), hit(middle(2))], [Some(1), Some(2), Some(3)]);
        assert_eq!(peek.hit(MARGIN + 1.0, MARGIN + 1.0), None);
    }

    #[test]
    fn it_grows_with_its_windows_and_every_line_fits_inside() {
        for count in [2, 5, 12] {
            let peek = peek(count);
            let ((w, h), last) = (peek.size(), peek.line(count as usize - 1));
            assert!(last.x + last.w <= w - MARGIN && last.y + last.h + PAD <= h - MARGIN + 0.01);
        }
    }

    #[test]
    fn a_new_title_shows_but_does_not_count_as_another_window() {
        let mut peek = peek(2);
        let mut rows = peek.rows.clone();
        assert!(!peek.learn(rows.clone()));
        rows[0].title = "khác".into();
        assert!(peek.lists_the_same(&rows) && peek.learn(rows.clone()));
        rows.pop();
        assert!(!peek.lists_the_same(&rows));
    }

    #[test]
    fn it_closes_away_and_can_be_called_back() {
        let mut peek = peek(2);
        peek.step(1.0);
        peek.close();
        assert!(peek.is_closing());
        peek.reopen();
        assert!(!peek.is_closing());
        peek.close();
        peek.step(1.0);
        assert!(peek.is_gone());
    }
}
