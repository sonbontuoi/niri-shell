use super::{BACK, Deed, Flap, Frame, ICON, MARGIN, NEXT_PAGE};
use crate::{
    anim::{Fade, Spring},
    bar::Piece,
    glass::Row,
    glide::Glide,
    render::{self, Painter, TEXT, WHITE, rgba},
    sheet::Sheet,
    status::Facts,
    tray::{
        Menu,
        menu::{self, Entry, Mark},
    },
    view::Rect,
};
use tiny_skia::PixmapMut;

const PAD: f32 = 7.0;
const ROW: f32 = 32.0;
const LINE: f32 = 11.0;
const TEXT_SIZE: f32 = 13.0;
const SIDE: f32 = 13.0;
const MARKS: f32 = 24.0;
const MORE: f32 = 26.0;
const NARROW: f32 = 170.0;
const WIDE: f32 = 380.0;
const TALL: f32 = 620.0;
const ROUND: f32 = 15.0;
const NOTCH: f32 = 3.0;
pub const TICK: &str = "object-select-symbolic";

#[derive(Debug, Clone, PartialEq)]
struct Page {
    title: Option<String>,
    entries: Vec<Entry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spot {
    Back,
    Entry(usize),
}

impl Page {
    fn places(&self) -> Vec<(Spot, f32, f32)> {
        let mut y = 0.0;
        let mut places = Vec::new();
        if self.title.is_some() {
            places.push((Spot::Back, y, ROW));
            y += ROW;
        }
        for (index, entry) in self.entries.iter().enumerate() {
            let height = if *entry == Entry::Line { LINE } else { ROW };
            places.push((Spot::Entry(index), y, height));
            y += height;
        }
        places
    }

    fn height(&self) -> f32 {
        self.places().last().map_or(0.0, |(_, y, h)| y + h)
    }

    fn has_marks(&self) -> bool {
        self.entries.iter().any(|entry| matches!(entry, Entry::Item { mark: Some(_), .. }))
    }
}

#[derive(Debug)]
pub struct TrayFlap {
    frame: Frame,
    key: String,
    root: Vec<Entry>,
    way: Vec<i32>,
    page: Fade<Page>,
    width: f32,
    scroll: Spring,
    over: Option<Spot>,
    glide: Glide,
    motion: bool,
}

fn widest(entries: &[Entry], painter: &Painter) -> f32 {
    let marks = entries.iter().any(|entry| matches!(entry, Entry::Item { mark: Some(_), .. }));
    let mut wide: f32 = 0.0;
    for entry in entries {
        let Entry::Item { label, inside, .. } = entry else { continue };
        let extra = if marks { MARKS } else { 0.0 } + if inside.is_some() { MORE } else { 0.0 };
        wide = wide.max(painter.measure(label, TEXT_SIZE) + extra);
        if let Some(inside) = inside {
            wide = wide.max(widest(inside, painter)).max(painter.measure(label, TEXT_SIZE) + MARKS);
        }
    }
    wide
}

impl TrayFlap {
    pub fn new(menu: Menu, painter: &Painter, motion: bool) -> Self {
        let width = (widest(&menu.entries, painter) + (PAD + SIDE) * 2.0).ceil().clamp(NARROW, WIDE);
        let page = Page { title: None, entries: menu.entries.clone() };
        let height = page.height().min(TALL) + PAD * 2.0;
        Self {
            frame: Frame::new(width, height, motion),
            key: menu.key,
            root: menu.entries,
            way: Vec::new(),
            page: Fade::new(page),
            width,
            scroll: Spring::new(0.0, 20.0),
            over: None,
            glide: Glide::default(),
            motion,
        }
    }

    pub fn is_of(&self, key: &str) -> bool {
        self.key == key
    }

    fn turn(&mut self) {
        while !self.way.is_empty() && menu::within(&self.root, &self.way).is_none() {
            self.way.pop();
        }
        let page = match menu::within(&self.root, &self.way) {
            Some((title, entries)) => Page { title: Some(title.to_owned()), entries: entries.to_vec() },
            None => Page { title: None, entries: self.root.clone() },
        };
        self.page.set(page);
        self.scroll.to(self.scroll.target().min(self.furthest()));
        self.frame.set_height(self.page.now.height().min(TALL) + PAD * 2.0);
    }

    fn enter(&mut self, way: Vec<i32>) {
        self.way = way;
        self.over = None;
        self.scroll = Spring::new(0.0, 20.0);
        self.turn();
    }

    fn furthest(&self) -> f32 {
        (self.page.now.height() - TALL).max(0.0)
    }

    fn row(&self, y: f32, h: f32) -> Rect {
        Rect { x: MARGIN + PAD, y: MARGIN + PAD + y - self.scroll.value, w: self.width - PAD * 2.0, h }
    }

    fn inside(&self, at: Rect) -> f32 {
        let (top, bottom) = (MARGIN + PAD, MARGIN + PAD + TALL);
        let visible = (at.y + at.h).min(bottom) - at.y.max(top);
        (visible / at.h).clamp(0.0, 1.0).powi(2)
    }

    fn spot(&self, x: f32, y: f32) -> Option<Spot> {
        let page = &self.page.now;
        let live = |spot: &Spot| match spot {
            Spot::Back => true,
            Spot::Entry(index) => matches!(page.entries[*index], Entry::Item { on: true, .. }),
        };
        let mut places = page.places().into_iter().map(|(spot, y, h)| (spot, self.row(y, h)));
        let in_view = (MARGIN + PAD..MARGIN + PAD + TALL).contains(&y);
        places.find(|(_, at)| in_view && at.has(x, y)).map(|(spot, _)| spot).filter(live)
    }

    fn aim(&mut self) {
        let places = self.page.now.places();
        let over = places.iter().find(|(spot, ..)| Some(*spot) == self.over);
        self.glide.aim(over.map(|(_, y, h)| (self.row(*y, *h), ROUND)));
    }

    fn paint_page(&self, painter: &Painter, canvas: &mut PixmapMut, page: &Page, seen: f32, scale: f32) {
        let marks = if page.has_marks() { MARKS } else { 0.0 };
        for (spot, y, h) in page.places() {
            let at = self.row(y, h);
            let seen = seen * self.inside(at);
            if seen <= 0.0 {
                continue;
            }
            let (x, baseline) = (at.x + SIDE, at.y + at.h / 2.0 + TEXT_SIZE * 0.36);
            let icon = |x: f32| Rect { x, y: at.y + (at.h - ICON) / 2.0, w: ICON, h: ICON };
            let entry = match spot {
                Spot::Back => {
                    painter.glyph(canvas, BACK, icon(x - 4.0), 0.8 * seen, scale);
                    let title = page.title.as_deref().unwrap_or_default();
                    let title = render::shortened(painter, title, TEXT_SIZE, at.w - SIDE * 2.0 - MARKS);
                    painter.text(canvas, &title, (x + MARKS - 6.0, baseline), TEXT_SIZE, (TEXT, 0.65 * seen), scale);
                    continue;
                }
                Spot::Entry(index) => &page.entries[index],
            };
            let Entry::Item { label, on, mark, inside, .. } = entry else {
                let line = Rect { x, y: at.y + at.h / 2.0 - 0.5, w: at.w - SIDE * 2.0, h: 1.0 };
                render::fill(canvas, line, 0.5, rgba(WHITE, 0.13 * seen), scale);
                continue;
            };
            let seen = seen * if *on { 1.0 } else { 0.4 };
            match mark {
                Some(Mark::Check(true)) => painter.glyph(canvas, TICK, icon(x - 3.0), seen, scale),
                Some(Mark::Dot(true)) => {
                    let dot = Rect { x: x + 1.5, y: at.y + (at.h - 7.0) / 2.0, w: 7.0, h: 7.0 };
                    render::fill(canvas, dot, 3.5, rgba(WHITE, seen), scale);
                }
                _ => {}
            }
            let more = if inside.is_some() { MORE } else { 0.0 };
            let words = render::shortened(painter, label, TEXT_SIZE, at.w - SIDE * 2.0 - marks - more);
            painter.text(canvas, &words, (x + marks, baseline), TEXT_SIZE, (TEXT, seen), scale);
            if inside.is_some() {
                painter.glyph(canvas, NEXT_PAGE, icon(at.x + at.w - SIDE - ICON + 4.0), 0.6 * seen, scale);
            }
        }
    }
}

impl Flap for TrayFlap {
    fn piece(&self) -> Piece {
        Piece::Tray
    }

    fn is_closing(&self) -> bool {
        self.frame.is_closing()
    }

    fn tell(&mut self, facts: &Facts) {
        let menu = facts.menu.as_ref().filter(|menu| menu.key == self.key && !menu.entries.is_empty());
        if let Some(menu) = menu.filter(|menu| menu.entries != self.root) {
            self.root.clone_from(&menu.entries);
            self.turn();
        }
    }

    fn guest(&self) -> Option<&str> {
        Some(&self.key)
    }

    fn point(&mut self, at: Option<(f32, f32)>) -> Option<Deed> {
        self.over = at.and_then(|(x, y)| self.spot(x, y));
        self.aim();
        None
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Deed> {
        let deed = match self.spot(x, y)? {
            Spot::Back => {
                let way = self.way[..self.way.len() - 1].to_vec();
                self.enter(way);
                None
            }
            Spot::Entry(index) => match &self.page.now.entries[index] {
                Entry::Item { id, inside: Some(_), .. } => {
                    let id = *id;
                    self.enter([self.way.as_slice(), &[id]].concat());
                    Some(Deed::GuestMenu(self.key.clone(), id))
                }
                Entry::Item { id, label, .. } => {
                    Some(Deed::GuestChoice { key: self.key.clone(), id: *id, opens: menu::opens(label) })
                }
                Entry::Line => None,
            },
        };
        self.over = self.spot(x, y);
        self.aim();
        deed
    }

    fn wheel(&mut self, x: f32, y: f32, distance: f32) -> bool {
        self.scroll.to((self.scroll.target() + distance * NOTCH).clamp(0.0, self.furthest()));
        self.over = self.spot(x, y);
        true
    }
}

impl Sheet for TrayFlap {
    fn size(&self) -> (f32, f32) {
        (self.width + MARGIN * 2.0, TALL + (PAD + MARGIN) * 2.0)
    }

    fn step(&mut self, dt: f32) -> bool {
        let motion = self.motion;
        if !motion {
            self.scroll.snap();
        }
        let rolling = self.scroll.step(dt);
        if rolling {
            self.aim();
        }
        self.frame.step(dt) | self.page.step(dt, motion) | self.glide.step(dt, motion) | rolling
    }

    fn at_rest(&self) -> bool {
        self.frame.at_rest() && self.glide.at_rest() && self.scroll.resting() && self.page.before.is_none()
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
        self.glide.paint(canvas, (0.0, 0.0), 0.11, scale);
        let new = self.page.amount();
        if let Some(before) = &self.page.before {
            self.paint_page(painter, canvas, before, (1.0 - new * 2.0).max(0.0), scale);
        }
        let share = if self.page.before.is_some() { (new * 2.0 - 1.0).max(0.0) } else { 1.0 };
        self.paint_page(painter, canvas, &self.page.now, share, scale);
        self.frame.paint(painter, canvas, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: i32, label: &str, inside: Option<Vec<Entry>>) -> Entry {
        Entry::Item { id, label: label.into(), on: true, mark: None, inside }
    }

    fn off(id: i32, label: &str) -> Entry {
        Entry::Item { id, label: label.into(), on: false, mark: None, inside: None }
    }

    fn sample() -> Vec<Entry> {
        let status = vec![item(31, "Online", None), item(32, "Away", None)];
        vec![
            item(1, "Show Chat", None),
            Entry::Line,
            off(2, "Later"),
            item(3, "Status", Some(status)),
            item(4, "Quit", None),
        ]
    }

    fn flap(entries: Vec<Entry>) -> TrayFlap {
        let mut flap = TrayFlap::new(Menu { key: "chat".into(), entries }, &Painter::default(), true);
        settle(&mut flap);
        flap
    }

    fn settle(flap: &mut TrayFlap) {
        for _ in 0..600 {
            if !flap.step(1.0 / 60.0) {
                return;
            }
        }
        panic!("không bao giờ đứng yên");
    }

    fn middle(flap: &TrayFlap, spot: Spot) -> (f32, f32) {
        let (_, y, h) = flap.page.now.places().into_iter().find(|(found, ..)| *found == spot).unwrap();
        let at = flap.row(y, h);
        (at.x + 20.0, at.y + at.h / 2.0)
    }

    fn click(flap: &mut TrayFlap, spot: Spot) -> Option<Deed> {
        let (x, y) = middle(flap, spot);
        flap.click(x, y)
    }

    #[test]
    fn a_row_tells_the_app_and_quiet_rows_do_nothing() {
        let mut flap = flap(sample());
        let choice = |id, opens| Some(Deed::GuestChoice { key: "chat".into(), id, opens });
        assert_eq!(click(&mut flap, Spot::Entry(0)), choice(1, true));
        assert_eq!(click(&mut flap, Spot::Entry(1)), None);
        assert_eq!(click(&mut flap, Spot::Entry(2)), None);
        assert_eq!(click(&mut flap, Spot::Entry(4)), choice(4, false));
        let (x, y) = middle(&flap, Spot::Entry(2));
        flap.point(Some((x, y)));
        settle(&mut flap);
        assert_eq!(flap.glide.seen(), 0.0);
    }

    #[test]
    fn going_inside_changes_the_page_in_place_and_back_returns() {
        let mut flap = flap(sample());
        let tall = flap.frame.rect().h;
        assert_eq!(click(&mut flap, Spot::Entry(3)), Some(Deed::GuestMenu("chat".into(), 3)));
        assert!(flap.page.before.is_some() && flap.page.now.title.as_deref() == Some("Status"));
        flap.step(0.02);
        assert!(flap.frame.rect().h < tall);
        settle(&mut flap);
        assert!(!flap.is_closing() && flap.page.before.is_none());
        assert!(matches!(click(&mut flap, Spot::Entry(1)), Some(Deed::GuestChoice { id: 32, .. })));
        assert_eq!(click(&mut flap, Spot::Back), None);
        settle(&mut flap);
        assert!(flap.page.now.title.is_none() && (flap.frame.rect().h - tall).abs() < 0.01);
    }

    #[test]
    fn a_menu_that_changes_while_open_keeps_its_page_when_it_can() {
        let mut flap = flap(sample());
        click(&mut flap, Spot::Entry(3));
        settle(&mut flap);
        let told = |entries| Facts { menu: Some(Menu { key: "chat".into(), entries }), ..Facts::default() };
        let mut entries = sample();
        entries[3] = item(3, "Status", Some(vec![item(33, "Busy", None)]));
        flap.tell(&told(entries));
        assert!(flap.page.now.title.is_some() && flap.page.now.entries.len() == 1);
        flap.tell(&told(vec![item(4, "Quit", None)]));
        assert!(flap.page.now.title.is_none() && flap.way.is_empty());
        flap.tell(&told(Vec::new()));
        assert_eq!(flap.page.now.entries.len(), 1);
    }

    #[test]
    fn a_long_menu_scrolls_and_never_draws_outside() {
        let long = (0..60).map(|id| item(id, "Entry", None)).collect();
        let mut flap = flap(long);
        assert!(flap.frame.rect().h <= TALL + PAD * 2.0 + 0.01);
        assert_eq!(flap.spot(60.0, MARGIN + PAD + TALL + 4.0), None);
        flap.wheel(60.0, 100.0, 90_000.0);
        settle(&mut flap);
        assert_eq!(flap.scroll.value, flap.furthest());
        let last = middle(&flap, Spot::Entry(59));
        assert!(last.1 < MARGIN + PAD + TALL && flap.spot(last.0, last.1) == Some(Spot::Entry(59)));
    }
}
