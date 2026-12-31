use crate::{
    anim::PACE,
    glass::{self, Row},
    render,
    view::Rect,
};
use std::{cell::RefCell, sync::OnceLock};
use tiny_skia::{Pixmap, PixmapMut};

static FADES: OnceLock<bool> = OnceLock::new();
const NEAR: f32 = 1.0 / 900.0;
const RISING: Pose = Pose { lean: 0.3, size: 0.94, seen: 0.0, front: 0.0, near: NEAR };
const LEAVING: Pose = Pose { lean: 0.2, size: 0.97, ..RISING };
const LEVEL: Pose = Pose { near: NEAR, ..FLAT };
const AFAR: Pose =
    Pose { lean: 20.0 * std::f32::consts::PI / 180.0, size: 0.8, seen: 0.0, front: 0.0, near: 1.0 / 500.0 };
pub const FLAT: Pose = Pose { lean: 0.0, size: 1.0, seen: 1.0, front: 1.0, near: 0.0 };
const EASE: [f32; 4] = [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0, 1.0];
const EVEN: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const SOFT: f32 = 48.0;
const APPEAR: f32 = 1.5;
const MOST_LINES: usize = 8;
const SMALL: usize = 60_000;
const HANDS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hinge {
    Top,
    Bottom,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    lean: f32,
    size: f32,
    seen: f32,
    front: f32,
    near: f32,
}

pub fn compositor_fades(can: bool) {
    let _ = FADES.set(can);
}

pub fn fades() -> bool {
    FADES.get().copied().unwrap_or(false)
}

fn bezier([x1, y1, x2, y2]: [f32; 4], x: f32) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let at = |a: f32, b: f32, t: f32| 3.0 * a * t * (1.0 - t).powi(2) + 3.0 * b * t * t * (1.0 - t) + t.powi(3);
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..20 {
        let t = (low + high) / 2.0;
        if at(x1, x2, t) < x { low = t } else { high = t }
    }
    at(y1, y2, (low + high) / 2.0)
}

#[derive(Debug, Clone, Copy)]
struct Curve {
    path: [f32; 4],
    length: f32,
}

#[derive(Debug, Clone, Copy)]
struct Beat {
    shape: Curve,
    fade: Curve,
}

impl Beat {
    fn eased(speed: f32, appear: f32) -> Self {
        let length = PACE / speed;
        Self { shape: Curve { path: EASE, length }, fade: Curve { path: EVEN, length: length / appear } }
    }

    fn length(&self) -> f32 {
        self.shape.length.max(self.fade.length)
    }
}

impl Curve {
    fn at(&self, time: f32) -> f32 {
        bezier(self.path, time / self.length)
    }
}

impl Pose {
    fn toward(self, to: Self, turn: f32, fade: f32) -> Self {
        let mix = |from: f32, to: f32, share: f32| from + (to - from) * share;
        Self {
            lean: mix(self.lean, to.lean, turn),
            size: mix(self.size, to.size, turn),
            seen: mix(self.seen, to.seen, fade),
            front: mix(self.front, to.front, turn),
            near: mix(self.near, to.near, turn),
        }
    }

    fn is_flat(&self) -> bool {
        self.lean == 0.0 && self.size == 1.0
    }

    #[cfg(test)]
    fn rising(turn: f32) -> Self {
        RISING.toward(LEVEL, turn, turn)
    }
}

#[derive(Debug, Clone)]
pub struct Swing {
    from: Pose,
    level: Pose,
    away: Pose,
    beats: [Beat; 2],
    time: f32,
    closing: bool,
}

impl Swing {
    pub fn new(open: f32, close: f32) -> Self {
        let beats = [Beat::eased(open, APPEAR), Beat::eased(close, 1.0)];
        Self { from: RISING, level: LEVEL, away: LEAVING, beats, time: 0.0, closing: false }
    }

    pub fn central() -> Self {
        let curve = |path, length| Curve { path, length };
        let leaving = curve([0.33, 0.17, 0.67, 0.5], 0.18);
        let opening =
            Beat { shape: curve([0.21, 0.01, 0.42, 0.75], 0.28), fade: curve([0.215, 0.61, 0.355, 1.0], 0.2) };
        let beats = [opening, Beat { shape: leaving, fade: leaving }];
        Self { from: AFAR, level: FLAT, away: AFAR, beats, time: 0.0, closing: false }
    }

    fn turn_to(&mut self, closing: bool) {
        if self.closing != closing {
            (self.from, self.time, self.closing) = (self.pose(), 0.0, closing);
        }
    }

    pub fn open(&mut self) {
        self.turn_to(false);
    }

    pub fn close(&mut self) {
        self.turn_to(true);
    }

    fn beat(&self) -> &Beat {
        &self.beats[usize::from(self.closing)]
    }

    pub fn pose(&self) -> Pose {
        let (to, beat) = (if self.closing { self.away } else { self.level }, self.beat());
        self.from.toward(to, beat.shape.at(self.time), beat.fade.at(self.time))
    }

    pub fn shown(&self) -> f32 {
        self.pose().seen
    }

    pub fn is_closing(&self) -> bool {
        self.closing
    }

    pub fn is_gone(&self) -> bool {
        self.closing && self.at_rest()
    }

    pub fn at_rest(&self) -> bool {
        self.time >= self.beat().length()
    }

    pub fn step(&mut self, dt: f32, motion: bool) -> bool {
        let length = self.beat().length();
        self.time = if motion { (self.time + dt).min(length) } else { length };
        self.time < length
    }
}

pub type Still = RefCell<Option<Kept>>;

#[derive(Debug)]
pub struct Kept {
    picture: Pixmap,
    glazed: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Flip {
    pub whole: Rect,
    pub hinge: Hinge,
    pub pose: Pose,
    pub calm: f32,
}

impl Hinge {
    fn away(self, y: f32, h: f32) -> f32 {
        match self {
            Self::Top => y,
            Self::Bottom => h - y,
            Self::Middle => y - h / 2.0,
        }
    }

    fn line(self, away: f32, h: f32) -> f32 {
        match self {
            Self::Top => away,
            Self::Bottom => h - away,
            Self::Middle => away + h / 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Seen {
    line: f32,
    zoom: f32,
}

#[derive(Clone, Copy)]
struct Flat<'a> {
    pixels: &'a [u8],
    stride: usize,
    w: usize,
    h: usize,
    middle: f32,
}

impl Flip {
    pub fn new(whole: Rect, hinge: Hinge, pose: Pose) -> Self {
        Self { whole, hinge, pose, calm: 1.0 }
    }

    pub fn swung(whole: Rect, hinge: Hinge, swing: &Swing, fades: bool) -> Self {
        let pose = swing.pose();
        if fades {
            return Self::new(whole, hinge, pose);
        }
        let h = whole.h * pose.front;
        let y = if hinge == Hinge::Top { whole.y } else { whole.y + whole.h - h };
        Self { calm: pose.front, ..Self::new(Rect { y, h, ..whole }, hinge, pose) }
    }

    pub fn rect(&self) -> Rect {
        let Rect { x, y, w, h } = self.whole;
        let (left, top) = (x.round(), y.round());
        Rect { x: left, y: top, w: (x + w).round() - left, h: (y + h).round() - top }
    }

    fn look(&self, y: f32, h: f32) -> Option<Seen> {
        let Pose { lean, size, near, .. } = self.pose;
        let ((sin, cos), away) = (lean.sin_cos(), self.hinge.away(y, h));
        let room = cos - away * sin * near;
        let depth = away / (size * room);
        let seen = Seen { line: self.hinge.line(depth, h), zoom: size / (1.0 + depth * size * sin * near) };
        (room > 0.0).then_some(seen)
    }

    pub fn rows(&self, radius: f32) -> Vec<Row> {
        let r = self.rect();
        if self.pose.is_flat() {
            return glass::rows(r, radius);
        }
        let (middle, radius) = (r.x + r.w / 2.0, radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0));
        let half = |y: f32| {
            let seen = self.look(y, r.h).filter(|seen| (0.0..=r.h).contains(&seen.line))?;
            let bend = (radius - seen.line.min(r.h - seen.line)).max(0.0);
            Some((r.w / 2.0 - radius + (radius * radius - bend * bend).max(0.0).sqrt()) * seen.zoom)
        };
        let mut rows: Vec<Row> = Vec::new();
        for line in 0..r.h as i32 {
            let line = if self.hinge == Hinge::Bottom { r.h as i32 - 1 - line } else { line };
            let Some((above, below)) = half(line as f32).zip(half(line as f32 + 1.0)) else { continue };
            let (reach, y) = (above.min(below), r.y as i32 + line);
            let (left, right) = ((middle - reach).ceil() as i32, (middle + reach).floor() as i32);
            if right <= left {
                continue;
            }
            match rows.last_mut() {
                Some((x, top, w, h)) if (*x, *w) == (left, right - left) && (*top + *h == y || *top == y + 1) => {
                    *top = y.min(*top);
                    *h += 1;
                }
                _ => rows.push((left, y, right - left, 1)),
            }
        }
        rows
    }

    pub fn paint(&self, canvas: &mut PixmapMut, radius: f32, solid: f32, scale: f32) {
        let r = self.rect();
        if self.calm < 1.0 {
            self.veil(canvas, r, scale);
        }
        self.lay(canvas, radius, solid, None, scale);
    }

    pub fn paint_still(
        &self,
        (still, keep): (&Still, bool),
        canvas: &mut PixmapMut,
        (radius, solid): (f32, f32),
        scale: f32,
        draw: impl FnOnce(&mut PixmapMut),
    ) {
        let (mut still, size) = (still.borrow_mut(), (canvas.width(), canvas.height()));
        let glazed = self.calm >= 1.0;
        let fits = |kept: &Kept| kept.glazed == glazed && (kept.picture.width(), kept.picture.height()) == size;
        if !still.as_ref().is_some_and(fits) {
            draw(canvas);
            if !keep {
                *still = None;
                return self.paint(canvas, radius, solid, scale);
            }
            if glazed {
                render::glass(canvas, self.rect(), radius, solid, scale);
            }
            *still = Some(Kept { picture: canvas.as_ref().to_owned(), glazed });
        }
        let Some(Kept { picture, .. }) = still.as_ref() else { return };
        if glazed && !self.pose.is_flat() {
            return self.tilt(canvas, Some(picture), scale);
        }
        canvas.data_mut().copy_from_slice(picture.data());
        if !glazed {
            self.paint(canvas, radius, solid, scale);
        }
    }

    pub fn paint_over(&self, canvas: &mut PixmapMut, radius: f32, solid: f32, picture: Option<&Pixmap>, scale: f32) {
        self.lay(canvas, radius, solid, picture, scale);
        render::fade(canvas, self.pose.seen);
    }

    fn lay(&self, canvas: &mut PixmapMut, radius: f32, solid: f32, picture: Option<&Pixmap>, scale: f32) {
        let r = self.rect();
        render::glass(canvas, r, radius, solid, scale);
        if let Some(picture) = picture {
            render::backing(canvas, r, radius, picture, scale);
        }
        if !self.pose.is_flat() {
            self.tilt(canvas, None, scale);
        }
    }

    fn veil(&self, canvas: &mut PixmapMut, r: Rect, scale: f32) {
        let width = canvas.width() as usize * 4;
        for (y, line) in canvas.data_mut().chunks_exact_mut(width).enumerate() {
            let y = (y as f32 + 0.5) / scale;
            let depth = if self.hinge == Hinge::Top { r.y + r.h - y } else { y - r.y };
            if depth >= SOFT {
                continue;
            }
            let seen = if depth > 0.0 { (depth / SOFT + self.calm.clamp(0.0, 1.0)).min(1.0) } else { 0.0 };
            let seen = (seen * 256.0) as u16;
            line.iter_mut().for_each(|part| *part = ((u16::from(*part) * seen) >> 8) as u8);
        }
    }

    fn tilt(&self, canvas: &mut PixmapMut, kept: Option<&Pixmap>, scale: f32) {
        let r = self.rect();
        let (width, height) = (canvas.width() as usize, canvas.height() as usize);
        let edge = |at: f32, most: usize| (at.max(0.0) as usize).min(most);
        let (left, right) = (edge((r.x * scale).floor(), width), edge(((r.x + r.w) * scale).ceil(), width));
        let (top, bottom) = (edge((r.y * scale).floor(), height), edge(((r.y + r.h) * scale).ceil(), height));
        let (w, h) = (right - left, bottom - top);
        if w == 0 || h == 0 {
            return;
        }
        let area = &mut canvas.data_mut()[top * width * 4..bottom * width * 4];
        let own = if kept.is_none() { area.to_vec() } else { Vec::new() };
        let pixels = kept.map_or(&own[..], |kept| &kept.data()[top * width * 4..bottom * width * 4]);
        let middle = (r.x + r.w / 2.0) * scale - left as f32;
        let sheet = Flat { pixels: &pixels[left * 4..], stride: width * 4, w, h, middle };
        let hands =
            if w * h < SMALL { 1 } else { std::thread::available_parallelism().map_or(1, usize::from).min(HANDS) };
        let share = h.div_ceil(hands);
        std::thread::scope(|scope| {
            let mut parts = area.chunks_mut(share * width * 4).enumerate();
            let ours = parts.next();
            let work = |(part, lines): (usize, &mut [u8])| {
                let mut mixed = vec![0; (w + 2) * 4];
                for (y, line) in lines.chunks_exact_mut(width * 4).enumerate() {
                    self.tilt_line(&sheet, part * share + y, &mut line[left * 4..right * 4], &mut mixed, scale);
                }
            };
            parts.for_each(|part| drop(scope.spawn(move || work(part))));
            ours.map(work);
        });
    }

    fn tilt_line(&self, flat: &Flat, y: usize, out: &mut [u8], mixed: &mut [u32], scale: f32) {
        let Flat { pixels, stride, w, h, middle } = *flat;
        let look = |y: f32| self.look(y / scale, h as f32 / scale).map(|seen| (seen.line * scale, seen.zoom));
        let shown = |line: f32| (-0.5..h as f32 + 0.5).contains(&line);
        let Some((middle_line, zoom)) = look(y as f32 + 0.5).filter(|(line, _)| shown(*line)) else {
            return out.fill(0);
        };
        mixed.fill(0);
        let edge = |y: f32, instead: f32| look(y).map_or(instead, |(line, _)| line);
        let (from, to) = (edge(y as f32, middle_line - 0.5), edge(y as f32 + 1.0, middle_line + 0.5));
        let lines = ((to - from).round() as usize).clamp(1, MOST_LINES);
        for step in 0..lines {
            let at = from + (to - from) * (step as f32 + 0.5) / lines as f32 - 0.5;
            let part = ((at - at.floor()) * 256.0) as u32;
            for (source, weight) in [(at.floor(), 256 - part), (at.floor() + 1.0, part)] {
                if weight > 0 && source >= 0.0 && source < h as f32 {
                    let source = source as usize * stride;
                    for (sum, value) in mixed[4..].iter_mut().zip(&pixels[source..source + w * 4]) {
                        *sum += u32::from(*value) * weight;
                    }
                }
            }
        }
        let share = 256 / lines as u32;
        let pace = (65536.0 / zoom) as i64;
        let mut at = ((middle + (0.5 - middle) / zoom + 0.5) * 65536.0) as i64;
        for pixel in out.chunks_exact_mut(4) {
            let source = at >> 16;
            if source < 0 || source > w as i64 {
                pixel.fill(0);
            } else {
                let (source, part) = (source as usize * 4, (at >> 8 & 255) as u32);
                let pair = &mixed[source..source + 8];
                for (channel, value) in pixel.iter_mut().enumerate() {
                    let both = (pair[channel] >> 4) * (256 - part) + (pair[channel + 4] >> 4) * part;
                    *value = (((both >> 12) * share) >> 8).min(255) as u8;
                }
            }
            at += pace;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Color;

    const WHOLE: Rect = Rect { x: 10.0, y: 10.0, w: 100.0, h: 80.0 };

    fn at(hinge: Hinge, shown: f32) -> Flip {
        Flip::new(WHOLE, hinge, Pose::rising(shown))
    }

    fn area(rows: &[Row]) -> i32 {
        rows.iter().map(|(_, _, w, h)| w * h).sum()
    }

    fn turned(mut swing: Swing, seconds: f32) -> Swing {
        for _ in 0..(seconds * 240.0) as usize {
            swing.step(1.0 / 240.0, true);
        }
        swing
    }

    #[test]
    fn closing_leans_a_little_then_fades_away() {
        let mut swing = turned(Swing::new(14.0, 21.0), 1.0);
        assert!(swing.pose() == LEVEL && swing.at_rest());
        swing.close();
        let mut last = swing.pose();
        assert_eq!(last, LEVEL);
        while swing.step(1.0 / 144.0, true) {
            let now = swing.pose();
            assert!(now.lean >= last.lean && now.size <= last.size && now.seen <= last.seen);
            let lines = Flip::new(WHOLE, Hinge::Top, Pose { seen: 1.0, ..now })
                .rows(0.0)
                .last()
                .map_or(0, |row| row.1 + row.3 - 10);
            assert!(now.seen < 0.2 || lines > 66, "còn {lines} dòng khi rõ {}", now.seen);
            last = now;
        }
        assert!(swing.is_gone() && swing.pose().seen == 0.0 && swing.pose().lean < 0.25);
    }

    #[test]
    fn it_opens_from_four_fifths_and_appears_little_by_little() {
        let mut swing = Swing::new(14.0, 23.0);
        let height = |swing: &Swing| {
            let pose = Pose { seen: 1.0, ..swing.pose() };
            Flip::new(Rect { h: 420.0, ..WHOLE }, Hinge::Top, pose).rows(0.0).iter().map(|row| row.3).sum::<i32>()
        };
        let start = height(&swing) as f32 / 420.0;
        assert!((0.77..0.84).contains(&start), "{start}");
        let mut last = (0.0, 0);
        while swing.step(1.0 / 144.0, true) {
            let now = (swing.shown(), height(&swing));
            assert!(now.0 >= last.0 && now.0 - last.0 < 0.04 && now.1 >= last.1, "{now:?} sau {last:?}");
            last = now;
        }
        assert_eq!(height(&swing), 420);
    }

    const TALL: Rect = Rect { x: 10.0, y: 10.0, w: 400.0, h: 620.0 };

    fn after(swing: &Swing, ms: i32) -> Swing {
        let mut swing = swing.clone();
        (0..ms).for_each(|_| assert!(swing.time <= 1.0 && (swing.step(0.001, true) || swing.at_rest())));
        swing
    }

    fn drawn(flip: &Flip) -> (f32, f32) {
        let mut canvas = Pixmap::new(420, 640).unwrap();
        render::fill(&mut canvas.as_mut(), TALL, 0.0, Color::WHITE, 1.0);
        flip.paint(&mut canvas.as_mut(), 0.0, 1.0, 1.0);
        let gap = |y| 1.0 - (f32::from(canvas.pixel(210, y).unwrap().alpha()) / 250.0).min(1.0);
        ((10..320).map(gap).sum(), (320..630).map(gap).sum())
    }

    #[test]
    fn it_turns_around_its_middle_like_the_search_panel_of_the_website() {
        let opening = [
            (0, 29.3, 110.8, 0.0),
            (40, 28.4, 98.2, 0.508),
            (80, 25.7, 72.8, 0.795),
            (120, 21.1, 47.5, 0.929),
            (160, 15.6, 27.5, 0.985),
            (200, 9.8, 13.8, 1.0),
            (240, 4.4, 5.1, 1.0),
            (280, 0.0, 0.0, 1.0),
        ];
        let closing =
            [(45, 8.7, 11.8, 0.842), (90, 17.5, 33.6, 0.624), (135, 24.8, 67.1, 0.344), (180, 29.3, 110.8, 0.0)];
        let mut leaving = after(&Swing::central(), 300);
        assert!(leaving.at_rest() && !leaving.is_closing());
        leaving.close();
        for (start, table) in [(Swing::central(), &opening[..]), (leaving, &closing[..])] {
            for (ms, top, bottom, seen) in table {
                let swing = after(&start, *ms);
                assert!((swing.shown() - seen).abs() < 0.01, "{ms} ms: rõ {}, cần {seen}", swing.shown());
                let flip = Flip::swung(TALL, Hinge::Middle, &swing, true);
                let (above, below) = drawn(&flip);
                assert!((above - top).abs() < 0.5 && (below - bottom).abs() < 0.5, "{ms} ms: vẽ {above} {below}");
                let rows = flip.rows(0.0);
                let first = rows.iter().map(|row| row.1).min().unwrap() as f32 - 10.0;
                let last = 630.0 - rows.iter().map(|row| row.1 + row.3).max().unwrap() as f32;
                assert!((-0.01..1.5).contains(&(first - top)), "{ms} ms: kính bắt đầu {first}, bảng {top}");
                assert!((-0.5..1.5).contains(&(last - bottom)), "{ms} ms: kính hết {last}, bảng {bottom}");
            }
        }
    }

    #[test]
    fn the_other_sheets_keep_their_pace() {
        let swing = after(&Swing::new(14.0, 21.0), 100);
        let pose = swing.pose();
        let near = |a: f32, b: f32| (a - b).abs() < 0.002;
        assert!(near(pose.lean, 0.1452) && near(pose.size, 0.971) && near(pose.seen, 0.4565), "{pose:?}");
        let mut swing = after(&swing, 400);
        swing.close();
        let pose = after(&swing, 100).pose();
        assert!(near(pose.lean, 0.1409) && near(pose.size, 0.9789) && near(pose.seen, 0.5435), "{pose:?}");
    }

    #[test]
    fn turning_back_half_way_does_not_jump() {
        let mut swing = turned(Swing::new(14.0, 21.0), 0.08);
        let before = swing.pose();
        assert!(before.lean > 0.1);
        swing.close();
        assert_eq!(swing.pose(), before);
        let mut swing = turned(swing, 0.05);
        let before = swing.pose();
        swing.open();
        assert_eq!(swing.pose(), before);
        assert_eq!(turned(swing, 1.0).pose(), LEVEL);
    }

    #[test]
    fn nothing_is_drawn_outside_a_sheet_that_is_still_unrolling() {
        for hinge in [Hinge::Top, Hinge::Bottom] {
            let mut swing = Swing::new(14.0, 23.0);
            assert!((0..6).all(|_| swing.step(1.0 / 144.0, true)));
            let flip = Flip::swung(WHOLE, hinge, &swing, false);
            let mut canvas = Pixmap::new(120, 100).unwrap();
            render::fill(&mut canvas.as_mut(), WHOLE, 0.0, Color::WHITE, 1.0);
            flip.paint(&mut canvas.as_mut(), 12.0, 0.6, 1.0);
            let r = flip.rect();
            assert!(r.h > 10.0 && r.h < 60.0, "{r:?}");
            for y in (0..100).filter(|y| (*y as f32) < r.y || *y as f32 >= r.y + r.h) {
                assert!((0..120).all(|x| canvas.pixel(x, y).unwrap().alpha() == 0), "{hinge:?} hàng {y}");
            }
        }
    }

    #[test]
    fn blur_is_never_seen_without_the_glass_over_it() {
        for (hinge, fades) in [(Hinge::Top, false), (Hinge::Bottom, false), (Hinge::Top, true), (Hinge::Middle, true)] {
            let mut swing = Swing::new(14.0, 23.0);
            let mut areas = Vec::new();
            for closing in [false, true] {
                if closing {
                    swing.close();
                }
                while swing.step(1.0 / 144.0, true) {
                    let flip = Flip::swung(WHOLE, hinge, &swing, fades);
                    let mut canvas = Pixmap::new(120, 100).unwrap();
                    flip.paint(&mut canvas.as_mut(), 12.0, 0.6, 1.0);
                    for (x, y, w, h) in flip.rows(12.0) {
                        for (px, py) in [(x, y), (x + w / 2, y + h / 2), (x + w - 1, y + h - 1)] {
                            let seen = canvas.pixel(px as u32, py as u32).unwrap().alpha();
                            assert!(seen >= 100, "{hinge:?} {fades}: chỗ {px},{py} chỉ {seen}");
                        }
                    }
                    areas.push(area(&flip.rows(12.0)));
                }
            }
            assert!(fades || areas[0] < 1500 && areas[areas.len() - 1] < 1500, "{areas:?}");
            assert!(!fades || areas.iter().all(|area| *area > 5000), "{areas:?}");
        }
    }

    #[test]
    fn it_fades_at_an_even_pace_when_it_closes() {
        let mut swing = turned(Swing::new(14.0, 23.0), 1.0);
        swing.close();
        for (time, left) in [(0.05, 0.75), (0.1, 0.5), (0.15, 0.25)] {
            let shown = turned(swing.clone(), time).shown();
            assert!((shown - left).abs() < 0.03, "{shown} lúc {time}");
        }
        assert!(turned(swing, 0.21).is_gone());
    }

    #[test]
    fn it_swings_open_from_its_hinge() {
        for hinge in [Hinge::Top, Hinge::Bottom] {
            let steps: Vec<i32> = (0..=10).map(|step| area(&at(hinge, step as f32 / 10.0).rows(12.0))).collect();
            assert!(steps.windows(2).all(|pair| pair[0] < pair[1]), "{steps:?}");
            assert!(steps[0] > 100 * 80 / 2 && steps[10] > 7700);
            let rows = at(hinge, 0.5).rows(12.0);
            let (first, last) = (rows[0], rows[rows.len() - 1]);
            assert!((first.1 - if hinge == Hinge::Top { 10 } else { 89 }).abs() < 3);
            let widest = rows.iter().max_by_key(|row| row.2).unwrap();
            assert!((widest.1 - first.1).abs() < (last.1 - first.1).abs());
        }
    }

    #[test]
    fn it_is_exact_at_the_end_and_blur_stays_inside() {
        let draw = |hinge, shown| {
            let mut canvas = Pixmap::new(120, 100).unwrap();
            render::fill(&mut canvas.as_mut(), WHOLE, 0.0, Color::WHITE, 1.0);
            at(hinge, shown).paint(&mut canvas.as_mut(), 0.0, 1.0, 1.0);
            canvas
        };
        for hinge in [Hinge::Top, Hinge::Bottom] {
            let (middle, end) = (draw(hinge, 0.5), draw(hinge, 1.0));
            assert!(end.pixel(10, 10).unwrap().alpha() == 255 && end.pixel(109, 89).unwrap().alpha() == 255);
            let rows = at(hinge, 0.5).rows(0.0);
            for (x, y, w, h) in rows {
                for (px, py) in [(x, y), (x + w - 1, y + h - 1)] {
                    assert!(middle.pixel(px as u32, py as u32).unwrap().alpha() > 200, "{px},{py} trống");
                }
            }
            assert_eq!(middle.pixel(5, 50).unwrap().alpha(), 0);
        }
    }

    #[test]
    fn text_below_a_growing_sheet_stays_hidden() {
        let mut canvas = Pixmap::new(120, 100).unwrap();
        canvas.fill(Color::WHITE);
        let growing = Flip { whole: Rect { h: 40.0, ..WHOLE }, calm: 0.2, ..at(Hinge::Top, 1.0) };
        growing.paint(&mut canvas.as_mut(), 0.0, 0.0, 1.0);
        let seen = |y| canvas.pixel(60, y).unwrap().alpha();
        assert!(seen(20) > seen(45) && seen(45) > 0 && seen(60) == 0);
    }

    #[test]
    fn a_kept_picture_tilts_into_the_same_pixels_without_being_drawn_again() {
        let whole = Rect { x: 11.0, y: 7.0, w: 310.0, h: 240.0 };
        let content = |canvas: &mut PixmapMut| {
            for line in 0..11 {
                let at = Rect { x: 20.0 + line as f32, y: 12.0 + 21.0 * line as f32, w: 250.0, h: 9.0 };
                render::fill(canvas, at, 4.0, tiny_skia::Color::from_rgba8(200, 90 + line * 9, 40, 210), 1.0);
            }
        };
        for hinge in [Hinge::Top, Hinge::Bottom, Hinge::Middle] {
            let (still, mut drawn) = (RefCell::new(None), 0);
            for turn in [0.0, 0.2, 0.55, 0.9, 1.0] {
                let flip = Flip::new(whole, hinge, AFAR.toward(FLAT, turn, turn));
                let (mut plain, mut kept) = (Pixmap::new(340, 260).unwrap(), Pixmap::new(340, 260).unwrap());
                content(&mut plain.as_mut());
                flip.paint(&mut plain.as_mut(), 24.0, 0.43, 1.0);
                flip.paint_still((&still, true), &mut kept.as_mut(), (24.0, 0.43), 1.0, |canvas| {
                    drawn += 1;
                    content(canvas);
                });
                assert!(plain.data() == kept.data(), "{hinge:?} ở {turn} khác hình");
            }
            assert_eq!(drawn, 1, "{hinge:?}");
        }
    }
}
