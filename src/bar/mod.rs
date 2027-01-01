mod paint;
mod tray;

use crate::{
    anim::{Fade, Spring},
    config::BarStyle,
    glass::{Row, rows},
    glide::Glide,
    limits::{Provider, Report},
    osd::Level,
    render::Painter,
    sheet::Sheet,
    status::{Battery, Facts, Link},
    tray::Guest,
    view::Rect,
    world::Place,
};
use tiny_skia::PixmapMut;
use tray::Seat;

const PAD: f32 = 13.0;
const GAP: f32 = 8.0;
const DOT: f32 = 8.0;
const DOT_WIDE: f32 = 26.0;
const DOT_GAP: f32 = 7.0;
const RING: f32 = 17.0;
const RING_GAP: f32 = 6.0;
const BLOCK_GAP: f32 = 13.0;
pub const ICON: f32 = 16.0;
pub const SILENT: &str = "notifications-disabled-symbolic";
const UNREAD: f32 = 15.0;
const QUIET: f32 = 23.0;
const ICON_GAP: f32 = 11.0;
const GUEST_GAP: f32 = 10.0;
const CELL: f32 = 24.0;
const CELL_GAP: f32 = 7.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    Spaces,
    Clock,
    Limits,
    Typing,
    Status,
    Film,
    Tray,
    World,
}

const PIECES: usize = 8;
const LAMP: f32 = 9.0;
const LAMP_GAP: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Space(u64),
    Guest(usize),
    Piece(Piece),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    pub id: u64,
    pub active: bool,
    pub used: bool,
}

#[derive(Debug)]
struct Dot {
    id: u64,
    active: Spring,
    presence: Spring,
    hover: Spring,
}

impl Dot {
    fn width(&self) -> f32 {
        (DOT + (DOT_WIDE - DOT) * self.active.value) * self.presence.value
    }
}

#[derive(Debug)]
struct Ring {
    name: String,
    provider: Provider,
    arc: Spring,
    presence: Spring,
    old: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Round {
    pub x: f32,
    pub arc: f32,
    pub provider: Provider,
    pub old: bool,
    pub opacity: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Bluetooth,
    Network,
    Sound,
    Battery,
}

#[derive(Debug)]
struct Cell {
    battery: Battery,
    fill: Spring,
    presence: Spring,
    charging: Spring,
    text: Fade<String>,
    text_width: Spring,
}

#[derive(Debug)]
pub struct Bar {
    pub width: f32,
    pub style: BarStyle,
    looks: [Spring; 6],
    long: Spring,
    motion: bool,
    awake: bool,
    measured: bool,
    reveal: Spring,
    spaces: Vec<Dot>,
    clock: Fade<String>,
    clock_width: Spring,
    unread: Spring,
    quiet: Spring,
    rings: Vec<Ring>,
    limits: Spring,
    typing: Fade<String>,
    typing_width: Spring,
    typing_presence: Spring,
    link: Fade<&'static str>,
    link_presence: Spring,
    sound: Fade<&'static str>,
    sound_presence: Spring,
    bluetooth: Spring,
    world: Fade<String>,
    world_width: Spring,
    world_presence: Spring,
    abroad: bool,
    film: Fade<String>,
    film_width: Spring,
    film_presence: Spring,
    cell: Option<Cell>,
    seats: Vec<Seat>,
    tray: Spring,
    over: Option<Hit>,
    glide: Glide,
    press: [Spring; PIECES],
}

fn quick(value: f32) -> Spring {
    Spring::new(value, 22.0)
}

fn smooth(value: f32) -> Spring {
    Spring::new(value, 14.0)
}

fn looks_of(style: &BarStyle) -> [f32; 6] {
    [style.height, style.margin, style.side, style.radius, style.solid, style.text]
}

fn between(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

pub fn clock_text(at: &chrono::NaiveDateTime, twelve: bool) -> String {
    let (english, vietnamese) = match twelve {
        true => ("%a, %b %-d   %-I:%M %p", "%a, %-d/%-m   %-I:%M %p"),
        false => ("%a, %b %-d   %H:%M", "%a, %-d/%-m   %H:%M"),
    };
    crate::calendar::written(|form| at.format(form).to_string(), english, vietnamese)
}

impl Bar {
    pub fn new(width: f32, motion: bool, style: &BarStyle) -> Self {
        let mut reveal = smooth(0.0);
        reveal.to(1.0);
        Self {
            width,
            style: style.clone(),
            looks: looks_of(style).map(quick),
            long: smooth(f32::from(!style.islands)),
            motion,
            awake: true,
            measured: false,
            reveal,
            spaces: Vec::new(),
            clock: Fade::new(String::new()),
            clock_width: quick(0.0),
            unread: quick(0.0),
            quiet: quick(0.0),
            rings: Vec::new(),
            limits: quick(0.0),
            typing: Fade::new(String::new()),
            typing_width: quick(0.0),
            typing_presence: quick(0.0),
            link: Fade::new(Link::Offline.icon()),
            link_presence: quick(0.0),
            sound: Fade::new(""),
            sound_presence: quick(0.0),
            bluetooth: quick(0.0),
            world: Fade::new(String::new()),
            world_width: quick(0.0),
            world_presence: quick(0.0),
            abroad: false,
            film: Fade::new(String::new()),
            film_width: quick(0.0),
            film_presence: quick(0.0),
            cell: None,
            seats: Vec::new(),
            tray: quick(0.0),
            over: None,
            glide: Glide::default(),
            press: [Spring::new(0.0, 30.0); PIECES],
        }
    }

    pub fn tell(&mut self, facts: &Facts) {
        self.unread.to(f32::from(facts.book.unread() > 0));
        self.quiet.to(f32::from(facts.quiet));
        self.set_reports(&facts.reports);
        self.set_battery(facts.battery);
        self.set_typing(facts.typing.clone().filter(|_| self.style.typing));
        self.set_film(facts.film);
        self.set_world(&facts.world);
        let shown = |guest: &&Guest| self.style.tray && !(self.style.typing && guest.is_typing());
        self.set_guests(&facts.tray.iter().filter(shown).collect::<Vec<_>>());
        self.set_bluetooth(facts.blue.as_ref().is_some_and(|blue| !blue.connected.is_empty()));
        if let Some(net) = &facts.net {
            self.set_link(net.link);
        }
        if let Some(level) = facts.level {
            self.set_level(level);
        }
    }

    pub fn middle(&self, piece: Piece) -> f32 {
        self.place(piece).map_or(self.width / 2.0, |place| place.x + place.w / 2.0)
    }

    pub fn set_style(&mut self, style: &BarStyle) {
        for (spring, value) in self.looks.iter_mut().zip(looks_of(style)) {
            spring.to(value);
        }
        self.long.to(f32::from(!style.islands));
        self.style = style.clone();
        self.wear_looks();
        self.awake = true;
    }

    fn wear_looks(&mut self) {
        let [height, margin, side, radius, solid, text] = self.looks.map(|spring| spring.value);
        self.style = BarStyle { height, margin, side, radius, solid, text, ..std::mem::take(&mut self.style) };
    }

    pub fn set_spaces(&mut self, spaces: &[Space]) {
        let first = self.spaces.is_empty();
        let shown: Vec<Space> = spaces.iter().copied().filter(|s| s.used || s.active).collect();
        for dot in self.spaces.iter_mut().filter(|dot| shown.iter().all(|s| s.id != dot.id)) {
            dot.presence.to(0.0);
            dot.active.to(0.0);
        }
        for (place, space) in shown.iter().enumerate() {
            let active = f32::from(space.active);
            match self.spaces.iter_mut().find(|dot| dot.id == space.id) {
                Some(dot) => {
                    dot.active.to(active);
                    dot.presence.to(1.0);
                }
                None => {
                    let mut presence = quick(f32::from(first));
                    presence.to(1.0);
                    let dot = Dot { id: space.id, active: quick(active), presence, hover: quick(0.0) };
                    self.spaces.insert(place.min(self.spaces.len()), dot);
                }
            }
        }
        let rank = |dot: &Dot| shown.iter().position(|s| s.id == dot.id);
        if self.spaces.iter().all(|dot| rank(dot).is_some()) {
            self.spaces.sort_by_key(rank);
        }
        self.awake = true;
    }

    pub fn set_clock(&mut self, text: String) {
        self.clock.set(text);
        self.awake = true;
    }

    pub fn set_reports(&mut self, reports: &[Report]) {
        for ring in &mut self.rings {
            let kept = reports.iter().any(|r| r.account.name == ring.name && r.account.provider == ring.provider);
            ring.presence.to(f32::from(kept));
        }
        for report in reports {
            let account = &report.account;
            let known = self.rings.iter_mut().position(|r| r.name == account.name && r.provider == account.provider);
            let place = known.unwrap_or_else(|| {
                let after = self.rings.iter().rposition(|r| r.provider == account.provider);
                let place = after.map_or(self.rings.len(), |place| place + 1);
                let mut presence = quick(0.0);
                presence.to(1.0);
                let ring = Ring {
                    name: account.name.clone(),
                    provider: account.provider,
                    arc: Spring::new(0.0, 7.0),
                    presence,
                    old: false,
                };
                self.rings.insert(place, ring);
                place
            });
            let ring = &mut self.rings[place];
            ring.arc.to(f32::from(report.percent().unwrap_or(0)) / 100.0);
            ring.old = report.trouble.is_some();
        }
        self.limits.to(f32::from(!reports.is_empty()));
        self.awake = true;
    }

    pub fn set_typing(&mut self, text: Option<String>) {
        self.typing_presence.to(f32::from(text.is_some()));
        if let Some(text) = text {
            self.typing.set(text);
        }
        self.awake = true;
    }

    pub fn set_world(&mut self, places: &[Place]) {
        let shown = places.iter().find(|place| place.shown);
        self.abroad = shown.is_some();
        if let Some(place) = shown {
            self.world.set(place.brief());
        }
        self.awake = true;
    }

    fn has_room_abroad(&self) -> bool {
        let pieces =
            [Piece::Spaces, Piece::Clock, Piece::Status, Piece::Typing, Piece::Limits, Piece::Tray, Piece::Film];
        let (gap, inset) = self.spacing();
        let others: f32 = pieces.into_iter().map(|piece| self.wide(piece) + gap * self.presence(piece)).sum();
        let ours = self.content(Piece::World) + PAD * 2.0;
        self.abroad && others + ours + (self.style.side + inset) * 2.0 <= self.width
    }

    pub fn set_link(&mut self, link: Link) {
        self.link.set(link.icon());
        self.link_presence.to(1.0);
        self.awake = true;
    }

    pub fn set_level(&mut self, level: Level) {
        self.sound.set(level.icon());
        self.sound_presence.to(1.0);
        self.awake = true;
    }

    pub fn set_bluetooth(&mut self, connected: bool) {
        self.bluetooth.to(f32::from(connected));
        self.awake = true;
    }

    pub fn set_film(&mut self, seconds: Option<u64>) {
        self.film_presence.to(f32::from(seconds.is_some()));
        if let Some(seconds) = seconds {
            let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
            let short = || format!("{minutes}:{seconds:02}");
            self.film.set(if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { short() });
        }
        self.awake = true;
    }

    pub fn set_battery(&mut self, battery: Option<Battery>) {
        self.awake = true;
        let Some(battery) = battery else {
            if let Some(cell) = &mut self.cell {
                cell.presence.to(0.0);
            }
            return;
        };
        let text = format!("{}%", battery.percent);
        let cell = self.cell.get_or_insert_with(|| Cell {
            battery,
            fill: Spring::new(0.0, 7.0),
            presence: quick(0.0),
            charging: quick(0.0),
            text: Fade::new(text.clone()),
            text_width: quick(0.0),
        });
        cell.battery = battery;
        cell.fill.to(f32::from(battery.percent) / 100.0);
        cell.presence.to(1.0);
        cell.charging.to(f32::from(battery.charging || battery.plugged));
        cell.text.set(text);
    }

    fn widen(&mut self, measure: &dyn Fn(&str) -> f32) {
        let mut wide = vec![
            (&mut self.clock_width, &self.clock.now),
            (&mut self.typing_width, &self.typing.now),
            (&mut self.film_width, &self.film.now),
            (&mut self.world_width, &self.world.now),
        ];
        if let Some(cell) = &mut self.cell {
            wide.push((&mut cell.text_width, &cell.text.now));
        }
        for (width, text) in wide {
            let fresh = !self.measured || width.value == 0.0;
            width.to(measure(text).ceil());
            if fresh {
                width.snap();
            }
        }
        self.measured = true;
    }

    pub fn point(&mut self, at: Option<(f32, f32)>) {
        let hit = at.and_then(|(x, y)| self.hit(x, y));
        self.over = hit.filter(|hit| !matches!(hit, Hit::Space(_)));
        for dot in &mut self.spaces {
            dot.hover.to(f32::from(hit == Some(Hit::Space(dot.id))));
        }
        self.awake = true;
    }

    pub fn press(&mut self, piece: Option<Piece>) {
        for (place, press) in self.press.iter_mut().enumerate() {
            press.to(f32::from(piece.is_some_and(|piece| piece as usize == place)));
        }
        self.awake = true;
    }

    fn content(&self, piece: Piece) -> f32 {
        match piece {
            Piece::Spaces => {
                self.spaces.iter().map(|dot| dot.width() + DOT_GAP * dot.presence.value).sum::<f32>() - DOT_GAP
            }
            Piece::Clock => self.clock_width.value + UNREAD * self.unread.value + QUIET * self.quiet.value,
            Piece::Limits => self.along_rings(0.0).1,
            Piece::Typing => self.typing_width.value,
            Piece::Status => self.along_marks(0.0).1,
            Piece::Film => LAMP + LAMP_GAP + self.film_width.value,
            Piece::Tray => self.tray_width(),
            Piece::World => self.world_width.value,
        }
    }

    fn presence(&self, piece: Piece) -> f32 {
        let shown = match piece {
            Piece::Spaces => f32::from(!self.spaces.is_empty()),
            Piece::Clock => f32::from(!self.clock.now.is_empty()),
            Piece::Limits => self.limits.value,
            Piece::Typing => self.typing_presence.value,
            Piece::Film => self.film_presence.value,
            Piece::Tray => self.tray.value,
            Piece::World => self.world_presence.value,
            Piece::Status => f32::from(self.along_marks(0.0).1 > 0.0),
        };
        shown.clamp(0.0, 1.0)
    }

    fn along_rings(&self, start: f32) -> (Vec<Round>, f32) {
        let mut x = start;
        let mut last: Option<&Ring> = None;
        let mut rings = Vec::new();
        for ring in &self.rings {
            let presence = ring.presence.value.clamp(0.0, 1.0);
            if let Some(last) = last {
                x += if last.provider == ring.provider { RING_GAP } else { BLOCK_GAP } * presence;
            }
            let arc = ring.arc.value.clamp(0.0, 1.0);
            let round =
                Round { x: x + RING * presence / 2.0, arc, provider: ring.provider, old: ring.old, opacity: presence };
            rings.push(round);
            x += RING * presence;
            last = Some(ring);
        }
        (rings, x - start)
    }

    fn along_marks(&self, start: f32) -> (Vec<(Mark, f32, f32)>, f32) {
        let cell = self.cell.as_ref();
        let cell_width = cell.map_or(0.0, |cell| CELL + CELL_GAP + cell.text_width.value);
        let marks = [
            (Mark::Bluetooth, self.bluetooth.value, ICON),
            (Mark::Network, self.link_presence.value, ICON),
            (Mark::Sound, self.sound_presence.value, ICON),
            (Mark::Battery, cell.map_or(0.0, |cell| cell.presence.value), cell_width),
        ];
        let mut x = start;
        let mut list = Vec::new();
        for (mark, presence, width) in marks {
            let presence = presence.clamp(0.0, 1.0);
            if presence > 0.0 {
                list.push((mark, x, presence));
                x += (width + ICON_GAP) * presence;
            }
        }
        let gap = list.last().map_or(0.0, |(_, _, presence)| ICON_GAP * presence);
        (list, x - gap - start)
    }

    fn spacing(&self) -> (f32, f32) {
        (between(GAP, 2.0, self.long.value), between(0.0, 4.0, self.long.value))
    }

    fn wide(&self, piece: Piece) -> f32 {
        (self.content(piece) + PAD * 2.0) * self.presence(piece)
    }

    pub fn places(&self) -> Vec<(Piece, Rect)> {
        let style = &self.style;
        let y = style.margin - (style.margin + style.height + 2.0) * (1.0 - self.reveal.value);
        let (gap, inset) = self.spacing();
        let wide = |piece: Piece| self.wide(piece);
        let rect = |x: f32, w: f32| Rect { x, y, w, h: style.height };
        let mut places = Vec::new();

        let mut start = style.side + inset;
        for piece in [Piece::Spaces, Piece::World] {
            let presence = self.presence(piece);
            if presence > 0.0 {
                places.push((piece, rect(start, wide(piece))));
                start += wide(piece) + gap * presence;
            }
        }
        let mut end = self.width - style.side - inset;
        for piece in [Piece::Status, Piece::Typing, Piece::Limits, Piece::Tray, Piece::Film] {
            let presence = self.presence(piece);
            if presence > 0.0 {
                let w = wide(piece);
                places.push((piece, rect(end - w, w)));
                end -= w + gap * presence;
            }
        }
        if self.presence(Piece::Clock) > 0.0 {
            let w = wide(Piece::Clock);
            let x = ((self.width - w) / 2.0).min(end - w).max(start);
            places.push((Piece::Clock, rect(x, w)));
        }
        places
    }

    pub fn plates(&self) -> Vec<Rect> {
        let mut plates: Vec<Rect> = self.places().into_iter().map(|(_, rect)| rect).collect();
        let long = self.long.value;
        if long <= 0.0 {
            return plates;
        }
        let y = plates.first().map_or(self.style.margin, |rect| rect.y);
        let whole = Rect { x: self.style.side, y, w: self.width - self.style.side * 2.0, h: self.style.height };
        if long >= 1.0 {
            return vec![whole];
        }
        plates.sort_by(|a, b| a.x.total_cmp(&b.x));
        let seams = plates.windows(2).map(|pair| (pair[0].x + pair[0].w + pair[1].x) / 2.0);
        let seams: Vec<f32> = std::iter::once(whole.x).chain(seams).chain([whole.x + whole.w]).collect();
        for (plate, edges) in plates.iter_mut().zip(seams.windows(2)) {
            let (left, right) = (between(plate.x, edges[0], long), between(plate.x + plate.w, edges[1], long));
            *plate = Rect { x: left, w: right - left, ..*plate };
        }
        plates
    }

    fn place(&self, piece: Piece) -> Option<Rect> {
        self.places().into_iter().find(|(p, _)| *p == piece).map(|(_, rect)| rect)
    }

    pub fn dots(&self) -> Vec<(u64, Rect)> {
        let Some(place) = self.place(Piece::Spaces) else { return Vec::new() };
        let mut x = place.x + PAD;
        let mut dots = Vec::new();
        for dot in &self.spaces {
            let (w, h) = (dot.width(), DOT * dot.presence.value);
            dots.push((dot.id, Rect { x, y: place.y + (place.h - h) / 2.0, w, h }));
            x += w + DOT_GAP * dot.presence.value;
        }
        dots
    }

    pub fn rings(&self) -> Vec<Round> {
        self.place(Piece::Limits).map_or_else(Vec::new, |place| self.along_rings(place.x + PAD).0)
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let (piece, _) = self.places().into_iter().find(|(_, rect)| rect.has(x, y))?;
        if piece == Piece::Spaces {
            let far = |rect: &Rect| (rect.x - x).max(x - rect.x - rect.w).max(0.0);
            let near = self.dots().into_iter().min_by(|a, b| far(&a.1).total_cmp(&far(&b.1)));
            return near.map(|(id, _)| Hit::Space(id));
        }
        if piece == Piece::Tray {
            return self.seat_at(x).map(Hit::Guest);
        }
        Some(Hit::Piece(piece))
    }

    fn springs(&mut self) -> Vec<&mut Spring> {
        let mut all = vec![
            &mut self.reveal,
            &mut self.long,
            &mut self.clock_width,
            &mut self.unread,
            &mut self.quiet,
            &mut self.limits,
            &mut self.typing_width,
            &mut self.typing_presence,
            &mut self.link_presence,
            &mut self.sound_presence,
            &mut self.bluetooth,
            &mut self.film_width,
            &mut self.film_presence,
            &mut self.world_width,
            &mut self.world_presence,
            &mut self.tray,
        ];
        all.extend(self.seats.iter_mut().flat_map(Seat::springs));
        all.extend(self.press.iter_mut().chain(&mut self.looks));
        all.extend(self.spaces.iter_mut().flat_map(|dot| [&mut dot.active, &mut dot.presence, &mut dot.hover]));
        all.extend(self.rings.iter_mut().flat_map(|ring| [&mut ring.arc, &mut ring.presence]));
        if let Some(cell) = &mut self.cell {
            all.extend([&mut cell.fill, &mut cell.presence, &mut cell.charging, &mut cell.text_width]);
        }
        all
    }

    pub fn step(&mut self, dt: f32) -> bool {
        let motion = self.motion;
        let radius = self.style.radius - 3.0;
        let inside = |r: Rect| Rect { x: r.x + 3.0, y: r.y + 3.0, w: r.w - 6.0, h: r.h - 6.0 };
        let over = self.over.and_then(|hit| match hit {
            Hit::Piece(piece) => self.place(piece).map(inside),
            Hit::Guest(index) => self.seat_spot(index),
            Hit::Space(_) => None,
        });
        self.glide.aim(over.map(|spot| (spot, radius)));
        self.world_presence.to(f32::from(self.has_room_abroad()));
        let mut moving = self.glide.step(dt, motion);
        for spring in self.springs() {
            if !motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        }
        self.wear_looks();
        moving |= self.clock.step(dt, motion) | self.typing.step(dt, motion) | self.film.step(dt, motion);
        moving |= self.link.step(dt, motion) | self.sound.step(dt, motion) | self.world.step(dt, motion);
        if let Some(cell) = &mut self.cell {
            moving |= cell.text.step(dt, motion);
        }
        for seat in &mut self.seats {
            moving |= seat.step(dt, motion);
        }
        self.seats.retain(|seat| !seat.is_gone());
        self.spaces.retain(|dot| dot.presence.target() > 0.0 || dot.presence.value > 0.0);
        self.rings.retain(|ring| ring.presence.target() > 0.0 || ring.presence.value > 0.0);
        moving |= self.has_room_abroad() != (self.world_presence.target() > 0.0);
        self.awake = moving;
        moving
    }
}

impl Sheet for Bar {
    fn size(&self) -> (f32, f32) {
        let room = |spring: &Spring| spring.value.max(spring.target());
        (self.width, (room(&self.looks[0]) + room(&self.looks[1]) + 2.0).ceil())
    }

    fn fit(&mut self, width: f32) {
        self.width = width;
        self.awake = true;
    }

    fn measure(&mut self, painter: &Painter, _: f32) {
        let size = self.style.text;
        self.widen(&|text| painter.measure(text, size));
    }

    fn plates(&self) -> Option<Vec<Row>> {
        Some(self.plates().into_iter().flat_map(|plate| rows(plate, self.style.radius)).collect())
    }

    fn is_glass(&self) -> bool {
        self.style.blur && self.style.solid < 1.0
    }

    fn takes_touch(&self) -> bool {
        true
    }

    fn step(&mut self, dt: f32) -> bool {
        self.step(dt)
    }

    fn at_rest(&self) -> bool {
        !self.awake
    }

    fn close(&mut self) {
        self.reveal.to(0.0);
        self.awake = true;
    }

    fn is_gone(&self) -> bool {
        self.reveal.target() == 0.0 && self.reveal.value == 0.0
    }

    fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        self.paint(painter, canvas, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::{Account, Provider, Window};

    fn bar(style: BarStyle) -> Bar {
        let mut bar = Bar::new(1920.0, true, &style);
        bar.set_spaces(&[space(1, true, true), space(2, false, true), space(3, false, true)]);
        bar.set_clock("Wed, Dec 30   01:20".into());
        settle(&mut bar);
        bar
    }

    fn space(id: u64, active: bool, used: bool) -> Space {
        Space { id, active, used }
    }

    fn measure(text: &str) -> f32 {
        text.chars().count() as f32 * 7.0
    }

    fn settle(bar: &mut Bar) {
        bar.widen(&measure);
        for _ in 0..600 {
            if !bar.step(1.0 / 60.0) {
                return;
            }
        }
        panic!("không bao giờ đứng yên");
    }

    fn at(bar: &Bar, piece: Piece) -> Rect {
        bar.places().into_iter().find(|(p, _)| *p == piece).map(|(_, rect)| rect).unwrap()
    }

    fn report(name: &str, provider: Provider, percent: Option<u8>) -> Report {
        let mut report = Report::new(Account::named(name, provider));
        if let Some(percent) = percent {
            report.take(Ok(vec![Window { name: "Week".into(), percent, resets: String::new() }]));
        }
        report
    }

    #[test]
    fn filming_shows_its_time_and_leaves_when_done() {
        let mut bar = bar(BarStyle::default());
        let there = |bar: &Bar| bar.places().iter().any(|(piece, _)| *piece == Piece::Film);
        assert!(!there(&bar));
        bar.tell(&Facts { film: Some(65), ..Facts::default() });
        settle(&mut bar);
        assert_eq!(bar.film.now, "1:05");
        let place = at(&bar, Piece::Film);
        assert_eq!(bar.hit(place.x + 9.0, place.y + 5.0), Some(Hit::Piece(Piece::Film)));
        bar.tell(&Facts { film: Some(3661), ..Facts::default() });
        assert_eq!(bar.film.now, "1:01:01");
        bar.tell(&Facts::default());
        settle(&mut bar);
        assert!(!there(&bar) && bar.film.now == "1:01:01");
    }

    fn guest(key: &str) -> Guest {
        let look = tiny_skia::Pixmap::new(32, 32).map(std::sync::Arc::new);
        Guest { key: key.into(), name: key.into(), look, ..Guest::default() }
    }

    fn crowd(bar: &mut Bar, keys: &[&str]) {
        bar.tell(&Facts { tray: keys.iter().map(|key| guest(key)).collect(), ..Facts::default() });
    }

    #[test]
    fn apps_in_the_background_each_get_a_place_of_their_own() {
        let mut bar = bar(BarStyle::default());
        assert!(bar.places().iter().all(|(piece, _)| *piece != Piece::Tray));
        crowd(&mut bar, &["a", "b", "c"]);
        settle(&mut bar);
        let places = bar.seat_places();
        for (index, place) in places.iter().enumerate() {
            assert_eq!(bar.hit(place.x + 8.0, 20.0), Some(Hit::Guest(index)));
            assert_eq!(bar.guest_middle(["a", "b", "c"][index]), Some(place.x + 8.0));
        }
        let whole = at(&bar, Piece::Tray);
        assert_eq!(bar.hit(whole.x + 1.0, 20.0), Some(Hit::Guest(0)));
        assert_eq!(bar.hit(whole.x + whole.w - 1.0, 20.0), Some(Hit::Guest(2)));
        assert_eq!(places[0].x - whole.x, whole.x + whole.w - places[2].x - places[2].w);
    }

    #[test]
    fn the_light_slides_from_one_app_to_the_next() {
        let mut bar = bar(BarStyle::default());
        crowd(&mut bar, &["a", "b"]);
        settle(&mut bar);
        let places = bar.seat_places();
        bar.point(Some((places[0].x + 8.0, 20.0)));
        settle(&mut bar);
        assert!(bar.glide.rect().x < places[0].x && bar.glide.rect().w < 30.0);
        bar.point(Some((places[1].x + 8.0, 20.0)));
        bar.step(0.05);
        let between = bar.glide.rect().x;
        assert!(between > places[0].x - 5.0 && between < places[1].x - 5.0);
    }

    #[test]
    fn an_app_that_quits_shrinks_away_and_cannot_be_clicked_meanwhile() {
        let mut bar = bar(BarStyle::default());
        crowd(&mut bar, &["a", "b"]);
        settle(&mut bar);
        let (wide, first) = (at(&bar, Piece::Tray).w, bar.seat_places()[0]);
        bar.point(Some((first.x + 8.0, 20.0)));
        crowd(&mut bar, &["b"]);
        bar.step(0.03);
        let now = at(&bar, Piece::Tray);
        assert!(now.w < wide && now.w > wide - 26.0);
        assert_eq!(bar.hit(now.x + 14.0, 20.0), Some(Hit::Guest(1)));
        settle(&mut bar);
        assert!(bar.seats.len() == 1 && bar.guest(0).unwrap().key == "b");
        crowd(&mut bar, &[]);
        settle(&mut bar);
        assert!(bar.seats.is_empty() && bar.places().iter().all(|(piece, _)| *piece != Piece::Tray));
    }

    #[test]
    fn the_input_method_shows_once_and_the_tray_can_be_off() {
        let typing = Guest { name: "Fcitx".into(), ..guest("f") };
        let facts = Facts { tray: vec![typing, guest("a")], ..Facts::default() };
        let seats = |style: BarStyle| {
            let mut bar = bar(style);
            bar.tell(&facts);
            bar.seats.len()
        };
        assert_eq!(seats(BarStyle::default()), 1);
        assert_eq!(seats(BarStyle { typing: false, ..BarStyle::default() }), 2);
        assert_eq!(seats(BarStyle { tray: false, ..BarStyle::default() }), 0);
    }

    fn abroad(city: &str, clock: &str, days: i64, shown: bool) -> Place {
        let (zone, about) = (format!("X/{city}"), String::new());
        Place { zone, city: city.into(), clock: clock.into(), about, days, shown }
    }

    fn has_world(bar: &Bar) -> bool {
        bar.places().iter().any(|(piece, _)| *piece == Piece::World)
    }

    #[test]
    fn the_chosen_place_abroad_stands_beside_the_slides() {
        let mut bar = bar(BarStyle::default());
        assert!(!has_world(&bar));
        let world = vec![abroad("London", "01:04", 0, false), abroad("New York", "20:04", -1, true)];
        bar.tell(&Facts { world, ..Facts::default() });
        bar.widen(&measure);
        bar.step(1.0 / 60.0);
        let coming = at(&bar, Piece::World).w;
        settle(&mut bar);
        assert_eq!(bar.world.now, "New York 20:04 −1");
        let (spaces, place) = (at(&bar, Piece::Spaces), at(&bar, Piece::World));
        assert!(coming < place.w);
        assert_eq!(place.x, spaces.x + spaces.w + GAP);
        assert_eq!(place.w, measure("New York 20:04 −1") + PAD * 2.0);
        assert_eq!(bar.hit(place.x + 20.0, place.y + 5.0), Some(Hit::Piece(Piece::World)));
        bar.tell(&Facts::default());
        bar.step(1.0 / 60.0);
        assert!(has_world(&bar));
        settle(&mut bar);
        assert!(!has_world(&bar) && bar.at_rest());
    }

    #[test]
    fn the_place_abroad_steps_aside_when_the_bar_is_full() {
        let mut bar = bar(BarStyle::default());
        bar.tell(&Facts { world: vec![abroad("New York", "20:04", -1, true)], ..Facts::default() });
        settle(&mut bar);
        bar.fit(400.0);
        settle(&mut bar);
        assert!(!has_world(&bar));
        bar.fit(1920.0);
        settle(&mut bar);
        assert!(has_world(&bar));
    }

    #[test]
    fn a_piece_may_leave_from_under_the_pointer() {
        let mut bar = bar(BarStyle::default());
        bar.tell(&Facts { typing: Some("VI".into()), ..Facts::default() });
        settle(&mut bar);
        let place = at(&bar, Piece::Typing);
        bar.point(Some((place.x + place.w / 2.0, place.y + 5.0)));
        settle(&mut bar);
        bar.tell(&Facts::default());
        let mut canvas = tiny_skia::Pixmap::new(1920, 42).unwrap();
        while bar.step(1.0 / 144.0) {
            canvas.fill(tiny_skia::Color::TRANSPARENT);
            bar.paint(&Painter::default(), &mut canvas.as_mut(), 1.0);
        }
        assert!(bar.places().iter().all(|(piece, _)| *piece != Piece::Typing));
    }

    #[test]
    fn the_language_button_says_which_one_and_hides_without_a_choice() {
        let mut bar = bar(BarStyle::default());
        assert!(bar.places().iter().all(|(piece, _)| *piece != Piece::Typing));
        bar.tell(&Facts { typing: Some("VI".into()), ..Facts::default() });
        settle(&mut bar);
        assert_eq!(bar.typing.now, "VI");
        let wide = at(&bar, Piece::Typing);
        assert_eq!(bar.hit(wide.x + wide.w / 2.0, wide.y + 5.0), Some(Hit::Piece(Piece::Typing)));
        bar.tell(&Facts { typing: Some("EN".into()), ..Facts::default() });
        assert_eq!((bar.typing.now.as_str(), bar.typing.before.as_deref()), ("EN", Some("VI")));
        bar.tell(&Facts::default());
        settle(&mut bar);
        assert!(bar.places().iter().all(|(piece, _)| *piece != Piece::Typing));
        bar.set_style(&BarStyle { typing: false, ..BarStyle::default() });
        bar.tell(&Facts { typing: Some("VI".into()), ..Facts::default() });
        settle(&mut bar);
        assert!(bar.places().iter().all(|(piece, _)| *piece != Piece::Typing));
    }

    #[test]
    fn islands_sit_at_both_ends_and_the_clock_in_the_middle() {
        let style = BarStyle::default();
        let mut bar = bar(style.clone());
        bar.set_battery(Some(Battery { percent: 79, charging: false, plugged: true }));
        settle(&mut bar);
        let (spaces, clock, status) = (at(&bar, Piece::Spaces), at(&bar, Piece::Clock), at(&bar, Piece::Status));
        assert_eq!(spaces.x, style.side);
        assert!((clock.x + clock.w / 2.0 - 960.0).abs() < 0.6, "{clock:?}");
        assert!((status.x + status.w - (1920.0 - style.side)).abs() < 0.6, "{status:?}");
        assert!([spaces, clock, status].iter().all(|r| r.y == style.margin && r.h == style.height));
        assert_eq!(bar.plates().len(), bar.places().len());
    }

    #[test]
    fn a_long_bar_is_one_plate_with_the_same_pieces() {
        let bar = bar(BarStyle { islands: false, ..BarStyle::default() });
        let plate = bar.plates()[0];
        assert_eq!(bar.plates().len(), 1);
        assert!(bar.places().iter().all(|(_, r)| r.x >= plate.x && r.x + r.w <= plate.x + plate.w));
        assert_eq!(plate.w, 1920.0 - 2.0 * BarStyle::default().side);
    }

    #[test]
    fn new_looks_glide_in() {
        let mut bar = bar(BarStyle::default());
        let old = bar.style.clone();
        let new = BarStyle { height: 44.0, margin: 0.0, radius: 4.0, solid: 0.3, ..old.clone() };
        bar.set_style(&new);
        bar.step(1.0 / 60.0);
        let now = &bar.style;
        assert!(now.height > old.height && now.height < 44.0 && now.margin < old.margin && now.margin > 0.0);
        assert!(now.radius < old.radius && now.radius > 4.0 && now.solid < old.solid && now.solid > 0.3);
        assert!(bar.size().1 >= bar.plates()[0].y + bar.plates()[0].h);
        settle(&mut bar);
        assert_eq!(bar.style, new);
        assert_eq!(bar.size().1, 46.0);
    }

    #[test]
    fn islands_grow_into_one_long_bar_and_back() {
        let mut bar = bar(BarStyle::default());
        bar.set_battery(Some(Battery { percent: 79, charging: false, plugged: true }));
        settle(&mut bar);
        let apart = bar.plates();
        bar.set_style(&BarStyle { islands: false, ..BarStyle::default() });
        for _ in 0..8 {
            bar.step(1.0 / 60.0);
        }
        let mut during = bar.plates();
        during.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert_eq!(during.len(), apart.len());
        assert!(during.iter().map(|r| r.w).sum::<f32>() > apart.iter().map(|r| r.w).sum::<f32>());
        assert!(during.windows(2).all(|p| p[0].x + p[0].w <= p[1].x + 0.01), "{during:?}");
        settle(&mut bar);
        assert_eq!(bar.plates().len(), 1);
        bar.set_style(&BarStyle::default());
        settle(&mut bar);
        assert_eq!(bar.plates(), apart);
    }

    #[test]
    fn nothing_overlaps_on_a_narrow_screen() {
        for islands in [true, false] {
            let mut bar = bar(BarStyle { islands, ..BarStyle::default() });
            bar.width = 640.0;
            bar.set_reports(&["a", "b", "c", "d", "e"].map(|n| report(n, Provider::Claude, Some(40))));
            bar.set_spaces(&(1..=9).map(|id| space(id, id == 4, true)).collect::<Vec<_>>());
            bar.set_battery(Some(Battery { percent: 100, charging: true, plugged: true }));
            settle(&mut bar);
            let mut rects: Vec<Rect> = bar.places().into_iter().map(|(_, r)| r).collect();
            rects.sort_by(|a, b| a.x.total_cmp(&b.x));
            assert!(rects.windows(2).all(|p| p[0].x + p[0].w <= p[1].x), "{rects:?}");
            assert!(rects.last().unwrap().x + rects.last().unwrap().w <= 640.0);
        }
    }

    #[test]
    fn changing_the_slide_glides_and_then_rests() {
        let mut bar = bar(BarStyle::default());
        let before = bar.dots();
        bar.set_spaces(&[space(1, false, true), space(2, true, true), space(3, false, true)]);
        bar.step(1.0 / 60.0);
        let during = bar.dots();
        assert!(during[0].1.w < before[0].1.w && during[0].1.w > before[1].1.w, "{during:?}");
        settle(&mut bar);
        assert!((bar.dots()[1].1.w - before[0].1.w).abs() < 0.1);
        assert!(bar.at_rest());
    }

    #[test]
    fn empty_slides_are_left_out_unless_you_stand_there() {
        let mut bar = bar(BarStyle::default());
        bar.set_spaces(&[space(1, true, true), space(2, false, false)]);
        settle(&mut bar);
        assert_eq!(bar.dots().iter().map(|(id, _)| *id).collect::<Vec<_>>(), [1]);
        bar.set_spaces(&[space(1, false, true), space(2, true, false)]);
        bar.step(1.0 / 60.0);
        assert!(bar.dots()[1].1.w < 8.0);
        settle(&mut bar);
        assert_eq!(bar.dots().len(), 2);
    }

    #[test]
    fn a_click_finds_the_slide_or_the_piece() {
        let bar = bar(BarStyle::default());
        let (id, dot) = bar.dots()[2];
        let middle = BarStyle::default().margin + BarStyle::default().height / 2.0;
        assert_eq!(bar.hit(dot.x + dot.w / 2.0, middle), Some(Hit::Space(id)));
        assert_eq!(bar.hit(dot.x + dot.w / 2.0, BarStyle::default().margin + 2.0), Some(Hit::Space(id)));
        assert_eq!(bar.hit(960.0, middle), Some(Hit::Piece(Piece::Clock)));
        assert_eq!(bar.hit(600.0, middle), None);
    }

    #[test]
    fn rings_come_in_blocks_and_grow_to_their_share() {
        let mut bar = bar(BarStyle::default());
        assert!(bar.places().iter().all(|(piece, _)| *piece != Piece::Limits));
        bar.set_reports(&[
            report("a", Provider::Claude, Some(50)),
            report("b", Provider::Claude, None),
            report("c", Provider::Codex, Some(8)),
        ]);
        bar.step(1.0 / 60.0);
        assert!(bar.rings()[0].arc < 0.2);
        settle(&mut bar);
        let rings = bar.rings();
        assert!((rings[0].arc - 0.5).abs() < 0.01 && rings[1].arc == 0.0 && (rings[2].arc - 0.08).abs() < 0.01);
        assert!(rings[2].x - rings[1].x > rings[1].x - rings[0].x);
        let place = at(&bar, Piece::Limits);
        assert!(rings.iter().all(|ring| place.has(ring.x, place.y + 10.0)));
    }

    #[test]
    fn a_new_minute_fades_only_what_changed() {
        let mut bar = bar(BarStyle::default());
        let wide = at(&bar, Piece::Clock).w;
        bar.set_clock("Wed, Dec 30   01:21".into());
        bar.widen(&measure);
        assert!(bar.step(1.0 / 60.0));
        assert_eq!(at(&bar, Piece::Clock).w, wide);
        settle(&mut bar);
        bar.set_clock("Wed, Dec 30   01:21".into());
        assert!(!bar.step(1.0 / 60.0));
    }

    #[test]
    fn without_motion_everything_lands_at_once() {
        let mut bar = Bar::new(1920.0, false, &BarStyle::default());
        bar.set_spaces(&[space(1, true, true), space(2, false, true)]);
        bar.widen(&measure);
        assert!(!bar.step(1.0 / 60.0));
        assert_eq!(bar.dots().len(), 2);
    }

    #[test]
    fn the_clock_makes_room_for_what_is_unread_and_for_silence() {
        let mut bar = bar(BarStyle::default());
        let width = |bar: &Bar| at(bar, Piece::Clock).w;
        let bare = width(&bar);
        let mut facts = Facts::default();
        facts.book.take(crate::notify::Note { id: 1, ..Default::default() }, true);
        bar.tell(&facts);
        settle(&mut bar);
        let unread = width(&bar);
        assert!(unread > bare);
        facts.quiet = true;
        bar.tell(&facts);
        settle(&mut bar);
        assert!(width(&bar) > unread);
        facts.quiet = false;
        facts.book.read_all();
        bar.tell(&facts);
        settle(&mut bar);
        assert_eq!(width(&bar), bare);
    }

    #[test]
    fn the_clock_reads_in_twenty_four_or_twelve_hours() {
        let at = chrono::NaiveDate::from_ymd_opt(2026, 12, 5).and_then(|day| day.and_hms_opt(15, 4, 0)).unwrap();
        assert_eq!(clock_text(&at, false), "Sat, Dec 5   15:04");
        assert_eq!(clock_text(&at, true), "Sat, Dec 5   3:04 PM");
    }
}
