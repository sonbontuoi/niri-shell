use super::{Clip, EMPTY_ICON, Kind, LINK_ICON};
use crate::{
    anim::{Fade, Spring, clear},
    field::{self, Field},
    flip::{Flip, Hinge, Still, Swing, fades},
    glass::Row,
    glide::Glide,
    notify::card::{CLOSE_ICON, wrap},
    render::{self, CLEAR, Painter, TEXT, WHITE, rgba},
    sheet::Sheet,
    stack::{Block, RADIUS, Stack},
    view::Rect,
};
use niri_shell_tongue::{say, word};
use smithay_client_toolkit::seat::keyboard::Keysym;
use std::{cell::RefCell, collections::HashMap, sync::Arc};
use tiny_skia::{Pixmap, PixmapMut};

pub const MARGIN: f32 = 14.0;
const WIDTH: f32 = 470.0;
const HEIGHT: f32 = 560.0;
const PAD: f32 = 16.0;
const INNER: f32 = WIDTH - PAD * 2.0;
const HEAD: f32 = 70.0;
const CORNER: f32 = 26.0;
const CLEAR_WIDTH: f32 = 84.0;
const CROSS: f32 = 26.0;
const LINE: f32 = 18.0;
const TEXT_SIZE: f32 = 13.0;
const MOST_LINES: usize = 2;
const LONGEST: usize = 170;
const LOOK: (f32, f32) = (170.0, 84.0);
const SIGN: f32 = 28.0;
pub const EMPTY_SIDE: f32 = 40.0;
const CLEAR_ALL: &str = word!("Clear all");
const SURE: &str = word!("Sure?");
const NOTHING: &str = word!("Nothing copied yet");
const NO_MATCH: &str = word!("No matches");

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    Clear,
    Cross(usize),
    Card(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Wish {
    Copy(String),
    Forget(String),
    ForgetAll,
}

#[derive(Debug)]
struct Tile {
    id: String,
    kind: Kind,
    lines: Vec<String>,
    look: (f32, f32),
}

impl Tile {
    fn new(clip: &Clip, painter: &Painter) -> Self {
        let mut look = (0.0, 0.0);
        let room = INNER - 28.0 - CROSS;
        let lines = match &clip.kind {
            Kind::Picture { w, h, note } => {
                let (wide, high) = ((*w).max(1) as f32, (*h).max(1) as f32);
                let zoom = (LOOK.0 / wide).min(LOOK.1 / high).min(1.0);
                look = ((wide * zoom).floor().max(8.0), (high * zoom).floor().max(8.0));
                vec![format!("{w} × {h}"), note.clone()]
            }
            kind => {
                let room = if *kind == Kind::Text { room } else { room - SIGN };
                let words: String = clip.words.chars().take(LONGEST).collect();
                wrap(&|text| painter.measure(text, TEXT_SIZE), &words, room, MOST_LINES)
            }
        };
        Self { id: clip.id.clone(), kind: clip.kind.clone(), lines, look }
    }
}

impl Block for Tile {
    fn height(&self) -> f32 {
        match self.kind {
            Kind::Picture { .. } => (self.look.1 + 20.0).max(56.0),
            _ => 26.0 + LINE * self.lines.len().max(1) as f32,
        }
    }
}

#[derive(Debug)]
struct Look {
    picture: Option<Arc<Pixmap>>,
    seen: Spring,
}

#[derive(Debug)]
pub struct Clips {
    clips: Vec<Clip>,
    found: Vec<usize>,
    fresh: bool,
    opened: bool,
    field: Field,
    list: Stack<Tile>,
    looks: HashMap<String, Option<Look>>,
    chosen: usize,
    last: Option<(f32, f32)>,
    led: bool,
    asks: Fade<&'static str>,
    said: Fade<&'static str>,
    empty: Spring,
    some: Spring,
    glide: Glide,
    open: Swing,
    still: Still,
    height: f32,
    scale: f32,
    time: f32,
    motion: bool,
}

fn cross(at: Rect) -> Rect {
    Rect { x: at.x + at.w - CROSS - 7.0, y: at.y + (at.h - CROSS) / 2.0, w: CROSS, h: CROSS }
}

impl Clips {
    pub fn new(clips: Vec<Clip>, room: f32, motion: bool) -> Self {
        let height = (room - MARGIN * 2.0).min(HEIGHT);
        let view = Rect { x: MARGIN, y: MARGIN + HEAD, w: WIDTH, h: height - HEAD - PAD };
        let quick = Spring::new(0.0, 20.0);
        let mut sheet = Self {
            clips,
            found: Vec::new(),
            fresh: true,
            opened: false,
            field: Field::default(),
            list: Stack::new(view, PAD),
            looks: HashMap::new(),
            chosen: 0,
            last: None,
            led: false,
            asks: Fade::new(CLEAR_ALL),
            said: Fade::new(NOTHING),
            empty: quick,
            some: quick,
            glide: Glide::default(),
            open: if fades() { Swing::central() } else { Swing::new(14.0, 21.0) },
            still: RefCell::default(),
            height,
            scale: 1.0,
            time: 0.0,
            motion,
        };
        sheet.search();
        sheet
    }

    fn search(&mut self) {
        let wanted = self.field.words().trim().to_lowercase();
        let fits = |clip: &Clip| wanted.is_empty() || clip.words.to_lowercase().contains(&wanted);
        self.found = (0..self.clips.len()).filter(|index| fits(&self.clips[*index])).collect();
        if self.found.is_empty() {
            self.said.set(if self.clips.is_empty() { NOTHING } else { NO_MATCH });
        }
        self.empty.to(f32::from(self.found.is_empty()));
        self.some.to(f32::from(!self.clips.is_empty()));
        self.chosen = self.chosen.min(self.found.len().saturating_sub(1));
        self.fresh = true;
    }

    fn look_again(&mut self) {
        (self.chosen, self.led) = (0, false);
        self.list.scroll.to(0.0);
        self.search();
    }

    pub fn write(&mut self, text: &str) {
        if self.field.write(text) {
            self.look_again();
        }
    }

    pub fn wipe(&mut self) -> bool {
        let had = self.field.wipe();
        if had {
            self.look_again();
        }
        had
    }

    pub fn press(&mut self, key: Keysym, ctrl: bool, text: &str) {
        if self.field.press(key, ctrl, text) {
            self.look_again();
        }
    }

    pub fn chosen(&self) -> Option<&str> {
        self.found.get(self.chosen).map(|index| self.clips[*index].id.as_str())
    }

    pub fn turn(&mut self, steps: isize) {
        self.field.let_go();
        self.led = false;
        self.chosen = self.chosen.saturating_add_signed(steps).min(self.found.len().saturating_sub(1));
        self.list.reveal(self.chosen);
        self.aim();
    }

    pub fn remove_chosen(&mut self) -> Option<String> {
        let index = self.found.get(self.chosen).copied()?;
        let gone = self.clips.remove(index);
        self.search();
        Some(gone.id)
    }

    pub fn is_closing(&self) -> bool {
        self.open.is_closing()
    }

    fn clear_place(&self) -> Rect {
        Rect { x: MARGIN + WIDTH - PAD - CLEAR_WIDTH, y: MARGIN + 18.0, w: CLEAR_WIDTH, h: field::HEIGHT }
    }

    pub fn spots(&self) -> Vec<(Spot, Rect)> {
        let mut spots = Vec::new();
        if !self.clips.is_empty() {
            spots.push((Spot::Clear, self.clear_place()));
        }
        for (place, item) in self.list.staying().enumerate() {
            let at = self.list.place(item);
            let parts = [(Spot::Cross(place), cross(at)), (Spot::Card(place), at)];
            spots.extend(parts.into_iter().filter_map(|(spot, at)| Some((spot, self.list.within(at)?))));
        }
        spots
    }

    fn hit(&self, x: f32, y: f32) -> Option<(Spot, Rect)> {
        self.spots().into_iter().find(|(_, at)| at.has(x, y))
    }

    pub fn point(&mut self, at: Option<(f32, f32)>) {
        (self.last, self.led) = (at, true);
        let on_clear = at.and_then(|(x, y)| self.hit(x, y)).is_some_and(|(spot, _)| spot == Spot::Clear);
        if !on_clear {
            self.asks.set(CLEAR_ALL);
        }
        self.aim();
    }

    fn aim(&mut self) {
        let hit = self.last.filter(|_| self.led).and_then(|(x, y)| self.hit(x, y));
        let under = match hit {
            Some((Spot::Cross(place) | Spot::Card(place), _)) => Some(place),
            _ => None,
        };
        self.chosen = under.unwrap_or(self.chosen);
        for (place, item) in self.list.items.iter_mut().filter(|item| item.stays()).enumerate() {
            item.over.to(f32::from(under == Some(place)));
        }
        let lit = self.list.staying().nth(self.chosen).map(|item| (self.list.whole(item), RADIUS));
        self.list.lamp.aim(lit);
        self.glide.aim(hit.and_then(|(spot, at)| match spot {
            Spot::Clear => Some((at, at.h / 2.0)),
            Spot::Cross(_) => Some((at, CROSS / 2.0)),
            Spot::Card(_) => None,
        }));
    }

    pub fn click(&mut self, x: f32, y: f32) -> Option<Wish> {
        match self.hit(x, y)?.0 {
            Spot::Clear if self.asks.now == SURE => {
                self.clips.clear();
                self.look_again();
                Some(Wish::ForgetAll)
            }
            Spot::Clear => {
                self.asks.set(SURE);
                None
            }
            Spot::Cross(place) => {
                self.chosen = place;
                self.remove_chosen().map(Wish::Forget)
            }
            Spot::Card(place) => {
                self.chosen = place;
                self.chosen().map(str::to_owned).map(Wish::Copy)
            }
        }
    }

    pub fn wheel(&mut self, distance: f32) {
        self.led = true;
        self.list.wheel(distance);
        self.aim();
    }

    fn waiting(&self) -> impl Iterator<Item = &Tile> {
        let visible = self.list.items.iter().filter(|item| self.list.is_visible(item)).map(|item| &item.block);
        visible.filter(|tile| {
            matches!(tile.kind, Kind::Picture { .. }) && !matches!(self.looks.get(&tile.id), Some(Some(_)))
        })
    }

    pub fn missing(&mut self) -> Vec<(String, (u32, u32))> {
        let pixels = |side: f32| (side * self.scale).round() as u32;
        let new = |tile: &&Tile| !self.looks.contains_key(&tile.id);
        let list: Vec<(String, (u32, u32))> = self
            .waiting()
            .filter(new)
            .map(|tile| (tile.id.clone(), (pixels(tile.look.0), pixels(tile.look.1))))
            .collect();
        self.looks.extend(list.iter().map(|(id, _)| (id.clone(), None)));
        list
    }

    pub fn learn(&mut self, id: &str, picture: Option<Arc<Pixmap>>) {
        let mut seen = Spring::new(0.0, 18.0);
        seen.to(1.0);
        self.looks.insert(id.to_owned(), Some(Look { picture, seen }));
    }

    fn sheet(&self) -> Flip {
        let whole = Rect { x: MARGIN, y: MARGIN, w: WIDTH, h: self.height };
        let hinge = if fades() { Hinge::Middle } else { Hinge::Bottom };
        Flip::swung(whole, hinge, &self.open, fades())
    }

    fn is_still(&self) -> bool {
        let looks = self.looks.values().flatten().map(|look| &look.seen);
        !self.fresh
            && self.field.at_rest()
            && self.list.at_rest()
            && self.glide.at_rest()
            && self.asks.before.is_none()
            && self.said.before.is_none()
            && [&self.empty, &self.some].into_iter().chain(looks).all(Spring::resting)
            && (!self.motion || self.waiting().next().is_none())
    }

    fn paint_tile(&self, painter: &Painter, canvas: &mut PixmapMut, tile: &Tile, at: Rect, (seen, over): (f32, f32)) {
        let scale = self.scale;
        let mut x = at.x + 14.0;
        let mut line = at.y + 13.0 + 13.0;
        match &tile.kind {
            Kind::Text => {}
            Kind::Link => {
                let icon = Rect { x, y: at.y + (at.h - 16.0) / 2.0, w: 16.0, h: 16.0 };
                painter.glyph(canvas, LINK_ICON, icon, 0.75 * seen, scale);
                x += SIGN;
            }
            Kind::Color(color) => {
                let dot = Rect { x: x - 1.0, y: at.y + (at.h - 18.0) / 2.0, w: 18.0, h: 18.0 };
                render::fill(canvas, dot, 9.0, rgba(*color, seen), scale);
                x += SIGN;
            }
            Kind::Picture { .. } => {
                let (w, h) = tile.look;
                self.paint_look(canvas, tile, Rect { x: at.x + 10.0, y: at.y + (at.h - h) / 2.0, w, h }, seen);
                x = at.x + 10.0 + w + 14.0;
                line = at.y + at.h / 2.0 - 4.0;
            }
        }
        for (place, words) in tile.lines.iter().enumerate() {
            let light = if place > 0 && matches!(tile.kind, Kind::Picture { .. }) { 0.6 } else { 0.95 };
            painter.text(canvas, words, (x, line), TEXT_SIZE, (TEXT, light * seen), scale);
            line += LINE;
        }
        let round = cross(at);
        let icon = Rect { x: round.x + 5.0, y: round.y + 5.0, w: 16.0, h: 16.0 };
        painter.glyph(canvas, CLOSE_ICON, icon, 0.85 * seen * clear(1.0 - over), scale);
    }

    fn paint_look(&self, canvas: &mut PixmapMut, tile: &Tile, at: Rect, seen: f32) {
        let look = self.looks.get(&tile.id).and_then(Option::as_ref);
        let ready = look.map_or(0.0, |look| look.seen.value.clamp(0.0, 1.0));
        render::fill(canvas, at, 9.0, rgba(WHITE, 0.07 * seen * (1.0 - ready)), self.scale);
        match look {
            Some(Look { picture: Some(picture), .. }) => {
                render::picture(canvas, picture, at, 9.0, seen * ready, self.scale)
            }
            Some(_) => {}
            None => {
                for place in 0..3 {
                    let wave = (self.time * 5.5 - place as f32 * 0.7).sin().max(0.0);
                    let (x, y) = (at.x + at.w / 2.0 - 13.0 + 10.0 * place as f32, at.y + at.h / 2.0 - 3.0 - 6.0 * wave);
                    let dot = Rect { x, y, w: 6.0, h: 6.0 };
                    render::fill(canvas, dot, 3.0, rgba(WHITE, (0.45 + 0.4 * wave) * seen), self.scale);
                }
            }
        }
    }

    fn paint_head(&self, painter: &Painter, canvas: &mut PixmapMut) {
        let scale = self.scale;
        let some = self.some.value.clamp(0.0, 1.0);
        let button = self.clear_place();
        let w = INNER - (CLEAR_WIDTH + 8.0) * some;
        let field = Rect { x: MARGIN + PAD, y: MARGIN + 18.0, w, h: field::HEIGHT };
        self.field.paint(painter, canvas, field, say!("Search the clipboard"), scale);
        render::pane(canvas, button, button.h / 2.0, CLEAR, clear(1.0 - some), scale);
        let amount = self.asks.amount();
        let old = self.asks.before.map(|words| (words, clear(amount)));
        for (words, share) in old.into_iter().chain([(self.asks.now, clear(1.0 - amount))]) {
            let x = button.x + (button.w - painter.measure(words, 12.5)) / 2.0;
            painter.text(canvas, words, (x, button.y + 24.5), 12.5, (TEXT, share * clear(1.0 - some)), scale);
        }
    }

    fn paint_nothing(&self, painter: &Painter, canvas: &mut PixmapMut) {
        let seen = clear(1.0 - self.empty.value.clamp(0.0, 1.0));
        if seen <= 0.0 {
            return;
        }
        let view = self.list.view;
        let (x, y) = (view.x + view.w / 2.0, view.y + view.h / 2.0);
        let icon = Rect { x: x - EMPTY_SIDE / 2.0, y: y - EMPTY_SIDE - 6.0, w: EMPTY_SIDE, h: EMPTY_SIDE };
        painter.glyph(canvas, EMPTY_ICON, icon, 0.4 * seen, self.scale);
        let amount = self.said.amount();
        let old = self.said.before.map(|words| (words, clear(amount)));
        for (words, share) in old.into_iter().chain([(self.said.now, clear(1.0 - amount))]) {
            let at = (x - painter.measure(words, 13.5) / 2.0, y + 22.0);
            painter.text(canvas, words, at, 13.5, (TEXT, 0.6 * seen * share), self.scale);
        }
    }
}

impl Sheet for Clips {
    fn size(&self) -> (f32, f32) {
        (WIDTH + MARGIN * 2.0, self.height + MARGIN * 2.0)
    }

    fn step(&mut self, dt: f32) -> bool {
        let motion = self.motion;
        let turning = self.open.step(dt, motion);
        let mut moving = self.field.step(dt, motion)
            | self.list.step(dt, motion)
            | self.asks.step(dt, motion)
            | self.said.step(dt, motion);
        let looks = self.looks.values_mut().flatten().map(|look| &mut look.seen);
        for spring in [&mut self.empty, &mut self.some].into_iter().chain(looks) {
            if !motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        }
        if motion && self.waiting().next().is_some() {
            self.time += dt;
            moving = true;
        }
        if moving {
            self.aim();
        }
        moving |= self.glide.step(dt, motion) | self.list.lamp.step(dt, motion);
        if moving || !turning {
            self.still.take();
        }
        moving || turning
    }

    fn at_rest(&self) -> bool {
        self.open.at_rest() && self.is_still()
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

    fn measure(&mut self, painter: &Painter, scale: f32) {
        self.scale = scale;
        if std::mem::take(&mut self.fresh) {
            let wanted: Vec<&Clip> = self.found.iter().map(|index| &self.clips[*index]).collect();
            let same = |tile: &Tile, clip: &&Clip| (tile.id == clip.id).then_some(true);
            self.list.fill(wanted, same, |clip| Tile::new(clip, painter));
            self.aim();
        }
        if !self.opened {
            self.opened = true;
            self.list.snap();
            self.empty.snap();
            self.some.snap();
            self.aim();
            self.glide.snap();
            self.list.lamp.snap();
        }
    }

    fn seen(&self) -> f32 {
        self.open.shown()
    }

    fn plates(&self) -> Option<Vec<Row>> {
        Some(self.sheet().rows(CORNER))
    }

    fn takes_touch(&self) -> bool {
        true
    }

    fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let still = (&self.still, self.is_still() && !self.open.at_rest());
        self.sheet().paint_still(still, canvas, (CORNER, painter.tint), scale, |canvas| {
            let front = |canvas: &mut PixmapMut, item: &crate::stack::Item<Tile>, at: Rect| {
                self.paint_tile(painter, canvas, &item.block, at, (item.shown(), item.over.value.clamp(0.0, 1.0)));
            };
            self.list.paint(canvas, scale, |_, _, _| (), front);
            self.paint_head(painter, canvas);
            self.glide.paint(canvas, (0.0, 0.0), 0.14, scale);
            self.paint_nothing(painter, canvas);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clips::parse;

    fn clips(list: &str) -> Clips {
        let mut clips = Clips::new(parse(list), 700.0, true);
        settle(&mut clips);
        clips
    }

    fn many(count: usize) -> Clips {
        let list: Vec<String> = (0..count).rev().map(|n| format!("{n}\ttext number {n:03}")).collect();
        clips(&list.join("\n"))
    }

    fn settle(clips: &mut Clips) {
        clips.measure(&Painter::default(), 1.0);
        while clips.step(1.0 / 60.0) {}
        assert!(clips.at_rest());
    }

    fn middle(clips: &Clips, spot: Spot) -> (f32, f32) {
        let at = clips.spots().into_iter().find(|(known, _)| *known == spot).unwrap().1;
        (at.x + at.w / 2.0, at.y + at.h / 2.0)
    }

    #[test]
    fn typing_filters_and_enter_takes_the_first() {
        let mut clips = clips("3\tApple pie\n2\tBanana\n1\tpineapple");
        assert_eq!(clips.chosen(), Some("3"));
        clips.press(Keysym::a, false, "APPLE");
        settle(&mut clips);
        assert_eq!((clips.list.staying().count(), clips.chosen()), (2, Some("3")));
        clips.press(Keysym::a, false, " x");
        settle(&mut clips);
        assert_eq!((clips.chosen(), clips.empty.value, clips.said.now), (None, 1.0, NO_MATCH));
        assert!(clips.wipe() && !clips.wipe());
        settle(&mut clips);
        assert_eq!((clips.list.staying().count(), clips.empty.value), (3, 0.0));
    }

    #[test]
    fn arrows_walk_the_list_and_keep_the_chosen_one_in_sight() {
        let mut clips = many(40);
        clips.turn(-1);
        assert_eq!(clips.chosen(), Some("39"));
        for _ in 0..60 {
            clips.turn(1);
            settle(&mut clips);
            let item = clips.list.staying().nth(clips.chosen).unwrap();
            let at = clips.list.place(item);
            let view = clips.list.view;
            assert!(at.y >= view.y - 0.1 && at.y + at.h <= view.y + view.h + 0.1);
            assert!((clips.list.lamp.rect().y - item.y.value).abs() < 0.5);
        }
        assert_eq!(clips.chosen(), Some("0"));
    }

    #[test]
    fn a_removed_one_leaves_and_the_next_is_chosen() {
        let mut clips = many(5);
        clips.turn(1);
        assert_eq!(clips.remove_chosen().as_deref(), Some("3"));
        settle(&mut clips);
        assert_eq!((clips.list.items.len(), clips.chosen()), (4, Some("2")));
        for _ in 0..3 {
            clips.turn(9);
            clips.remove_chosen();
        }
        settle(&mut clips);
        assert_eq!(clips.chosen(), Some("4"));
        clips.remove_chosen();
        settle(&mut clips);
        assert_eq!((clips.remove_chosen(), clips.said.now, clips.empty.value), (None, NOTHING, 1.0));
    }

    #[test]
    fn clearing_all_asks_first_and_forgets_the_question_when_left() {
        let mut clips = many(3);
        let (x, y) = middle(&clips, Spot::Clear);
        assert_eq!(clips.click(x, y), None);
        assert_eq!(clips.asks.now, SURE);
        clips.point(None);
        assert_eq!(clips.asks.now, CLEAR_ALL);
        clips.click(x, y);
        settle(&mut clips);
        assert_eq!(clips.click(x, y), Some(Wish::ForgetAll));
        settle(&mut clips);
        assert!(clips.list.items.is_empty() && clips.spots().is_empty());
    }

    #[test]
    fn a_card_is_copied_and_its_cross_forgets_it() {
        let mut clips = many(3);
        let (x, y) = middle(&clips, Spot::Card(1));
        assert_eq!(clips.click(x, y), Some(Wish::Copy("1".into())));
        let (x, y) = middle(&clips, Spot::Cross(0));
        assert_eq!(clips.click(x, y), Some(Wish::Forget("2".into())));
        settle(&mut clips);
        assert_eq!(clips.list.items.len(), 2);
    }

    #[test]
    fn only_pictures_in_sight_are_asked_for_once_and_wait_with_dots() {
        let list: Vec<String> = (0..30).rev().map(|n| format!("{n}\t[[ binary data 3 KiB png 1600x900 ]]")).collect();
        let mut clips = Clips::new(parse(&list.join("\n")), 700.0, true);
        clips.measure(&Painter::default(), 1.0);
        let asked = clips.missing();
        assert!((3..9).contains(&asked.len()), "{}", asked.len());
        assert_eq!(asked[0].1, (149, 84));
        assert!(clips.missing().is_empty());
        for _ in 0..200 {
            assert!(clips.step(1.0 / 60.0));
        }
        for (id, _) in &asked {
            clips.learn(id, Pixmap::new(149, 84).map(Arc::new));
        }
        settle(&mut clips);
        clips.wheel(5000.0);
        settle_a_bit(&mut clips);
        assert!(!clips.missing().is_empty());
    }

    fn settle_a_bit(clips: &mut Clips) {
        for _ in 0..60 {
            clips.step(1.0 / 60.0);
        }
    }

    #[test]
    fn what_stands_still_is_drawn_once_while_the_panel_turns() {
        let mut clips = Clips::new(parse("2\thttps://a.b/c\n1\t#ff0000"), 700.0, true);
        let painter = Painter::default();
        let (w, h) = clips.size();
        let draw = |clips: &Clips| {
            let mut canvas = Pixmap::new(w as u32, h as u32).unwrap();
            clips.paint(&painter, &mut canvas.as_mut(), 1.0);
            canvas
        };
        let mut kept = 0;
        clips.measure(&painter, 1.0);
        for frame in 0..80 {
            if frame == 45 {
                clips.close();
            }
            clips.step(1.0 / 144.0);
            if frame % 7 != 0 {
                continue;
            }
            draw(&clips);
            let quick = draw(&clips);
            kept += usize::from(clips.still.borrow().is_some());
            clips.still.take();
            assert!(quick == draw(&clips), "khung {frame}");
        }
        assert!(kept > 2, "{kept}");
    }

    #[test]
    fn nothing_inside_moves_while_the_panel_opens() {
        let mut sheet = Clips::new(parse("2\thttps://a.b/c\n1\t#ff0000"), 700.0, true);
        let (painter, (w, h)) = (Painter::default(), sheet.size());
        for frame in 0..12 {
            sheet.measure(&painter, 1.0);
            sheet.step(1.0 / 144.0);
            let mut canvas = Pixmap::new(w as u32, h as u32).unwrap();
            sheet.paint(&painter, &mut canvas.as_mut(), 1.0);
            assert!(frame == 0 || sheet.still.borrow().is_some(), "khung {frame} phải vẽ lại");
        }
    }
}
