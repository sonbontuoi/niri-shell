pub mod calendar;
pub mod control;
pub mod inbox;
pub mod limits;
pub mod tray;
pub mod world;

use crate::{
    anim::Spring,
    bar::Piece,
    flip::{Flip, Hinge, Still, Swing, fades},
    glass::Row,
    notify::card::Part,
    render::{self, Painter},
    sheet::Sheet,
    status::{
        Facts,
        chores::{Chore, Lane},
    },
    system::Words,
    view::Rect,
};
use std::f32::consts::PI;
use tiny_skia::{Color, PixmapMut};

pub const MARGIN: f32 = 12.0;
pub const RADIUS: f32 = 22.0;
pub const PAD: f32 = 20.0;
const EDGE: f32 = 8.0;
const OPEN: f32 = 14.0;
const CLOSE: f32 = 21.0;
const GROWTH: f32 = 60.0;
const HOP: f32 = 0.9;

pub const ICONS: [(&str, &[u8]); 1] = [(REFRESH, include_bytes!("../icons/refresh.svg"))];
pub const SYMBOLS: [&str; 3] = [BACK, NEXT_PAGE, tray::TICK];
pub const BACK: &str = "go-previous-symbolic";
pub const NEXT_PAGE: &str = "go-next-symbolic";
pub const REFRESH: &str = "refresh";
pub const ICON: f32 = 16.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Deed {
    AskLimits,
    Do(Lane, Chore),
    Open(&'static str),
    Capture,
    Night(bool),
    Awake(bool),
    Leave(Words),
    Lock,
    LogOut,
    Note(u32, Part),
    ClearNotes,
    Quiet(bool),
    Front(String),
    GuestMenu(String, i32),
    GuestChoice { key: String, id: i32, opens: bool },
}

pub trait Flap: Sheet {
    fn piece(&self) -> Piece;
    fn is_closing(&self) -> bool;
    fn tell(&mut self, facts: &Facts);
    fn point(&mut self, at: Option<(f32, f32)>) -> Option<Deed>;

    fn press(&mut self, _x: f32, _y: f32) -> Option<Deed> {
        None
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Deed>;

    fn offer_to_leave(&mut self) {}

    fn guest(&self) -> Option<&str> {
        None
    }

    fn wheel(&mut self, _x: f32, _y: f32, _distance: f32) -> bool {
        false
    }

    fn scroll(&mut self, _x: f32, _y: f32, _down: bool) -> Option<Deed> {
        None
    }
}

#[derive(Debug)]
pub struct Frame {
    width: f32,
    height: Spring,
    open: Swing,
    motion: bool,
}

impl Frame {
    pub fn new(width: f32, height: f32, motion: bool) -> Self {
        Self { width, height: Spring::new(height, 18.0), open: Swing::new(OPEN, CLOSE), motion }
    }

    fn sheet(&self) -> Flip {
        let whole = Rect { x: MARGIN, y: MARGIN, w: self.width, h: self.height.value };
        let calm = 1.0 - (self.height.target() - self.height.value).abs() / GROWTH;
        let flip = Flip::swung(whole, Hinge::Top, &self.open, fades());
        Flip { calm: calm.min(flip.calm), ..flip }
    }

    pub fn seen(&self) -> f32 {
        self.open.shown()
    }

    pub fn rect(&self) -> Rect {
        self.sheet().rect()
    }

    pub fn set_height(&mut self, height: f32) {
        self.height.to(height);
    }

    pub fn close(&mut self) {
        self.open.close();
    }

    pub fn reopen(&mut self) {
        self.open.open();
    }

    pub fn is_closing(&self) -> bool {
        self.open.is_closing()
    }

    pub fn is_gone(&self) -> bool {
        self.open.is_gone()
    }

    pub fn at_rest(&self) -> bool {
        self.open.at_rest() && self.height.resting()
    }

    pub fn step(&mut self, dt: f32) -> bool {
        if !self.motion {
            self.height.snap();
        }
        self.open.step(dt, self.motion) | self.height.step(dt)
    }

    pub fn plates(&self) -> Vec<Row> {
        self.sheet().rows(RADIUS)
    }

    pub fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        self.sheet().paint(canvas, RADIUS, painter.tint, scale);
    }

    pub fn paint_still(
        &self,
        (still, settled): (&Still, bool),
        painter: &Painter,
        canvas: &mut PixmapMut,
        scale: f32,
        draw: impl FnOnce(&mut PixmapMut),
    ) {
        let still = (still, settled && !self.at_rest());
        self.sheet().paint_still(still, canvas, (RADIUS, painter.tint), scale, draw);
    }
}

pub fn dots(canvas: &mut PixmapMut, (x, y): (f32, f32), time: f32, color: Color, scale: f32) {
    for dot in 0..3 {
        let turn = (time / HOP - dot as f32 * 0.16).rem_euclid(1.0);
        let rise = if turn < 0.5 { (turn * 2.0 * PI).sin() * 4.5 } else { 0.0 };
        let at = Rect { x: x - 11.0 + dot as f32 * 8.0, y: y - 2.5 - rise, w: 5.0, h: 5.0 };
        render::fill(canvas, at, 2.5, color, scale);
    }
}

pub fn hang(width: f32, middle: f32, screen: f32) -> f32 {
    let furthest = screen - width - EDGE;
    (middle - width / 2.0).min(furthest).max(EDGE) - MARGIN
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(frame: &mut Frame, seconds: f32) -> bool {
        let mut moving = true;
        for _ in 0..(seconds * 60.0) as usize {
            moving = frame.step(1.0 / 60.0);
        }
        moving
    }

    #[test]
    fn the_sheet_swings_down_and_is_soon_done() {
        let mut frame = Frame::new(300.0, 200.0, true);
        let area = |frame: &Frame| frame.plates().iter().map(|(_, _, w, h)| w * h).sum::<i32>();
        let (mut last, mut frames) = (area(&frame), 1);
        assert!(last < 300 * 200 / 4);
        while frame.step(1.0 / 144.0) {
            let now = area(&frame);
            assert!(now >= last, "{now} sau {last}");
            last = now;
            frames += 1;
        }
        assert!(frames <= 50, "{frames} khung");
        assert_eq!(frame.rect(), Rect { x: MARGIN, y: MARGIN, w: 300.0, h: 200.0 });
    }

    #[test]
    fn a_new_height_glides_and_closing_leaves_nothing() {
        let mut frame = Frame::new(300.0, 200.0, true);
        run(&mut frame, 1.0);
        frame.set_height(260.0);
        frame.step(1.0 / 60.0);
        assert!(frame.rect().h > 200.0 && frame.rect().h < 260.0);
        frame.close();
        assert!(!frame.is_gone());
        run(&mut frame, 0.25);
        assert!(frame.is_gone());
    }

    #[test]
    fn without_motion_it_is_simply_there() {
        let mut frame = Frame::new(300.0, 200.0, false);
        assert!(!frame.step(1.0 / 60.0));
        assert_eq!(frame.rect().h, 200.0);
    }

    #[test]
    fn it_hangs_below_its_piece_but_stays_on_screen() {
        assert_eq!(hang(300.0, 960.0, 1920.0), 960.0 - 150.0 - MARGIN);
        assert_eq!(hang(300.0, 1890.0, 1920.0), 1920.0 - 300.0 - EDGE - MARGIN);
        assert_eq!(hang(300.0, 20.0, 1920.0), EDGE - MARGIN);
    }
}
