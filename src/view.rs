use crate::{
    anim::Spring,
    config::DockStyle,
    dock::Item,
    flip::{Flip, Hinge, Swing},
    glass::{Row, rows},
    glide::Glide,
};
use std::f32::consts::PI;

pub const BOTTOM: f32 = 8.0;
pub const SURFACE_H: f32 = 320.0;
pub const EDGE: f32 = 3.0;
pub const EDGE_W: f32 = 400.0;
pub const MENU_PAD: f32 = 6.0;
pub const HOP_SECS: f32 = 0.6;
const LONGEST_WAIT: f32 = 8.0;
pub const MENU_RADIUS: f32 = 14.0;
const BASE_ICON: f32 = 48.0;
const BASE_TEXT: f32 = 13.0;

pub fn dock_height(icon: f32) -> f32 {
    icon * 1.5
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    Icon(usize),
    Row(MenuRow),
    Dock,
    Outside,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MenuRow {
    New,
    Pin,
    Close,
}

#[derive(Debug)]
pub struct Slot {
    pub item: Item,
    pub presence: Spring,
    pub hover: Spring,
    pub press: Spring,
    pub dot: Spring,
    pub focus: Spring,
    pub hop: Option<f32>,
}

impl Slot {
    fn new(presence: f32) -> Self {
        Self {
            item: Item::default(),
            presence: Spring::new(presence, 20.0),
            hover: Spring::new(0.0, 26.0),
            press: Spring::new(0.0, 40.0),
            dot: Spring::new(0.0, 20.0),
            focus: Spring::new(0.0, 20.0),
            hop: None,
        }
    }

    pub fn lift(&self) -> f32 {
        self.hop.map_or(0.0, |beats| (beats.fract() * PI).sin() * 0.75)
    }

    fn has_windows(&self) -> bool {
        self.item.runs()
    }

    fn is_leaving(&self) -> bool {
        self.presence.target() == 0.0
    }
}

#[derive(Debug)]
pub struct Menu {
    pub id: String,
    pub rows: Vec<MenuRow>,
    pub open: Swing,
    pub glide: Glide,
}

#[derive(Debug)]
pub struct View {
    pub width: f32,
    pub slots: Vec<Slot>,
    pub reveal: Spring,
    pub menu: Option<Menu>,
    next_menu: Option<String>,
    pub text: f32,
    pub names: bool,
    pub away: bool,
    pub glide: Glide,
    size: Spring,
    radius: Spring,
    solid: Spring,
    hushed: Spring,
    blur: bool,
    motion: bool,
    primed: bool,
}

impl View {
    pub fn new(width: f32, motion: bool, style: &DockStyle) -> Self {
        Self {
            width,
            slots: Vec::new(),
            reveal: Spring::new(0.0, 22.0),
            menu: None,
            next_menu: None,
            text: style.text,
            names: style.names,
            away: false,
            glide: Glide::default(),
            size: Spring::new(style.icon, 20.0),
            radius: Spring::new(style.radius, 20.0),
            solid: Spring::new(style.solid, 20.0),
            hushed: Spring::new(0.0, 24.0),
            blur: style.blur,
            motion,
            primed: false,
        }
    }

    pub fn set_style(&mut self, style: &DockStyle) {
        self.size.to(style.icon);
        self.radius.to(style.radius);
        self.solid.to(style.solid);
        self.blur = style.blur;
        self.text = style.text;
        self.names = style.names;
    }

    pub fn icon_size(&self) -> f32 {
        self.size.value
    }

    pub fn radius(&self) -> f32 {
        self.radius.value * self.unit()
    }

    pub fn hush(&mut self, on: bool) {
        self.hushed.to(f32::from(on));
    }

    pub fn voice(&self) -> f32 {
        1.0 - self.hushed.value.clamp(0.0, 1.0)
    }

    pub fn solid(&self) -> f32 {
        self.solid.value
    }

    pub fn plates(&self) -> Vec<Row> {
        if !self.blur || self.solid.value >= 1.0 {
            return Vec::new();
        }
        let dock = self.dock();
        let mut plates = Vec::new();
        if !self.slots.is_empty() && dock.y < SURFACE_H {
            plates = rows(dock, self.radius());
            plates.retain(|row| row.1 < SURFACE_H as i32);
        }
        if let Some(menu) = self.menu_sheet() {
            plates.extend(menu.rows(MENU_RADIUS));
        }
        plates
    }

    pub fn menu_sheet(&self) -> Option<Flip> {
        Some(Flip::swung(self.menu_rect()?, Hinge::Bottom, &self.menu.as_ref()?.open, false))
    }

    pub fn unit(&self) -> f32 {
        self.size.value / BASE_ICON
    }

    pub fn row_height(&self) -> f32 {
        self.text / BASE_TEXT * 34.0
    }

    fn gap(&self) -> f32 {
        self.unit() * 10.0
    }

    pub fn sync(&mut self, items: Vec<Item>) -> bool {
        let staying = self.slots.iter().filter(|s| !s.is_leaving()).map(|s| &s.item);
        if self.primed && staying.eq(&items) {
            return false;
        }
        let mut old: Vec<Slot> = std::mem::take(&mut self.slots);
        let order: Vec<String> = old.iter().map(|s| s.item.id.clone()).collect();
        let start = if self.primed { 0.0 } else { 1.0 };
        self.primed = true;

        for item in items {
            let mut slot = match old.iter().position(|s| s.item.id == item.id) {
                Some(at) => old.remove(at),
                None => Slot::new(start),
            };
            slot.presence.to(1.0);
            slot.dot.to(match (item.here.is_empty(), item.runs()) {
                (false, _) => 1.0,
                (true, true) => 0.45,
                (true, false) => 0.0,
            });
            slot.focus.to(f32::from(item.focused.is_some()));
            slot.item = item;
            self.slots.push(slot);
        }

        for mut slot in old {
            slot.presence.to(0.0);
            let before = order.iter().position(|id| *id == slot.item.id).unwrap_or(0);
            let at = order[..before]
                .iter()
                .rev()
                .find_map(|id| self.slots.iter().position(|s| s.item.id == *id))
                .map_or(0, |at| at + 1);
            self.slots.insert(at, slot);
        }
        true
    }

    pub fn show(&mut self, shown: bool) {
        self.reveal.to(f32::from(shown && !self.away));
    }

    pub fn at_rest(&self) -> bool {
        let slots = self.slots.iter().flat_map(|s| [&s.presence, &s.hover, &s.press, &s.dot, &s.focus]);
        [&self.reveal, &self.size, &self.radius, &self.solid, &self.hushed]
            .into_iter()
            .chain(slots)
            .all(Spring::resting)
            && self.slots.iter().all(|s| s.hop.is_none())
            && self.glide.at_rest()
            && self.menu.iter().all(|m| m.glide.at_rest() && m.open.at_rest())
    }

    pub fn step(&mut self, dt: f32) -> bool {
        let motion = self.motion;
        self.glide.aim(self.under_pointer());
        let mut moving = self.glide.step(dt, motion);
        if let Some(menu) = &mut self.menu {
            moving |= menu.glide.step(dt, motion) | menu.open.step(dt, motion);
        }
        let mut run = |spring: &mut Spring| {
            if !motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        };
        run(&mut self.reveal);
        run(&mut self.size);
        run(&mut self.radius);
        run(&mut self.solid);
        run(&mut self.hushed);
        for slot in &mut self.slots {
            for spring in [&mut slot.presence, &mut slot.hover, &mut slot.press, &mut slot.dot, &mut slot.focus] {
                run(spring);
            }
        }
        for slot in &mut self.slots {
            let opening = !slot.has_windows();
            slot.hop = slot.hop.filter(|_| motion).and_then(|before| {
                let beats = before + dt / HOP_SECS;
                let waiting = opening && beats * HOP_SECS < LONGEST_WAIT;
                (waiting || beats.floor() == before.floor()).then_some(beats)
            });
            moving |= slot.hop.is_some();
        }
        self.slots.retain(|s| !s.is_leaving() || s.presence.value > 0.0);
        if self.menu.as_ref().is_some_and(|m| m.open.is_gone()) {
            self.menu = None;
            let next = self.next_menu.take().and_then(|id| self.slots.iter().position(|slot| slot.item.id == id));
            if let Some(index) = next {
                self.open_menu(index);
                moving = true;
            }
        }
        moving
    }

    fn under_pointer(&self) -> Option<(Rect, f32)> {
        let over = self.slots.iter().position(|slot| slot.hover.target() > 0.0 && !slot.is_leaving())?;
        let (dock, icon, around, edge) = (self.dock(), self.icon(over), self.gap() * 0.35, 5.0 * self.unit());
        let at = Rect { x: icon.x - around - dock.x, y: edge, w: icon.w + around * 2.0, h: dock.h - edge * 2.0 };
        Some((at, (self.radius() - edge).max(4.0)))
    }

    pub fn dock(&self) -> Rect {
        let step = self.icon_size() + self.gap();
        let icons: f32 = self.slots.iter().map(|s| s.presence.value * step).sum();
        let w = (icons - self.gap()).max(0.0) + self.gap() * 2.0;
        let h = dock_height(self.icon_size());
        let hidden = ((1.0 - self.reveal.value) * (h + BOTTOM + 4.0)).round();
        Rect { x: (self.width - w) / 2.0, y: SURFACE_H - BOTTOM - h + hidden, w, h }
    }

    pub fn dock_when_shown(&self) -> Rect {
        let dock = self.dock();
        Rect { y: SURFACE_H - BOTTOM - dock.h, ..dock }
    }

    pub fn icon(&self, index: usize) -> Rect {
        let dock = self.dock();
        let size = self.icon_size();
        let before: f32 = self.slots[..index].iter().map(|s| s.presence.value * (size + self.gap())).sum();
        Rect {
            x: dock.x + self.gap() + before,
            y: dock.y + size / 6.0,
            w: size * self.slots[index].presence.value,
            h: size,
        }
    }

    pub fn menu_rect(&self) -> Option<Rect> {
        let menu = self.menu.as_ref()?;
        let index = self.slots.iter().position(|s| s.item.id == menu.id);
        let dock = self.dock();
        let anchor = index.map_or(dock, |i| self.icon(i));
        let w = self.text / BASE_TEXT * 200.0;
        let h = menu.rows.len() as f32 * self.row_height() + MENU_PAD * 2.0;
        let x = anchor.x + (anchor.w - w) / 2.0;
        Some(Rect { x: x.clamp(0.0, (self.width - w).max(0.0)), y: dock.y - 10.0 - h, w, h })
    }

    pub fn hit(&self, x: f32, y: f32) -> Hit {
        if let (Some(menu), Some(rect)) = (&self.menu, self.menu_rect())
            && !menu.open.is_closing()
            && rect.has(x, y)
        {
            let row = ((y - rect.y - MENU_PAD) / self.row_height()).max(0.0) as usize;
            return Hit::Row(menu.rows[row.min(menu.rows.len() - 1)]);
        }
        let dock = self.dock();
        if !(Rect { h: SURFACE_H - dock.y, ..dock }).has(x, y) {
            return Hit::Outside;
        }
        let around = self.gap() / 2.0;
        (0..self.slots.len())
            .find(|&i| {
                let r = self.icon(i);
                !self.slots[i].is_leaving() && x >= r.x - around && x < r.x + r.w + around
            })
            .map_or(Hit::Dock, Hit::Icon)
    }

    pub fn input_rects(&self) -> [Rect; 2] {
        let whole = if self.away {
            return [Rect::default(); 2];
        } else if self.menu_is_open() {
            Rect { x: 0.0, y: 0.0, w: self.width, h: SURFACE_H }
        } else if self.reveal.target() > 0.0 {
            Rect { h: self.dock().h + BOTTOM, ..self.dock_when_shown() }
        } else {
            Rect::default()
        };
        let w = self.dock().w.max(EDGE_W).min(self.width);
        [Rect { x: (self.width - w) / 2.0, y: SURFACE_H - EDGE, w, h: EDGE }, whole]
    }

    pub fn point(&mut self, at: Option<(f32, f32)>) {
        let hit = at.map_or(Hit::Outside, |(x, y)| self.hit(x, y));
        let quiet = self.menu_is_open();
        for (i, slot) in self.slots.iter_mut().enumerate() {
            slot.hover.to(f32::from(!quiet && hit == Hit::Icon(i)));
        }
        let (width, row_h) = (self.menu_rect().map_or(0.0, |rect| rect.w), self.row_height());
        if let Some(menu) = &mut self.menu {
            let over = menu.rows.iter().position(|row| hit == Hit::Row(*row));
            menu.glide.aim(over.map(|row| {
                let y = MENU_PAD + row as f32 * row_h;
                (Rect { x: MENU_PAD, y, w: width - MENU_PAD * 2.0, h: row_h }, 9.0)
            }));
        }
    }

    pub fn open_menu(&mut self, index: usize) {
        let item = &self.slots[index].item;
        let mut rows = vec![MenuRow::New, MenuRow::Pin];
        if item.runs() {
            rows.push(MenuRow::Close);
        }
        let id = item.id.clone();
        self.next_menu = None;
        match &mut self.menu {
            Some(menu) if menu.id == id => {
                menu.rows = rows;
                menu.open.open();
            }
            Some(menu) => {
                menu.open.close();
                self.next_menu = Some(id);
            }
            None => self.menu = Some(Menu { id, glide: Glide::default(), rows, open: Swing::new(17.0, 22.0) }),
        }
    }

    pub fn press(&mut self, index: Option<usize>) {
        for (i, slot) in self.slots.iter_mut().enumerate() {
            slot.press.to(f32::from(index == Some(i)));
        }
    }

    pub fn hop(&mut self, index: usize) {
        self.slots[index].hop = Some(0.0);
    }

    pub fn close_menu(&mut self) {
        self.next_menu = None;
        if let Some(menu) = &mut self.menu {
            menu.open.close();
        }
    }

    pub fn menu_is_open(&self) -> bool {
        self.next_menu.is_some() || self.menu.as_ref().is_some_and(|m| !m.open.is_closing())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, here: &[u64]) -> Item {
        Item { id: id.into(), here: here.to_vec(), pinned: true, ..Item::default() }
    }

    fn rest(v: &mut View) {
        for _ in 0..1000 {
            if !v.step(1.0 / 144.0) {
                return;
            }
        }
        panic!("không dừng");
    }

    fn shown() -> View {
        let mut v = View::new(1000.0, true, &DockStyle::default());
        v.sync(vec![item("a", &[1]), item("b", &[])]);
        v.show(true);
        rest(&mut v);
        v
    }

    #[test]
    fn dock_is_centered_and_slides_below_the_edge_when_hidden() {
        let mut v = shown();
        let d = v.dock();
        assert_eq!(d.x + d.w / 2.0, 500.0);
        assert_eq!(d.y + d.h, SURFACE_H - BOTTOM);
        v.show(false);
        assert!(v.step(1.0 / 144.0));
        rest(&mut v);
        assert!(v.dock().y >= SURFACE_H);
    }

    #[test]
    fn glass_follows_the_dock_and_its_menu() {
        let mut v = shown();
        let d = v.dock();
        let inside =
            |rows: &[Row]| rows.iter().all(|r| r.0 as f32 >= d.x - 1.0 && (r.0 + r.2) as f32 <= d.x + d.w + 1.0);
        let alone = v.plates();
        assert!(!alone.is_empty() && inside(&alone));
        v.open_menu(0);
        rest(&mut v);
        assert!(v.plates().len() > alone.len());
        v.close_menu();
        v.show(false);
        rest(&mut v);
        assert!(v.plates().is_empty());
    }

    #[test]
    fn glass_can_be_turned_off_and_new_looks_glide() {
        let mut v = shown();
        v.set_style(&DockStyle { radius: 0.0, solid: 1.0, ..DockStyle::default() });
        v.step(1.0 / 144.0);
        assert!(v.radius() > 0.0 && v.radius() < 20.0 && v.solid() < 1.0);
        rest(&mut v);
        assert!(v.plates().is_empty());
        v.set_style(&DockStyle { blur: false, ..DockStyle::default() });
        rest(&mut v);
        assert!(v.plates().is_empty());
    }

    #[test]
    fn hidden_dock_only_takes_the_screen_edge() {
        let mut v = shown();
        assert!(v.input_rects()[1].h > 72.0);
        v.show(false);
        rest(&mut v);
        let [strip, whole] = v.input_rects();
        assert_eq!((strip.y, strip.h, whole), (SURFACE_H - EDGE, EDGE, Rect::default()));
    }

    #[test]
    fn a_pointer_that_called_the_dock_stays_on_it() {
        let mut v = View::new(1000.0, false, &DockStyle { icon: 35.0, ..DockStyle::default() });
        v.sync(vec![item("a", &[1]), item("b", &[])]);
        v.show(false);
        rest(&mut v);
        let strip = v.input_rects()[0];
        assert!(strip.w > v.dock().w);
        v.show(true);
        for moment in 0..2 {
            let (left, right, low) = (strip.x + 1.0, strip.x + strip.w - 1.0, SURFACE_H - 1.0);
            for x in [left, 500.0, right] {
                assert!(v.input_rects().iter().any(|area| area.has(x, low)), "{moment}: {x}");
            }
            rest(&mut v);
        }
        let beside = v.dock().x - 20.0;
        assert!(!v.input_rects().iter().any(|area| area.has(beside, v.dock().y + 5.0)));
    }

    #[test]
    fn icons_are_hit_in_order() {
        let v = shown();
        let r = v.icon(1);
        assert_eq!(v.hit(r.x + 5.0, r.y + 5.0), Hit::Icon(1));
        assert_eq!(v.hit(v.dock().x + 1.0, v.dock().y + 1.0), Hit::Dock);
        assert_eq!(v.hit(5.0, 5.0), Hit::Outside);
    }

    #[test]
    fn removed_app_shrinks_away_before_it_is_dropped() {
        let mut v = shown();
        let wide = v.dock().w;
        v.sync(vec![item("b", &[])]);
        v.step(1.0 / 144.0);
        assert_eq!(v.slots.len(), 2);
        assert!(v.dock().w < wide);
        rest(&mut v);
        assert_eq!(v.slots.iter().map(|s| s.item.id.as_str()).collect::<Vec<_>>(), ["b"]);
    }

    #[test]
    fn new_app_grows_in_at_its_place() {
        let mut v = shown();
        v.sync(vec![item("a", &[1]), item("c", &[4]), item("b", &[])]);
        assert_eq!(v.slots[1].item.id, "c");
        assert_eq!(v.slots[1].presence.value, 0.0);
        rest(&mut v);
        assert_eq!(v.slots[1].presence.value, 1.0);
    }

    #[test]
    fn app_returning_while_leaving_grows_back() {
        let mut v = shown();
        v.sync(vec![item("b", &[])]);
        v.step(1.0 / 144.0);
        v.sync(vec![item("a", &[1]), item("b", &[])]);
        rest(&mut v);
        assert_eq!(v.slots.len(), 2);
        assert_eq!(v.slots[0].presence.value, 1.0);
    }

    #[test]
    fn hover_follows_pointer_and_fades_when_it_leaves() {
        let mut v = shown();
        let r = v.icon(0);
        v.point(Some((r.x + 5.0, r.y + 5.0)));
        assert_eq!((v.slots[0].hover.target(), v.slots[1].hover.target()), (1.0, 0.0));
        v.point(None);
        assert_eq!(v.slots[0].hover.target(), 0.0);
    }

    #[test]
    fn a_menu_asked_for_again_turns_back_from_where_it_was() {
        let mut v = shown();
        v.open_menu(0);
        rest(&mut v);
        v.close_menu();
        v.step(0.03);
        let seen = v.menu.as_ref().unwrap().open.shown();
        assert!(seen > 0.1 && seen < 1.0);
        v.open_menu(0);
        assert!(v.menu_is_open() && (v.menu.as_ref().unwrap().open.shown() - seen).abs() < 0.001);
    }

    #[test]
    fn another_menu_waits_until_the_first_has_faded() {
        let mut v = shown();
        v.open_menu(0);
        rest(&mut v);
        v.open_menu(1);
        assert_eq!(v.menu.as_ref().unwrap().id, v.slots[0].item.id);
        assert!(v.menu_is_open() && v.menu.as_ref().unwrap().open.shown() > 0.99);
        rest(&mut v);
        assert_eq!(v.menu.as_ref().unwrap().id, v.slots[1].item.id);
        v.open_menu(0);
        v.close_menu();
        rest(&mut v);
        assert!(v.menu.is_none() && !v.menu_is_open());
    }

    #[test]
    fn menu_rows_match_app_and_menu_fades_before_it_is_gone() {
        let mut v = shown();
        v.open_menu(1);
        assert_eq!(v.menu.as_ref().unwrap().rows, [MenuRow::New, MenuRow::Pin]);
        v.open_menu(0);
        rest(&mut v);
        assert_eq!(v.menu.as_ref().unwrap().rows, [MenuRow::New, MenuRow::Pin, MenuRow::Close]);
        let m = v.menu_rect().unwrap();
        assert!(m.y >= 0.0 && m.y + m.h <= v.dock().y);
        assert_eq!(v.hit(m.x + 20.0, m.y + MENU_PAD + 34.0 * 2.0 + 5.0), Hit::Row(MenuRow::Close));
        v.close_menu();
        assert!(!v.menu_is_open());
        assert!(v.menu.is_some());
        rest(&mut v);
        assert!(v.menu.is_none());
    }

    #[test]
    fn without_motion_everything_jumps() {
        let mut v = View::new(1000.0, false, &DockStyle::default());
        v.sync(vec![item("a", &[1])]);
        v.show(true);
        assert!(!v.step(1.0 / 144.0));
        assert_eq!(v.reveal.value, 1.0);
    }

    #[test]
    fn pressed_icon_gives_way_until_released() {
        let mut v = shown();
        v.press(Some(1));
        assert_eq!((v.slots[0].press.target(), v.slots[1].press.target()), (0.0, 1.0));
        v.press(None);
        assert_eq!(v.slots[1].press.target(), 0.0);
    }

    #[test]
    fn an_open_app_hops_once_then_rests() {
        let mut v = shown();
        v.sync(vec![item("a", &[1]), item("b", &[])]);
        rest(&mut v);
        v.hop(0);
        assert!(v.step(1.0 / 144.0));
        assert!(v.slots[0].hop.is_some());
        rest(&mut v);
        assert!(v.slots[0].hop.is_none());
    }

    #[test]
    fn launched_icon_keeps_hopping_until_its_window_shows() {
        let mut v = shown();
        v.sync(vec![item("a", &[1]), item("b", &[])]);
        rest(&mut v);
        v.hop(1);
        for _ in 0..(144 * 3) {
            assert!(v.step(1.0 / 144.0), "đang chờ cửa sổ thì vẫn nhảy");
        }
        v.sync(vec![item("a", &[1]), item("b", &[7])]);
        let mut left = 0;
        while v.slots[1].hop.is_some() {
            v.step(1.0 / 144.0);
            left += 1;
        }
        assert!(left as f32 / 144.0 <= HOP_SECS + 0.02, "cửa sổ hiện rồi thì hạ xuống rồi thôi");
        assert_eq!(v.slots[1].lift(), 0.0);
    }

    #[test]
    fn launched_icon_gives_up_when_no_window_comes() {
        let mut v = shown();
        v.hop(0);
        for _ in 0..(144.0 * (LONGEST_WAIT + HOP_SECS)) as usize + 2 {
            v.step(1.0 / 144.0);
        }
        assert!(v.slots[0].hop.is_none());
    }

    #[test]
    fn rests_until_something_visible_changes() {
        let mut v = shown();
        assert!(v.at_rest());
        let r = v.icon(0);
        v.point(Some((r.x + 5.0, r.y + 5.0)));
        assert!(!v.at_rest());
        rest(&mut v);
        v.point(Some((r.x + 9.0, r.y + 9.0)));
        assert!(v.at_rest());
        v.hop(0);
        assert!(!v.at_rest());
    }

    #[test]
    fn sync_tells_whether_items_changed() {
        let mut v = shown();
        assert!(!v.sync(vec![item("a", &[1]), item("b", &[])]));
        assert!(v.sync(vec![item("a", &[1, 2]), item("b", &[])]));
        assert!(v.sync(vec![item("b", &[])]));
    }

    #[test]
    fn bigger_icons_grow_the_dock_smoothly() {
        let mut v = shown();
        let before = v.dock();
        v.set_style(&DockStyle { icon: 72.0, ..DockStyle::default() });
        v.step(1.0 / 144.0);
        let growing = v.dock().h;
        assert!(growing > before.h && growing < 108.0);
        rest(&mut v);
        let after = v.dock();
        assert_eq!((after.h, v.icon(0).w), (108.0, 72.0));
        assert_eq!(after.y + after.h, SURFACE_H - BOTTOM);
    }

    #[test]
    fn biggest_menu_still_fits_above_the_biggest_dock() {
        let mut v = shown();
        v.set_style(&DockStyle { icon: 72.0, text: 20.0, ..DockStyle::default() });
        v.open_menu(0);
        rest(&mut v);
        let m = v.menu_rect().unwrap();
        assert!(m.h > 150.0 && m.y >= 0.0, "{m:?}");
    }

    #[test]
    fn a_dock_sent_away_neither_shows_nor_catches_the_pointer() {
        let mut v = View::new(1920.0, false, &DockStyle::default());
        v.away = true;
        v.show(true);
        v.step(0.0);
        assert_eq!(v.reveal.value, 0.0);
        assert_eq!(v.input_rects(), [Rect::default(); 2]);
    }
}
