use crate::{
    anim::{Spring, clear},
    glide::Glide,
    render::{self, CLEAR},
    view::Rect,
};
use tiny_skia::PixmapMut;

pub const GAP: f32 = 8.0;
pub const RADIUS: f32 = 16.0;
const SOFT: f32 = 14.0;
const NOTCH: f32 = 3.0;
const RENEWED: f32 = 0.35;

pub trait Block {
    fn height(&self) -> f32;
}

#[derive(Debug)]
pub struct Item<B> {
    pub block: B,
    pub y: Spring,
    pub seen: Spring,
    pub over: Spring,
}

impl<B: Block> Item<B> {
    pub fn stays(&self) -> bool {
        self.seen.target() > 0.0
    }

    pub fn shown(&self) -> f32 {
        clear(1.0 - self.seen.value.clamp(0.0, 1.0))
    }
}

#[derive(Debug)]
pub struct Stack<B> {
    pub items: Vec<Item<B>>,
    pub view: Rect,
    pub room: f32,
    pub scroll: Spring,
    pub lamp: Glide,
    inset: f32,
}

fn cut(at: Rect, view: Rect) -> Option<Rect> {
    let (top, bottom) = (at.y.max(view.y), (at.y + at.h).min(view.y + view.h));
    (bottom > top).then_some(Rect { y: top, h: bottom - top, ..at })
}

impl<B: Block> Stack<B> {
    pub fn new(view: Rect, inset: f32) -> Self {
        Self { items: Vec::new(), view, room: view.h, scroll: Spring::new(0.0, 20.0), lamp: Glide::default(), inset }
    }

    pub fn staying(&self) -> impl Iterator<Item = &Item<B>> {
        self.items.iter().filter(|item| item.stays())
    }

    pub fn is_empty(&self) -> bool {
        self.staying().next().is_none()
    }

    pub fn fill<W>(&mut self, wanted: Vec<W>, same: impl Fn(&B, &W) -> Option<bool>, make: impl Fn(W) -> B) {
        let mut old: Vec<(usize, Item<B>)> = std::mem::take(&mut self.items).into_iter().enumerate().collect();
        for want in wanted {
            let known = old.iter().position(|(_, item)| item.stays() && same(&item.block, &want).is_some());
            let item = match known.map(|place| old.remove(place).1) {
                Some(item) if same(&item.block, &want) == Some(true) => item,
                known => {
                    let mut seen = Spring::new(if known.is_some() { RENEWED } else { 0.0 }, 20.0);
                    seen.to(1.0);
                    let y = known.map_or(Spring::new(f32::NAN, 18.0), |item| item.y);
                    Item { block: make(want), y, seen, over: Spring::new(0.0, 24.0) }
                }
            };
            self.items.push(item);
        }
        let mut y = 0.0;
        for item in &mut self.items {
            if item.y.value.is_nan() {
                item.y = Spring::new(y, 18.0);
            }
            item.y.to(y);
            y += item.block.height() + GAP;
        }
        for (place, mut item) in old {
            item.seen.to(0.0);
            self.items.insert(place.min(self.items.len()), item);
        }
        self.scroll.to(self.scroll.target().min(self.furthest()));
    }

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        let items = self.items.iter_mut().flat_map(|item| [&mut item.y, &mut item.seen, &mut item.over]);
        std::iter::once(&mut self.scroll).chain(items)
    }

    pub fn snap(&mut self) {
        self.springs().for_each(Spring::snap);
    }

    pub fn step(&mut self, dt: f32, motion: bool) -> bool {
        let mut moving = false;
        for spring in self.springs() {
            if !motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        }
        self.items.retain(|item| item.stays() || item.seen.value > 0.0);
        moving
    }

    pub fn at_rest(&self) -> bool {
        let items = self.items.iter().flat_map(|item| [&item.y, &item.seen, &item.over]);
        self.lamp.at_rest() && self.scroll.resting() && items.into_iter().all(Spring::resting)
    }

    pub fn furthest(&self) -> f32 {
        let long: f32 = self.staying().map(|item| item.block.height() + GAP).sum();
        (long - GAP - self.room).max(0.0)
    }

    pub fn wheel(&mut self, distance: f32) {
        self.scroll.to((self.scroll.target() + distance * NOTCH).clamp(0.0, self.furthest()));
    }

    pub fn reveal(&mut self, place: usize) {
        let Some((y, h)) = self.staying().nth(place).map(|item| (item.y.target(), item.block.height())) else { return };
        let top = self.scroll.target().min(y).max(y + h - self.room);
        self.scroll.to(top.clamp(0.0, self.furthest()));
    }

    pub fn top(&self) -> f32 {
        self.view.y - self.scroll.value
    }

    pub fn whole(&self, item: &Item<B>) -> Rect {
        let w = self.view.w - self.inset * 2.0;
        Rect { x: self.view.x + self.inset, y: item.y.value, w, h: item.block.height() }
    }

    pub fn place(&self, item: &Item<B>) -> Rect {
        let whole = self.whole(item);
        Rect { y: whole.y + self.top(), ..whole }
    }

    pub fn within(&self, at: Rect) -> Option<Rect> {
        cut(at, self.view)
    }

    pub fn is_visible(&self, item: &Item<B>) -> bool {
        item.seen.value > 0.0 && self.within(self.place(item)).is_some()
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        scale: f32,
        ground: impl Fn(&mut PixmapMut, &Item<B>, Rect),
        front: impl Fn(&mut PixmapMut, &Item<B>, Rect),
    ) {
        let (width, lines) = (canvas.width(), canvas.height());
        let line = |y: f32| ((y * scale).round().max(0.0) as u32).min(lines);
        let (from, to) = (line(self.view.y), line(self.view.y + self.view.h));
        let row = width as usize * 4;
        let part = &mut canvas.data_mut()[from as usize * row..to as usize * row];
        let Some(mut list) = PixmapMut::from_bytes(part, width, to - from) else { return };
        let up = from as f32 / scale;
        let visible: Vec<(&Item<B>, Rect)> = self
            .items
            .iter()
            .filter(|item| self.is_visible(item))
            .map(|item| (item, self.place(item)))
            .map(|(item, at)| (item, Rect { y: at.y - up, ..at }))
            .collect();
        for (item, at) in &visible {
            render::pane(&mut list, *at, RADIUS, CLEAR, item.shown(), scale);
            ground(&mut list, item, *at);
        }
        self.lamp.paint(&mut list, (0.0, self.top() - up), 0.11, scale);
        for (item, at) in &visible {
            front(&mut list, item, *at);
        }
        self.soften(&mut list, row, scale);
    }

    fn soften(&self, list: &mut PixmapMut, row: usize, scale: f32) {
        let above = self.scroll.value.max(0.0);
        let below = (self.furthest() - self.scroll.value).max(0.0);
        for (line, pixels) in list.data_mut().chunks_exact_mut(row).enumerate() {
            let y = (line as f32 + 0.5) / scale;
            let share = |inside: f32, more: f32| (inside / SOFT.min(more).max(0.01)).clamp(0.0, 1.0);
            let seen = (share(y, above).min(share(self.view.h - y, below)) * 256.0) as u16;
            if seen < 256 {
                pixels.iter_mut().for_each(|part| *part = ((u16::from(*part) * seen) >> 8) as u8);
            }
        }
    }
}
