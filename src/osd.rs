use crate::{
    anim::Spring,
    flip::{FLAT, Flip, Hinge, Swing, fades},
    glass::Row,
    render::{self, Painter, WHITE},
    sheet::Sheet,
    view::Rect,
};
use serde::{Deserialize, Serialize};
use tiny_skia::PixmapMut;

pub const WIDTH: f32 = 300.0;
pub const HEIGHT: f32 = 84.0;
const PILL: Rect = Rect { x: 14.0, y: 14.0, w: 272.0, h: 56.0 };
pub const ICON: f32 = 22.0;
const BAR: f32 = 6.0;
const ROUND: f32 = 0.45;
const WORDS: f32 = 0.6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Speaker,
    Mic,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub kind: Kind,
    pub percent: u32,
    pub muted: bool,
}

pub const ICONS: [&str; 10] = [
    "audio-volume-muted-symbolic",
    "audio-volume-low-symbolic",
    "audio-volume-medium-symbolic",
    "audio-volume-high-symbolic",
    "microphone-sensitivity-muted-symbolic",
    "microphone-sensitivity-low-symbolic",
    "microphone-sensitivity-medium-symbolic",
    "microphone-sensitivity-high-symbolic",
    "display-brightness-symbolic",
    "keyboard-brightness-symbolic",
];

impl Level {
    pub fn icon(&self) -> &'static str {
        let step = if self.muted { 0 } else { (self.percent * 3).div_ceil(100).min(3) as usize };
        ICONS[step + if self.kind == Kind::Mic { 4 } else { 0 }]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gauge {
    icon: &'static str,
    percent: u32,
    faint: bool,
}

impl Gauge {
    pub fn light(percent: u32) -> Self {
        Self { icon: ICONS[8], percent, faint: false }
    }

    pub fn keys(percent: u32) -> Self {
        Self { icon: ICONS[9], percent, faint: percent == 0 }
    }

    fn share(self) -> f32 {
        self.percent as f32 / 100.0
    }
}

impl From<Level> for Gauge {
    fn from(level: Level) -> Self {
        Self { icon: level.icon(), percent: level.percent, faint: level.muted }
    }
}

#[derive(Debug)]
pub struct Osd {
    gauge: Gauge,
    before: Option<&'static str>,
    open: Swing,
    bar: Spring,
    swap: Spring,
    voice: Spring,
    motion: bool,
}

impl Osd {
    pub fn new(gauge: Gauge, motion: bool) -> Self {
        Self {
            gauge,
            before: None,
            open: Swing::new(16.0, 21.0),
            bar: Spring::new(gauge.share(), 28.0),
            swap: Spring::new(1.0, 26.0),
            voice: Spring::new(f32::from(!gauge.faint), 24.0),
            motion,
        }
    }

    pub fn show(&mut self, gauge: Gauge) {
        if gauge.icon != self.gauge.icon {
            self.before = Some(self.gauge.icon);
            self.swap = Spring::new(0.0, 26.0);
            self.swap.to(1.0);
        }
        self.gauge = gauge;
        self.open.open();
        self.bar.to(gauge.share());
        self.voice.to(f32::from(!gauge.faint));
    }

    pub fn shown(&self) -> f32 {
        self.open.shown()
    }

    fn pill(&self) -> (Rect, f32) {
        if fades() {
            return (PILL, 1.0);
        }
        let grown = self.open.shown();
        let grown = grown * grown * (3.0 - 2.0 * grown);
        let share = |from: f32, to: f32| ((grown - from) / (to - from)).clamp(0.0, 1.0);
        let h = PILL.h * share(0.0, ROUND);
        let w = h + (PILL.w - PILL.h) * share(ROUND / 2.0, 1.0);
        let (x, y) = (PILL.x + (PILL.w - w) / 2.0, PILL.y + (PILL.h - h) / 2.0);
        (Rect { x, y, w, h }, share(WORDS, 1.0))
    }

    fn sheet(&self) -> Flip {
        let (pill, _) = self.pill();
        if fades() { Flip::swung(pill, Hinge::Bottom, &self.open, true) } else { Flip::new(pill, Hinge::Bottom, FLAT) }
    }

    pub fn bar(&self) -> f32 {
        self.bar.value.clamp(0.0, 1.0)
    }

    pub fn icons(&self) -> [(Option<&'static str>, f32); 2] {
        let new = self.swap.value.clamp(0.0, 1.0);
        [(self.before, 1.0 - new), (Some(self.gauge.icon), new)]
    }
}

impl Sheet for Osd {
    fn size(&self) -> (f32, f32) {
        (WIDTH, HEIGHT)
    }

    fn step(&mut self, dt: f32) -> bool {
        let mut moving = self.open.step(dt, self.motion);
        for spring in [&mut self.bar, &mut self.swap, &mut self.voice] {
            if !self.motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        }
        if self.swap.resting() {
            self.before = None;
        }
        moving
    }

    fn at_rest(&self) -> bool {
        self.open.at_rest() && [&self.bar, &self.swap, &self.voice].into_iter().all(Spring::resting)
    }

    fn close(&mut self) {
        self.open.close();
    }

    fn is_gone(&self) -> bool {
        self.open.is_gone()
    }

    fn seen(&self) -> f32 {
        self.open.shown()
    }

    fn plates(&self) -> Option<Vec<Row>> {
        Some(self.sheet().rows(self.pill().0.h / 2.0))
    }

    fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let (pill, words) = self.pill();
        let middle = pill.y + pill.h / 2.0;
        let icon = Rect { x: pill.x + 20.0, y: middle - ICON / 2.0, w: ICON, h: ICON };
        for (name, seen) in self.icons() {
            if let Some(name) = name {
                painter.glyph(canvas, name, icon, seen * words, scale);
            }
        }

        let number = format!("{}", (self.bar() * 100.0).round());
        let widest = painter.measure("100", 14.0);
        let right = pill.x + pill.w - 22.0;
        let faded = 0.35 + 0.65 * self.voice.value.clamp(0.0, 1.0);
        let at = (right - painter.measure(&number, 14.0), middle + 5.0);
        painter.text(canvas, &number, at, 14.0, (render::TEXT, faded * words), scale);

        let start = icon.x + ICON + 14.0;
        let track = Rect { x: start, y: middle - BAR / 2.0, w: (right - widest - 14.0 - start).max(0.0), h: BAR };
        render::fill(canvas, track, BAR / 2.0, render::rgba(WHITE, 0.16 * words), scale);
        let filled = Rect { w: track.w * self.bar(), ..track };
        render::fill(canvas, filled, BAR / 2.0, render::rgba(WHITE, faded * words), scale);
        self.sheet().paint(canvas, pill.h / 2.0, painter.tint, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(kind: Kind, percent: u32, muted: bool) -> Level {
        Level { kind, percent, muted }
    }

    fn settle(osd: &mut Osd) {
        for _ in 0..400 {
            if !osd.step(1.0 / 60.0) {
                return;
            }
        }
        panic!("không đứng yên");
    }

    #[test]
    fn icon_follows_the_level_like_gnome() {
        let icon = |percent, muted| level(Kind::Speaker, percent, muted).icon();
        assert_eq!(icon(0, false), "audio-volume-muted-symbolic");
        assert_eq!(icon(80, true), "audio-volume-muted-symbolic");
        assert_eq!(icon(33, false), "audio-volume-low-symbolic");
        assert_eq!(icon(34, false), "audio-volume-medium-symbolic");
        assert_eq!(icon(67, false), "audio-volume-high-symbolic");
        assert_eq!(level(Kind::Mic, 100, false).icon(), "microphone-sensitivity-high-symbolic");
        assert_eq!(Gauge::light(40).icon, "display-brightness-symbolic");
    }

    #[test]
    fn opens_from_nothing_and_leaves_to_nothing() {
        let mut osd = Osd::new(level(Kind::Speaker, 50, false).into(), true);
        assert!(osd.shown() < 0.01);
        osd.step(1.0 / 60.0);
        assert!(osd.shown() > 0.0 && osd.shown() < 1.0);
        settle(&mut osd);
        assert!(osd.shown() == 1.0 && !osd.is_gone());
        osd.close();
        osd.step(0.05);
        assert!(osd.shown() < 1.0 && !osd.is_gone());
        settle(&mut osd);
        assert!(osd.is_gone());
    }

    #[test]
    fn bar_glides_to_the_new_level_and_reopens() {
        let mut osd = Osd::new(level(Kind::Speaker, 50, false).into(), true);
        assert_eq!(osd.bar(), 0.5);
        settle(&mut osd);
        osd.close();
        osd.step(1.0 / 60.0);
        osd.show(level(Kind::Speaker, 90, false).into());
        osd.step(1.0 / 60.0);
        assert!(osd.bar() > 0.5 && osd.bar() < 0.9);
        settle(&mut osd);
        assert!((osd.bar() - 0.9).abs() < 0.001 && osd.shown() == 1.0);
    }

    #[test]
    fn icons_cross_fade_when_the_level_crosses_a_step() {
        let mut osd = Osd::new(level(Kind::Speaker, 60, false).into(), true);
        settle(&mut osd);
        assert_eq!(osd.icons(), [(None, 0.0), (Some("audio-volume-medium-symbolic"), 1.0)]);
        osd.show(level(Kind::Speaker, 70, false).into());
        osd.step(1.0 / 60.0);
        let [(old, fading), (new, coming)] = osd.icons();
        assert_eq!((old, new), (Some("audio-volume-medium-symbolic"), Some("audio-volume-high-symbolic")));
        assert!(fading > 0.0 && coming > 0.0 && (fading + coming - 1.0).abs() < 0.001);
    }

    fn walk(osd: &mut Osd) -> Vec<(Rect, f32)> {
        let mut seen = vec![osd.pill()];
        while osd.step(1.0 / 144.0) {
            seen.push(osd.pill());
        }
        seen
    }

    fn is_smooth(path: &[(Rect, f32)]) -> bool {
        path.windows(2).all(|pair| {
            let [(before, dim), (after, bright)] = [pair[0], pair[1]];
            (after.w - before.w).abs() < 26.0 && (after.h - before.h).abs() < 12.0 && (bright - dim).abs() < 0.2
        })
    }

    #[test]
    fn it_grows_and_shrinks_as_a_whole_pill_around_its_middle() {
        let mut osd = Osd::new(level(Kind::Speaker, 50, false).into(), true);
        let opening = walk(&mut osd);
        assert_eq!(osd.pill(), (PILL, 1.0));
        osd.close();
        let closing = walk(&mut osd);
        for (pill, words) in opening.iter().chain(&closing) {
            assert!((pill.x + pill.w / 2.0 - (PILL.x + PILL.w / 2.0)).abs() < 0.01, "{pill:?}");
            assert!((pill.y + pill.h / 2.0 - (PILL.y + PILL.h / 2.0)).abs() < 0.01, "{pill:?}");
            assert!(pill.w >= pill.h - 0.01, "{pill:?}");
            assert!(*words == 0.0 || pill.w > 150.0, "chữ hiện khi viên còn hẹp {pill:?}");
        }
        assert!(opening[0].0.h < 14.0 && closing[closing.len() - 1].0.h < 14.0);
        assert!(is_smooth(&opening) && is_smooth(&closing));
    }

    #[test]
    fn a_key_pressed_while_it_leaves_turns_it_around_without_a_jump() {
        let mut osd = Osd::new(level(Kind::Speaker, 50, false).into(), true);
        walk(&mut osd);
        osd.close();
        let mut path: Vec<_> = (0..14).map(|_| (osd.step(1.0 / 144.0), osd.pill()).1).collect();
        osd.show(level(Kind::Speaker, 60, false).into());
        path.extend(walk(&mut osd));
        assert!(is_smooth(&path), "{path:?}");
        assert_eq!(osd.pill(), (PILL, 1.0));
    }

    #[test]
    fn without_motion_it_jumps_to_the_end() {
        let mut osd = Osd::new(level(Kind::Speaker, 50, false).into(), false);
        assert!(!osd.step(1.0 / 60.0) && osd.shown() == 1.0);
        osd.show(level(Kind::Speaker, 10, false).into());
        assert!(!osd.step(1.0 / 60.0) && (osd.bar() - 0.1).abs() < 0.001);
    }
}
