use super::{Deed, Flap, Frame, ICON, MARGIN, PAD, control, tray::TICK};
use crate::{
    anim::{Fade, Spring},
    bar::Piece,
    glass::Row,
    glide::Glide,
    render::{self, ACCENT, Painter, TEXT},
    sheet::Sheet,
    status::Facts,
    view::Rect,
    world::Place,
};
use niri_shell_tongue::say;
use tiny_skia::PixmapMut;

const WIDTH: f32 = 372.0;
const TALLEST: f32 = 760.0;
const HEAD: f32 = 52.0;
const ROW: f32 = 56.0;
const FOOT: f32 = 10.0;
const SIDE: f32 = 10.0;
const TEXT_X: f32 = 38.0;
const CLOCK: f32 = 20.0;
const SETTINGS: &str = "ngay-gio";

#[derive(Debug)]
struct Entry {
    zone: String,
    city: String,
    shown: bool,
    clock: Fade<String>,
    about: Fade<String>,
}

impl Entry {
    fn new(place: &Place) -> Self {
        Self {
            zone: place.zone.clone(),
            city: place.city.clone(),
            shown: place.shown,
            clock: Fade::new(place.clock.clone()),
            about: Fade::new(place.about.clone()),
        }
    }

    fn follow(&mut self, place: &Place) {
        self.shown = place.shown;
        self.clock.set(place.clock.clone());
        self.about.set(place.about.clone());
    }

    fn at_rest(&self) -> bool {
        self.clock.amount() == 1.0 && self.about.amount() == 1.0
    }
}

#[derive(Debug)]
pub struct WorldFlap {
    frame: Frame,
    rows: Vec<Entry>,
    tick: Spring,
    glide: Glide,
    motion: bool,
}

fn row(index: usize) -> Rect {
    Rect { x: MARGIN + SIDE, y: MARGIN + HEAD + ROW * index as f32, w: WIDTH - SIDE * 2.0, h: ROW }
}

fn gear() -> Rect {
    Rect { x: MARGIN + WIDTH - PAD - 24.0, y: MARGIN + 14.0, w: 28.0, h: 28.0 }
}

impl WorldFlap {
    pub fn new(places: &[Place], motion: bool) -> Self {
        let mut flap = Self {
            frame: Frame::new(WIDTH, HEAD + ROW * places.len() as f32 + FOOT, motion),
            rows: places.iter().map(Entry::new).collect(),
            tick: Spring::new(0.0, 18.0),
            glide: Glide::default(),
            motion,
        };
        flap.follow_tick();
        flap.tick.snap();
        flap
    }

    fn set(&mut self, places: &[Place]) {
        let mut old = std::mem::take(&mut self.rows);
        for place in places {
            let known = old.iter().position(|row| row.zone == place.zone);
            let mut row = known.map_or_else(|| Entry::new(place), |at| old.swap_remove(at));
            row.follow(place);
            self.rows.push(row);
        }
        self.frame.set_height(HEAD + ROW * places.len() as f32 + FOOT);
        self.follow_tick();
    }

    fn follow_tick(&mut self) {
        if let Some(shown) = self.rows.iter().position(|row| row.shown) {
            self.tick.to(row(shown).y);
        }
    }

    fn row_at(&self, x: f32, y: f32) -> Option<usize> {
        (0..self.rows.len()).find(|index| row(*index).has(x, y))
    }

    fn paint_row(&self, painter: &Painter, canvas: &mut PixmapMut, entry: &Entry, place: Rect, scale: f32) {
        let (x, right) = (place.x + TEXT_X, place.x + place.w - 14.0);
        let clock_x = right - painter.measure(&entry.clock.now, CLOCK);
        painter.changing(canvas, &entry.clock, (clock_x, place.y + ROW / 2.0 + 7.0), CLOCK, (TEXT, 1.0), scale);
        let city = render::shortened(painter, &entry.city, 14.0, clock_x - x - 10.0);
        painter.text(canvas, &city, (x, place.y + 24.0), 14.0, (TEXT, 1.0), scale);
        painter.changing(canvas, &entry.about, (x, place.y + 42.0), 11.5, (TEXT, 0.6), scale);
    }
}

impl Flap for WorldFlap {
    fn piece(&self) -> Piece {
        Piece::World
    }

    fn is_closing(&self) -> bool {
        self.frame.is_closing()
    }

    fn tell(&mut self, facts: &Facts) {
        self.set(&facts.world);
    }

    fn point(&mut self, at: Option<(f32, f32)>) -> Option<Deed> {
        let over = at.and_then(|(x, y)| {
            if gear().has(x, y) {
                return Some(gear());
            }
            let place = row(self.row_at(x, y)?);
            Some(Rect { y: place.y + 1.0, h: place.h - 2.0, ..place })
        });
        self.glide.aim(over.map(|spot| (spot, 14.0)));
        None
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Deed> {
        if gear().has(x, y) {
            return Some(Deed::Open(SETTINGS));
        }
        let entry = &self.rows[self.row_at(x, y)?];
        (!entry.shown).then(|| Deed::Front(entry.zone.clone()))
    }
}

impl Sheet for WorldFlap {
    fn size(&self) -> (f32, f32) {
        (WIDTH + MARGIN * 2.0, TALLEST)
    }

    fn step(&mut self, dt: f32) -> bool {
        let motion = self.motion;
        if !motion {
            self.tick.snap();
        }
        let mut moving = self.frame.step(dt) | self.glide.step(dt, motion) | self.tick.step(dt);
        for row in &mut self.rows {
            moving |= row.clock.step(dt, motion) | row.about.step(dt, motion);
        }
        moving
    }

    fn at_rest(&self) -> bool {
        self.frame.at_rest() && self.glide.at_rest() && self.tick.resting() && self.rows.iter().all(Entry::at_rest)
    }

    fn close(&mut self) {
        self.frame.close();
    }

    fn reopen(&mut self) {
        self.frame.reopen();
    }

    fn is_gone(&self) -> bool {
        self.frame.is_gone()
    }

    fn seen(&self) -> f32 {
        self.frame.seen()
    }

    fn plates(&self) -> Option<Vec<Row>> {
        Some(self.frame.plates())
    }

    fn takes_touch(&self) -> bool {
        true
    }

    fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        self.glide.paint(canvas, (0.0, 0.0), 0.08, scale);
        painter.text(canvas, say!("World Clock"), (MARGIN + PAD, MARGIN + 34.0), 16.0, (TEXT, 1.0), scale);
        let icon = Rect { x: gear().x + 6.0, y: gear().y + 6.0, w: ICON, h: ICON };
        painter.glyph(canvas, control::GEAR, icon, 0.9, scale);
        for (index, entry) in self.rows.iter().enumerate() {
            self.paint_row(painter, canvas, entry, row(index), scale);
        }
        if !self.rows.is_empty() {
            let at = Rect { x: row(0).x + 12.0, y: self.tick.value + (ROW - ICON) / 2.0, w: ICON, h: ICON };
            painter.tinted(canvas, TICK, at, (ACCENT, 1.0), scale);
        }
        self.frame.paint(painter, canvas, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::MOST;

    fn place(city: &str, clock: &str, shown: bool) -> Place {
        let (zone, about) = (format!("X/{city}"), format!("Today · {city}"));
        Place { zone, city: city.into(), clock: clock.into(), about, days: 0, shown }
    }

    fn three(chosen: usize) -> Vec<Place> {
        let places = [("New York", "20:04"), ("London", "01:04"), ("Tokyo", "10:04")];
        places.iter().enumerate().map(|(at, (city, clock))| place(city, clock, at == chosen)).collect()
    }

    fn facts(world: Vec<Place>) -> Facts {
        Facts { world, ..Facts::default() }
    }

    fn told(flap: &WorldFlap) -> Vec<(&str, &str)> {
        flap.rows.iter().map(|row| (row.city.as_str(), row.clock.now.as_str())).collect()
    }

    fn settled(mut flap: WorldFlap) -> WorldFlap {
        for _ in 0..200 {
            flap.step(1.0 / 60.0);
        }
        assert!(flap.at_rest());
        flap
    }

    fn click(flap: &mut WorldFlap, at: Rect) -> Option<Deed> {
        flap.click(at.x + at.w / 2.0, at.y + at.h / 2.0)
    }

    #[test]
    fn every_place_has_a_row_inside_the_panel() {
        for count in [1, 3, MOST] {
            let places: Vec<Place> = (0..count).map(|n| place(&format!("City {n}"), "01:04", n == 0)).collect();
            let flap = settled(WorldFlap::new(&places, true));
            let (panel, (width, height)) = (flap.frame.rect(), flap.size());
            assert_eq!(told(&flap).len(), count);
            assert!(panel.x + panel.w <= width && panel.y + panel.h <= height, "{count}: {panel:?}");
            for row in (0..count).map(|index| row(index)).chain([gear()]) {
                assert!(row.w > 0.0 && row.x >= panel.x && row.x + row.w <= panel.x + panel.w, "{row:?} {panel:?}");
                assert!(row.y >= panel.y && row.y + row.h <= panel.y + panel.h, "{row:?} {panel:?}");
            }
            assert!((1..count).all(|index| row(index).y >= row(index - 1).y + row(index - 1).h));
        }
    }

    #[test]
    fn a_click_puts_that_place_in_the_bar() {
        let mut flap = settled(WorldFlap::new(&three(0), true));
        let (first, last, gear) = (row(0), row(2), gear());
        assert_eq!(click(&mut flap, last), Some(Deed::Front("X/Tokyo".into())));
        assert_eq!(click(&mut flap, first), None);
        assert_eq!(click(&mut flap, gear), Some(Deed::Open("ngay-gio")));
    }

    #[test]
    fn the_tick_slides_to_the_place_in_the_bar() {
        let mut flap = settled(WorldFlap::new(&three(0), true));
        let from = flap.tick.value;
        flap.tell(&facts(three(2)));
        flap.step(1.0 / 60.0);
        let during = flap.tick.value;
        let flap = settled(flap);
        assert!(during > from && during < flap.tick.value);
        assert_eq!(flap.tick.value - from, row(2).y - row(0).y);
    }

    #[test]
    fn a_new_minute_fades_in_and_then_rests() {
        let mut flap = settled(WorldFlap::new(&three(0), true));
        let mut later = three(0);
        later[1].clock = "01:05".into();
        flap.tell(&facts(later));
        assert!(!flap.at_rest() && flap.step(1.0 / 60.0));
        let flap = settled(flap);
        assert_eq!(told(&flap)[1], ("London", "01:05"));
    }

    #[test]
    fn a_place_more_makes_the_panel_grow() {
        let mut flap = settled(WorldFlap::new(&three(0), true));
        let before = flap.frame.rect().h;
        let mut more = three(0);
        more.push(place("Seoul", "10:04", false));
        flap.tell(&facts(more));
        flap.step(1.0 / 60.0);
        let during = flap.frame.rect().h;
        let after = settled(flap).frame.rect().h;
        assert!(during > before && during < after);
        assert!((after - before - ROW).abs() < 0.5);
    }

    #[test]
    fn without_motion_it_is_simply_there() {
        let mut flap = WorldFlap::new(&three(0), false);
        flap.tell(&facts(three(2)));
        assert!(!flap.step(1.0 / 60.0) && flap.at_rest() && told(&flap).len() == 3);
        assert_eq!(flap.tick.value - row(2).y, WorldFlap::new(&three(0), false).tick.value - row(0).y);
    }
}
