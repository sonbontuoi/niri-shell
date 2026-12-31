use super::{
    BACK, Deed, Flap, Frame, ICON, MARGIN, NEXT_PAGE,
    inbox::{self, Inbox},
};
use crate::{
    anim::{Fade, Spring, clear},
    bar::Piece,
    calendar::{self, Lunar},
    flip::Still,
    glass::Row,
    glide::Glide,
    render::{self, ACCENT, LIT, Painter, RED, TEXT, WHITE, rgba},
    sheet::Sheet,
    status::Facts,
    view::Rect,
};
use chrono::{Datelike, NaiveDate};
use niri_shell_tongue::say;
use std::cell::RefCell;
use tiny_skia::PixmapMut;

const PAD: f32 = 18.0;
const LEFT: f32 = MARGIN + inbox::WIDTH;
const CELL: (f32, f32) = (46.0, 42.0);
const WIDTH: f32 = PAD * 2.0 + CELL.0 * 7.0;
const HEAD: f32 = 74.0;
const TITLE: f32 = 40.0;
const NAMES: f32 = 22.0;
const FOOT: f32 = 46.0;
const HEIGHT: f32 = HEAD + TITLE + NAMES + CELL.1 * 6.0 + FOOT;
const TURN: f32 = 15.0;
const SWEEP: f32 = 0.3;
const BLINK: f32 = 0.25;

type Date = (NaiveDate, Lunar, bool);

#[derive(Debug)]
pub struct CalendarFlap {
    frame: Frame,
    inbox: Inbox,
    today: NaiveDate,
    chosen: NaiveDate,
    month: i32,
    slide: Spring,
    known: Vec<(i32, Vec<Date>)>,
    about: Fade<String>,
    mark: [Spring; 2],
    over: Option<usize>,
    still: Still,
    glide: Glide,
    motion: bool,
}

fn index(date: NaiveDate) -> i32 {
    date.year() * 12 + date.month0() as i32
}

fn first_of(month: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(month.div_euclid(12), month.rem_euclid(12) as u32 + 1, 1).unwrap_or_default()
}

fn cell(place: usize) -> Rect {
    let (column, row) = ((place % 7) as f32, (place / 7) as f32);
    let top = MARGIN + HEAD + TITLE + NAMES;
    Rect { x: LEFT + PAD + CELL.0 * column, y: top + CELL.1 * row, w: CELL.0, h: CELL.1 }
}

fn middle(painter: &Painter, text: &str, size: f32, at: Rect) -> f32 {
    at.x + (at.w - painter.measure(text, size)) / 2.0
}

impl CalendarFlap {
    pub fn new(today: NaiveDate, facts: &Facts, motion: bool) -> Self {
        let mut flap = Self {
            frame: Frame::new(inbox::WIDTH + WIDTH, HEIGHT, motion),
            inbox: Inbox::new(HEIGHT, motion),
            today,
            chosen: today,
            month: index(today),
            slide: Spring::new(0.0, TURN),
            known: Vec::new(),
            about: Fade::new(String::new()),
            mark: [Spring::new(0.0, 24.0); 2],
            over: None,
            still: RefCell::default(),
            glide: Glide::default(),
            motion,
        };
        flap.about = Fade::new(flap.words());
        flap.learn();
        flap.inbox.tell(facts);
        flap.follow_mark();
        flap.mark.iter_mut().for_each(Spring::snap);
        flap
    }

    pub fn set_today(&mut self, today: NaiveDate) {
        if self.today == today {
            return;
        }
        let old = std::mem::replace(&mut self.today, today);
        if self.chosen == old {
            self.choose(today);
        }
    }

    pub fn month_shown(&self) -> (i32, u32) {
        let first = first_of(self.month);
        (first.year(), first.month())
    }

    fn choose(&mut self, date: NaiveDate) {
        self.chosen = date;
        self.about.set(self.words());
        self.turn_to(index(date));
    }

    fn turn_to(&mut self, month: i32) {
        self.slide.shift((self.month - month) as f32);
        self.month = month;
        if self.slide.value.abs() > 1.0 {
            self.slide = Spring::new(self.slide.value.signum(), TURN);
        }
        self.slide.to(0.0);
        self.learn();
        self.follow_mark();
    }

    fn learn(&mut self) {
        let wanted: Vec<i32> = self.pages().into_iter().map(|(month, _)| month).chain([self.month]).collect();
        self.known.retain(|(month, _)| wanted.contains(month));
        for month in wanted {
            if self.known.iter().all(|(known, _)| *known != month) {
                let days = calendar::weeks(first_of(month)).into_iter();
                let days = days.map(|date| (date, calendar::lunar(date), calendar::feast(date).is_some()));
                self.known.push((month, days.collect()));
            }
        }
    }

    fn follow_mark(&mut self) {
        let days = calendar::weeks(first_of(self.month));
        if let Some(place) = days.iter().position(|date| *date == self.chosen) {
            let at = cell(place);
            self.mark[0].to(at.x);
            self.mark[1].to(at.y);
        }
    }

    fn pages(&self) -> Vec<(i32, f32)> {
        let low = self.slide.value.floor();
        let pages = [low, low + 1.0].map(|step| (self.month + step as i32, step - self.slide.value));
        pages.into_iter().filter(|(_, away)| away.abs() < 1.0).collect()
    }

    fn turned(&self, month: i32, column: usize) -> f32 {
        let (way, column) = (self.slide.value, column as f32 / 6.0);
        let done = 1.0 - way.abs().min(1.0);
        let turn = SWEEP * if way < 0.0 { column } else { 1.0 - column };
        if month == self.month {
            ((done - (1.0 - SWEEP - BLINK) - turn) / BLINK).clamp(0.0, 1.0)
        } else {
            (1.0 - (done - turn) / BLINK).clamp(0.0, 1.0)
        }
    }

    pub fn about(&self) -> &str {
        &self.about.now
    }

    fn words(&self) -> String {
        let lunar = calendar::lunar(self.chosen);
        let year = calendar::year_name(lunar.year);
        let day = match lunar.leap {
            true => say!("Lunar {}/{} leap, {}", lunar.day, lunar.month, year),
            false => say!("Lunar {}/{}, {}", lunar.day, lunar.month, year),
        };
        calendar::feast(self.chosen).map_or(day.clone(), |feast| format!("{day} · {feast}"))
    }

    fn arrow(&self, way: i32) -> Rect {
        let right = LEFT + WIDTH - PAD;
        let x = if way < 0 { right - 68.0 } else { right - 32.0 };
        Rect { x, y: MARGIN + HEAD + 2.0, w: 32.0, h: 32.0 }
    }

    fn title(&self) -> Rect {
        Rect { x: LEFT + PAD - 4.0, y: MARGIN + HEAD + 2.0, w: 180.0, h: 32.0 }
    }

    fn target(&self, x: f32, y: f32) -> Option<usize> {
        let spots = (0..42).map(cell).chain([self.arrow(-1), self.arrow(1), self.title()]);
        spots.into_iter().position(|spot| spot.has(x, y))
    }

    fn is_still(&self) -> bool {
        self.inbox.at_rest()
            && self.glide.at_rest()
            && self.about.amount() == 1.0
            && std::iter::once(&self.slide).chain(&self.mark).all(Spring::resting)
    }

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        std::iter::once(&mut self.slide).chain(&mut self.mark)
    }

    fn paint_head(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let (x, y) = (LEFT + PAD + 4.0, MARGIN);
        let weekday = calendar::written(|form| self.today.format(form).to_string(), "%A", "%A");
        painter.text(canvas, &weekday, (x, y + 28.0), 12.5, (TEXT, 0.6), scale);
        let date = calendar::written(|form| self.today.format(form).to_string(), "%B %-d, %Y", "%-d tháng %-m, %Y");
        painter.text(canvas, &date, (x, y + 54.0), 20.0, (TEXT, 1.0), scale);

        let title = self.title();
        self.glide.paint(canvas, (0.0, 0.0), 0.11, scale);
        for (month, away) in self.pages() {
            let name = calendar::written(|form| first_of(month).format(form).to_string(), "%B %Y", "Tháng %-m, %Y");
            let at = (x, title.y + 21.0);
            painter.text(canvas, &name, at, 14.0, (TEXT, clear(away)), scale);
        }
        for (way, icon) in [(-1, BACK), (1, NEXT_PAGE)] {
            let at = self.arrow(way);
            render::fill(canvas, at, 16.0, rgba(WHITE, 0.05), scale);
            let icon_at = Rect { x: at.x + 8.0, y: at.y + 8.0, w: ICON, h: ICON };
            painter.glyph(canvas, icon, icon_at, 0.9, scale);
        }

        for (column, name) in
            [say!("Mon"), say!("Tue"), say!("Wed"), say!("Thu"), say!("Fri"), say!("Sat"), say!("Sun")]
                .into_iter()
                .enumerate()
        {
            let at = cell(column);
            let color = if column == 6 { RED } else { TEXT };
            painter.text(canvas, name, (middle(painter, name, 10.5, at), at.y - 7.0), 10.5, (color, 0.5), scale);
        }
    }

    fn paint_days(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let current = 1.0 - self.slide.value.abs().min(1.0);
        if calendar::weeks(first_of(self.month)).contains(&self.chosen) && self.chosen != self.today {
            let mark = Rect { x: self.mark[0].value, y: self.mark[1].value, w: CELL.0, h: CELL.1 };
            render::outline(canvas, inset(mark), 12.0, 1.4, rgba(ACCENT, 0.8 * current), scale);
        }
        for (month, _) in self.pages() {
            let Some((_, days)) = self.known.iter().find(|(known, _)| *known == month) else { continue };
            for (place, (date, lunar, feast)) in days.iter().enumerate() {
                let at = cell(place);
                let ours = if index(*date) == month { 1.0 } else { 0.3 };
                let seen = self.turned(month, place % 7);
                let is_today = *date == self.today;
                if is_today {
                    render::pane(canvas, inset(at), 12.0, LIT, ours * seen, scale);
                }
                let color = match () {
                    () if is_today => WHITE,
                    () if *feast || place % 7 == 6 => RED,
                    () => TEXT,
                };
                let number = date.day().to_string();
                let number_at = (middle(painter, &number, 14.0, at), at.y + 19.0);
                painter.text(canvas, &number, number_at, 14.0, (color, ours * seen), scale);
                let starts = lunar.day == 1;
                let small = if starts { format!("1/{}", lunar.month) } else { lunar.day.to_string() };
                let color = if starts && !is_today {
                    ACCENT
                } else if is_today {
                    WHITE
                } else {
                    TEXT
                };
                let strong = if starts || lunar.day == 15 || is_today { 0.85 } else { 0.45 };
                let small_at = (middle(painter, &small, 9.5, at), at.y + 33.0);
                painter.text(canvas, &small, small_at, 9.5, (color, strong * ours * seen), scale);
            }
        }
    }
}

fn inset(at: Rect) -> Rect {
    Rect { x: at.x + 3.0, y: at.y + 1.5, w: at.w - 6.0, h: at.h - 3.0 }
}

impl Flap for CalendarFlap {
    fn piece(&self) -> Piece {
        Piece::Clock
    }

    fn is_closing(&self) -> bool {
        self.frame.is_closing()
    }

    fn tell(&mut self, facts: &Facts) {
        self.still.take();
        self.inbox.tell(facts);
        self.set_today(chrono::Local::now().date_naive());
    }

    fn point(&mut self, at: Option<(f32, f32)>) -> Option<Deed> {
        self.inbox.point(at.filter(|(x, _)| *x < LEFT));
        self.over = at.and_then(|(x, y)| self.target(x, y));
        self.glide.aim(self.over.map(|place| match place {
            42 => (self.arrow(-1), 16.0),
            43 => (self.arrow(1), 16.0),
            44 => (self.title(), 10.0),
            place => (cell(place), 14.0),
        }));
        None
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Deed> {
        if x < LEFT {
            return self.inbox.click(x, y);
        }
        match self.target(x, y)? {
            42 => self.turn_to(self.month - 1),
            43 => self.turn_to(self.month + 1),
            44 => self.choose(self.today),
            place => {
                if let Some(date) = calendar::weeks(first_of(self.month)).get(place) {
                    self.choose(*date);
                }
            }
        }
        None
    }

    fn wheel(&mut self, x: f32, y: f32, distance: f32) -> bool {
        x < LEFT && (self.inbox.wheel(x, y, distance) || x >= 0.0)
    }

    fn scroll(&mut self, _: f32, _: f32, down: bool) -> Option<Deed> {
        self.turn_to(self.month + if down { 1 } else { -1 });
        None
    }
}

impl Sheet for CalendarFlap {
    fn size(&self) -> (f32, f32) {
        (inbox::WIDTH + WIDTH + MARGIN * 2.0, HEIGHT + MARGIN * 2.0)
    }

    fn step(&mut self, dt: f32) -> bool {
        let motion = self.motion;
        let turning = self.frame.step(dt);
        let mut moving = self.inbox.step(dt) | self.about.step(dt, motion) | self.glide.step(dt, motion);
        for spring in self.springs() {
            if !motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        }
        if moving || !turning {
            self.still.take();
        }
        moving || turning
    }

    fn at_rest(&self) -> bool {
        self.frame.at_rest() && self.is_still()
    }

    fn measure(&mut self, painter: &Painter, _: f32) {
        self.inbox.measure(painter);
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
        self.frame.paint_still((&self.still, self.is_still()), painter, canvas, scale, |canvas| {
            self.inbox.paint_list(painter, canvas, scale);
            self.inbox.paint(painter, canvas, scale);
            let line = Rect { x: LEFT, y: MARGIN + 18.0, w: 1.0, h: HEIGHT - 36.0 };
            render::fill(canvas, line, 0.5, rgba(WHITE, 0.08), scale);
            self.paint_head(painter, canvas, scale);
            self.paint_days(painter, canvas, scale);

            let line = Rect { x: LEFT + PAD, y: MARGIN + HEIGHT - FOOT + 4.0, w: WIDTH - PAD * 2.0, h: 1.0 };
            render::fill(canvas, line, 0.5, rgba(WHITE, 0.1), scale);
            let amount = self.about.amount();
            let old = self.about.before.as_ref().map(|text| (text, clear(amount)));
            for (text, opacity) in old.into_iter().chain([(&self.about.now, clear(1.0 - amount))]) {
                let at = (LEFT + PAD + 4.0, MARGIN + HEIGHT - 16.0);
                painter.text(canvas, text, at, 12.0, (TEXT, 0.8 * opacity), scale);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn settled(mut flap: CalendarFlap) -> CalendarFlap {
        flap.measure(&Painter::default(), 1.0);
        for _ in 0..200 {
            flap.step(1.0 / 60.0);
        }
        assert!(flap.at_rest());
        flap
    }

    fn click(flap: &mut CalendarFlap, at: Rect) {
        assert_eq!(flap.click(at.x + at.w / 2.0, at.y + at.h / 2.0), None);
    }

    #[test]
    fn it_opens_on_today_and_fits_its_panel() {
        let flap = settled(CalendarFlap::new(day(2026, 12, 30), &Facts::default(), true));
        assert_eq!((flap.month_shown(), flap.chosen), ((2026, 12), day(2026, 12, 30)));
        let panel = flap.frame.rect();
        for at in (0..42).map(cell).chain([flap.arrow(-1), flap.arrow(1), flap.title()]) {
            assert!(at.x >= panel.x && at.x + at.w <= panel.x + panel.w && at.y >= panel.y);
            assert!(at.y + at.h <= panel.y + panel.h, "{at:?} {panel:?}");
        }
    }

    #[test]
    fn arrows_and_wheel_turn_the_months_and_the_title_comes_back() {
        let mut flap = settled(CalendarFlap::new(day(2026, 12, 30), &Facts::default(), true));
        let (next, back, title) = (flap.arrow(1), flap.arrow(-1), flap.title());
        click(&mut flap, next);
        assert_eq!(flap.month_shown(), (2027, 1));
        flap.step(1.0 / 60.0);
        assert_eq!(flap.pages().len(), 2);
        let mut flap = settled(flap);
        assert_eq!(flap.pages().len(), 1);
        click(&mut flap, back);
        flap.scroll(100.0, 200.0, false);
        assert_eq!(flap.month_shown(), (2026, 11));
        for _ in 0..30 {
            flap.scroll(100.0, 200.0, true);
        }
        click(&mut flap, title);
        assert_eq!(flap.month_shown(), (2026, 12));
        assert!(flap.pages().iter().all(|(_, away)| away.abs() <= 1.0));
    }

    #[test]
    fn the_old_month_is_gone_before_the_new_one_shows() {
        let mut flap = settled(CalendarFlap::new(day(2026, 12, 30), &Facts::default(), true));
        flap.scroll(0.0, 0.0, true);
        while flap.step(1.0 / 240.0) {
            assert!(flap.pages().iter().filter(|(_, away)| clear(*away) > 0.0).count() <= 1);
        }
    }

    #[test]
    fn choosing_a_day_tells_about_it() {
        let mut flap = settled(CalendarFlap::new(day(2027, 2, 1), &Facts::default(), true));
        click(&mut flap, cell(5));
        assert_eq!(flap.chosen, day(2027, 2, 6));
        assert_eq!(flap.about(), "Lunar 1/1, Đinh Mùi · Lunar New Year");
        click(&mut flap, cell(35));
        assert_eq!((flap.chosen, flap.month_shown()), (day(2027, 3, 8), (2027, 3)));
    }

    #[test]
    fn midnight_moves_today() {
        let mut flap = settled(CalendarFlap::new(day(2026, 12, 31), &Facts::default(), true));
        flap.set_today(day(2027, 1, 1));
        assert_eq!((flap.today, flap.chosen, flap.month_shown()), (day(2027, 1, 1), day(2027, 1, 1), (2027, 1)));
    }

    #[test]
    fn what_stands_still_is_drawn_once_while_the_panel_turns() {
        let mut facts = Facts::default();
        let mut flap = CalendarFlap::new(day(2026, 12, 30), &facts, true);
        let (painter, (w, h)) = (Painter::default(), flap.size());
        let draw = |flap: &CalendarFlap| {
            let mut canvas = tiny_skia::Pixmap::new(w as u32, h as u32).unwrap();
            flap.paint(&painter, &mut canvas.as_mut(), 1.0);
            canvas
        };
        let mut kept = 0;
        flap.measure(&painter, 1.0);
        for frame in 0..90 {
            match frame {
                12 => flap.set_today(day(2026, 12, 31)),
                30 => {
                    facts.quiet = true;
                    Flap::tell(&mut flap, &facts);
                }
                55 => flap.close(),
                _ => {}
            }
            flap.step(1.0 / 144.0);
            if frame % 5 != 0 {
                continue;
            }
            draw(&flap);
            let quick = draw(&flap);
            kept += usize::from(flap.still.borrow().is_some());
            flap.still.take();
            assert!(quick == draw(&flap), "khung {frame}");
        }
        assert!(kept > 2, "{kept}");
    }
}
