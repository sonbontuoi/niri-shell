use crate::{
    anim::{Fade, Spring},
    apps::App,
    field::{self, Field},
    flip::{Flip, Hinge, Still, Swing, fades},
    glass::Row,
    glide::Glide,
    render::{self, CLEAR, Painter, TEXT, WHITE, rgba},
    sheet::Sheet,
    sums,
    view::Rect,
};
use niri_shell_tongue::{say, word};
use smithay_client_toolkit::seat::keyboard::Keysym;
use std::{cell::RefCell, collections::HashMap, sync::Arc};
use tiny_skia::{Pixmap, PixmapMut};

pub const BUTTON: &str = "niri-shell-apps";
pub const BUTTON_NAME: &str = word!("Show Apps");
pub const BUTTON_ICON: &[u8] = include_bytes!("icons/apps.svg");
pub const SIDE: f32 = 56.0;
pub const MARGIN: f32 = 14.0;
const PAD: f32 = 20.0;
const HEAD: f32 = 70.0;
const CELL: (f32, f32) = (106.0, 106.0);
const COLUMNS: usize = 7;
const ROWS: std::ops::RangeInclusive<usize> = 2..=5;
const RADIUS: f32 = 28.0;
const SOFT: f32 = 14.0;
const LABEL: f32 = 17.0;
const CARD: (f32, f32) = (430.0, 158.0);
const COPY: &str = word!("Press Enter to copy");

pub type Icons = HashMap<String, Arc<Pixmap>>;

struct Label {
    picture: Pixmap,
    width: f32,
    scale: f32,
}

struct Tile {
    id: String,
    name: String,
    words: String,
    icon: Option<Arc<Pixmap>>,
    label: Option<Label>,
    x: Spring,
    y: Spring,
    seen: Spring,
    ready: Spring,
}

pub struct Launcher {
    tiles: Vec<Tile>,
    field: Field,
    found: Vec<usize>,
    chosen: usize,
    rows: usize,
    open: Swing,
    scroll: Spring,
    empty: Spring,
    glide: Glide,
    said: Fade<String>,
    sum: Spring,
    still: Still,
    motion: bool,
}

impl Label {
    fn new(painter: &Painter, name: &str, scale: f32) -> Option<Self> {
        let name = render::shortened(painter, name, 12.0, CELL.0 - 12.0);
        let pixels = |side: f32| (side * scale).ceil();
        let across = pixels(painter.measure(&name, 12.0) + 2.0);
        let mut picture = Pixmap::new(across as u32, pixels(LABEL) as u32)?;
        painter.text(&mut picture.as_mut(), &name, (1.0, 12.0), 12.0, (TEXT, 1.0), scale);
        Some(Self { picture, width: across / scale, scale })
    }
}

fn rank(name: &str, words: &str, query: &str) -> Option<u8> {
    let starts = |text: &str| text.split(|c: char| !c.is_alphanumeric()).any(|word| word.starts_with(query));
    match () {
        () if name.starts_with(query) => Some(0),
        () if starts(name) => Some(1),
        () if name.contains(query) => Some(2),
        () if starts(words) => Some(3),
        () => None,
    }
}

fn corner(place: usize) -> (f32, f32) {
    ((place % COLUMNS) as f32 * CELL.0, (place / COLUMNS) as f32 * CELL.1)
}

impl Launcher {
    pub fn new(apps: &[App], icons: &Icons, room: f32, motion: bool) -> Self {
        let mut tiles: Vec<Tile> = apps
            .iter()
            .filter(|app| app.shown)
            .map(|app| Tile {
                id: app.id.clone(),
                name: app.name.clone(),
                words: app.words.to_lowercase(),
                icon: icons.get(&app.id).cloned(),
                label: None,
                x: Spring::new(0.0, 20.0),
                y: Spring::new(0.0, 20.0),
                seen: Spring::new(0.0, 22.0),
                ready: Spring::new(f32::from(icons.contains_key(&app.id)), 18.0),
            })
            .collect();
        tiles.sort_by_cached_key(|tile| tile.name.to_lowercase());
        let rows = ((room - HEAD - PAD - MARGIN * 2.0) / CELL.1).max(0.0) as usize;
        let mut launcher = Self {
            tiles,
            field: Field::default(),
            found: Vec::new(),
            chosen: 0,
            rows: rows.clamp(*ROWS.start(), *ROWS.end()),
            open: if fades() { Swing::central() } else { Swing::new(14.0, 21.0) },
            scroll: Spring::new(0.0, 18.0),
            empty: Spring::new(0.0, 20.0),
            glide: Glide::default(),
            said: Fade::new(String::new()),
            sum: Spring::new(0.0, 20.0),
            still: RefCell::default(),
            motion,
        };
        launcher.search();
        launcher.tiles.iter_mut().for_each(|tile| tile.seen.snap());
        launcher.glide.snap();
        launcher
    }

    fn search(&mut self) {
        let query = self.field.words().trim().to_lowercase();
        let ranked = |tile: &Tile| rank(&tile.name.to_lowercase(), &tile.words, &query);
        let mut found: Vec<(u8, usize)> =
            self.tiles.iter().enumerate().filter_map(|(index, tile)| Some((ranked(tile)?, index))).collect();
        found.sort_unstable();
        self.found = found.into_iter().map(|(_, index)| index).collect();
        self.tiles.iter_mut().for_each(|tile| tile.seen.to(0.0));
        for (place, index) in self.found.iter().enumerate() {
            let (tile, (x, y)) = (&mut self.tiles[*index], corner(place));
            tile.seen.to(1.0);
            if tile.seen.value == 0.0 {
                (tile.x, tile.y) = (Spring::new(x, 20.0), Spring::new(y, 20.0));
            } else {
                tile.x.to(x);
                tile.y.to(y);
            }
        }
        let sum = sums::answer(self.field.words());
        self.sum.to(f32::from(sum.is_some()));
        self.empty.to(f32::from(self.found.is_empty() && sum.is_none()));
        if let Some(sum) = sum {
            self.said.set(sum);
        }
        self.chosen = 0;
        self.scroll.to(0.0);
        self.mark();
    }

    pub fn write(&mut self, text: &str) {
        if self.field.write(text) {
            self.search();
        }
    }

    pub fn wipe(&mut self) -> bool {
        let had = self.field.wipe();
        if had {
            self.search();
        }
        had
    }

    pub fn press(&mut self, key: Keysym, ctrl: bool, text: &str) {
        if self.field.press(key, ctrl, text) {
            self.search();
        }
    }

    pub fn answer(&self) -> Option<&str> {
        (self.sum.target() > 0.0).then_some(&self.said.now)
    }

    pub fn to_copy(&self) -> Option<&str> {
        self.field.picked().or(self.answer())
    }

    pub fn learn(&mut self, id: &str, icon: &Arc<Pixmap>) {
        if let Some(tile) = self.tiles.iter_mut().find(|tile| tile.id == id) {
            tile.icon = Some(icon.clone());
            tile.ready.to(1.0);
            self.still.take();
        }
    }

    pub fn turn(&mut self, across: isize, down: isize) {
        self.field.let_go();
        let last = self.found.len().saturating_sub(1);
        let next = self.chosen.saturating_add_signed(across + down * COLUMNS as isize);
        let above = down < 0 && self.chosen < COLUMNS;
        if !above {
            self.chosen = next.min(last);
        }
        let row = (self.chosen / COLUMNS) as f32;
        let top = self.scroll.target().min(row * CELL.1).max((row + 1.0 - self.rows as f32) * CELL.1);
        self.scroll.to(top.clamp(0.0, self.furthest()));
        self.mark();
    }

    pub fn page(&mut self, down: bool) {
        self.turn(0, if down { self.rows as isize } else { -((self.chosen / COLUMNS).min(self.rows) as isize) });
    }

    fn furthest(&self) -> f32 {
        self.found.len().div_ceil(COLUMNS).saturating_sub(self.rows) as f32 * CELL.1
    }

    pub fn wheel(&mut self, distance: f32) {
        self.scroll.to((self.scroll.target() + distance * 3.0).clamp(0.0, self.furthest()));
    }

    fn mark(&mut self) {
        let (x, y) = corner(self.chosen);
        let at = Rect { x: x + 3.0, y: y + 3.0, w: CELL.0 - 6.0, h: CELL.1 - 6.0 };
        self.glide.aim((!self.found.is_empty()).then_some((at, 18.0)));
    }

    fn grid(&self) -> Rect {
        let (w, h) = (CELL.0 * COLUMNS as f32, CELL.1 * self.rows as f32);
        Rect { x: MARGIN + PAD, y: MARGIN + HEAD, w, h }
    }

    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let grid = self.grid();
        let (across, down) = ((x - grid.x) / CELL.0, (y - grid.y + self.scroll.value) / CELL.1);
        let place = grid.has(x, y).then(|| down as usize * COLUMNS + across as usize)?;
        (place < self.found.len()).then_some(place)
    }

    fn card(&self) -> Rect {
        let grid = self.grid();
        let (w, h) = CARD;
        Rect { x: grid.x + (grid.w - w) / 2.0, y: grid.y + (grid.h - h) / 2.0 - 12.0, w, h }
    }

    pub fn point(&mut self, x: f32, y: f32) -> bool {
        if self.answer().is_some() {
            return self.card().has(x, y);
        }
        let hit = self.hit(x, y);
        if let Some(place) = hit {
            self.chosen = place;
            self.mark();
        }
        hit.is_some()
    }

    pub fn chosen(&self) -> Option<&str> {
        self.found.get(self.chosen).map(|index| self.tiles[*index].id.as_str())
    }

    pub fn is_closing(&self) -> bool {
        self.open.is_closing()
    }

    fn sheet(&self) -> Flip {
        let (w, h) = self.size();
        let whole = Rect { x: MARGIN, y: MARGIN, w: w - MARGIN * 2.0, h: h - MARGIN * 2.0 };
        let hinge = if fades() { Hinge::Middle } else { Hinge::Bottom };
        Flip::swung(whole, hinge, &self.open, fades())
    }

    fn springs(&self) -> impl Iterator<Item = &Spring> {
        let tiles = self.tiles.iter().flat_map(|tile| [&tile.x, &tile.y, &tile.seen, &tile.ready]);
        [&self.scroll, &self.empty, &self.sum].into_iter().chain(tiles)
    }

    fn paint_tiles(&self, canvas: &mut PixmapMut, scale: f32) {
        let (grid, scroll) = (self.grid(), self.scroll.value);
        self.glide.paint(canvas, (grid.x, grid.y - scroll), 0.14, scale);
        for tile in self.tiles.iter().filter(|tile| tile.seen.value > 0.0) {
            let top = tile.y.value - scroll;
            if top + CELL.1 <= 0.0 || top >= grid.h {
                continue;
            }
            let seen = tile.seen.value.clamp(0.0, 1.0);
            let (x, y) = (grid.x + tile.x.value, grid.y + top);
            let side = SIDE * (0.86 + 0.14 * seen);
            let at = Rect { x: x + (CELL.0 - side) / 2.0, y: y + 12.0 + (SIDE - side) / 2.0, w: side, h: side };
            let ready = tile.ready.value.clamp(0.0, 1.0);
            if let Some(icon) = &tile.icon {
                render::stamp(canvas, icon, at, seen * ready, scale);
            }
            render::fill(canvas, at, 14.0, rgba(WHITE, 0.08 * seen * (1.0 - ready)), scale);
            if let Some(label) = &tile.label {
                let at = Rect { x: x + (CELL.0 - label.width) / 2.0, y: y + 76.0, w: label.width, h: LABEL };
                render::stamp(canvas, &label.picture, at, seen, scale);
            }
        }
        self.trim(canvas, scale);
    }

    fn trim(&self, canvas: &mut PixmapMut, scale: f32) {
        let (grid, scroll) = (self.grid(), self.scroll.value.max(0.0));
        let below = (self.furthest() - scroll).max(0.0);
        let width = canvas.width() as usize * 4;
        for (line, pixels) in canvas.data_mut().chunks_exact_mut(width).enumerate() {
            let y = (line as f32 + 0.5) / scale;
            let (from_top, from_bottom) = (y - grid.y, grid.y + grid.h - y);
            let share = |inside: f32, more: f32| {
                if inside <= 0.0 { 0.0 } else { (inside / SOFT.min(more).max(0.01)).min(1.0) }
            };
            let seen = share(from_top, scroll).min(share(from_bottom, below));
            if seen < 1.0 {
                let seen = (seen * 256.0) as u16;
                pixels.iter_mut().for_each(|part| *part = ((u16::from(*part) * seen) >> 8) as u8);
            }
        }
    }

    fn paint_head(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let grid = self.grid();
        let field = Rect { x: grid.x + 4.0, y: MARGIN + 18.0, w: grid.w - 8.0, h: field::HEIGHT };
        self.field.paint(painter, canvas, field, say!("Type to search"), scale);
        self.paint_sum(painter, canvas, scale);

        let none = say!("No apps found");
        let at = (grid.x + (grid.w - painter.measure(none, 16.0)) / 2.0, grid.y + grid.h / 2.0);
        painter.text(canvas, none, at, 16.0, (TEXT, 0.6 * self.empty.value.clamp(0.0, 1.0)), scale);
    }
}

impl Launcher {
    fn is_still(&self) -> bool {
        self.glide.at_rest()
            && self.field.at_rest()
            && self.said.before.is_none()
            && self.springs().all(Spring::resting)
    }

    fn paint_sum(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let seen = self.sum.value.clamp(0.0, 1.0);
        if seen <= 0.0 {
            return;
        }
        let card = self.card();
        render::pane(canvas, card, 24.0, CLEAR, seen, scale);
        let mut line = |text: &str, y: f32, size: f32, light: f32| {
            let size = size.min(size * (card.w - 40.0) / painter.measure(text, size).max(1.0));
            let x = card.x + (card.w - painter.measure(text, size)) / 2.0;
            painter.text(canvas, text, (x, card.y + y), size, (TEXT, light * seen), scale);
        };
        let new = self.said.amount();
        line(&format!("{} =", self.field.words().trim()), 38.0, 15.0, 0.65 * self.sum.target());
        line(&self.said.now, 94.0, 46.0, new);
        if let Some(old) = &self.said.before {
            line(old, 94.0, 46.0, 1.0 - new);
        }
        line(say(COPY), 134.0, 12.5, 0.55);
    }
}

impl Sheet for Launcher {
    fn size(&self) -> (f32, f32) {
        let grid = self.grid();
        (grid.w + (PAD + MARGIN) * 2.0, HEAD + grid.h + PAD + MARGIN * 2.0)
    }

    fn step(&mut self, dt: f32) -> bool {
        let motion = self.motion;
        let turning = self.open.step(dt, motion);
        let mut moving = self.glide.step(dt, motion) | self.said.step(dt, motion) | self.field.step(dt, motion);
        let tiles = self.tiles.iter_mut().flat_map(|t| [&mut t.x, &mut t.y, &mut t.seen, &mut t.ready]);
        for spring in [&mut self.scroll, &mut self.empty, &mut self.sum].into_iter().chain(tiles) {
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
        for tile in &mut self.tiles {
            if tile.label.as_ref().is_none_or(|label| label.scale != scale) {
                tile.label = Label::new(painter, &tile.name, scale);
            }
        }
    }

    fn seen(&self) -> f32 {
        self.open.shown()
    }

    fn plates(&self) -> Option<Vec<Row>> {
        Some(self.sheet().rows(RADIUS))
    }

    fn takes_touch(&self) -> bool {
        true
    }

    fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let still = (&self.still, self.is_still() && !self.open.at_rest());
        self.sheet().paint_still(still, canvas, (RADIUS, painter.tint), scale, |canvas| {
            self.paint_tiles(canvas, scale);
            self.paint_head(painter, canvas, scale);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, words: &str) -> App {
        App { id: name.into(), name: name.into(), words: words.into(), shown: true, ..App::default() }
    }

    fn launcher(names: &[&str]) -> Launcher {
        let mut apps: Vec<App> = names.iter().map(|name| app(name, "")).collect();
        apps.push(App { shown: false, ..app("Ẩn", "") });
        Launcher::new(&apps, &Icons::new(), 640.0, true)
    }

    fn settle(launcher: &mut Launcher) {
        while launcher.step(1.0 / 60.0) {}
    }

    #[test]
    fn typing_puts_the_best_match_first() {
        let apps = [app("Image Viewer", ""), app("Firefox", "web browser"), app("GNU Image", ""), app("Files", "")];
        let mut launcher = Launcher::new(&apps, &Icons::new(), 640.0, true);
        assert_eq!((launcher.found.len(), launcher.chosen()), (4, Some("Files")));
        launcher.write("IMAGE");
        assert_eq!((launcher.found.len(), launcher.chosen()), (2, Some("Image Viewer")));
        assert!(launcher.wipe() && !launcher.wipe());
        launcher.write("brow");
        assert_eq!(launcher.chosen(), Some("Firefox"));
        launcher.write("zz");
        assert_eq!(launcher.chosen(), None);
        launcher.press(Keysym::BackSpace, false, "");
        launcher.press(Keysym::BackSpace, false, "");
        launcher.write("\u{8}\r");
        assert_eq!((launcher.field.words(), launcher.chosen()), ("brow", Some("Firefox")));
    }

    #[test]
    fn what_stands_still_is_drawn_once_while_the_panel_turns() {
        let names: Vec<String> = (0..30).map(|n| format!("app {n:02}")).collect();
        let mut launcher = launcher(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let painter = Painter::default();
        let (w, h) = launcher.size();
        let draw = |launcher: &Launcher| {
            let mut canvas = Pixmap::new(w as u32, h as u32).unwrap();
            launcher.paint(&painter, &mut canvas.as_mut(), 1.0);
            canvas
        };
        let mut kept = 0;
        for frame in 0..80 {
            if frame == 45 {
                launcher.close();
            }
            if frame == 50 {
                launcher.write("app 1");
            }
            launcher.step(1.0 / 144.0);
            if frame % 9 != 0 {
                continue;
            }
            draw(&launcher);
            let quick = draw(&launcher);
            kept += usize::from(launcher.still.borrow().is_some());
            launcher.still.take();
            assert!(quick == draw(&launcher), "khung {frame}");
        }
        assert!(kept > 2, "{kept}");
        settle(&mut launcher);
        assert!(launcher.still.borrow().is_none());
    }

    #[test]
    fn a_sum_is_answered_on_top_and_enter_takes_the_answer() {
        let mut launcher = launcher(&["Calculator", "Files"]);
        launcher.write("11 * 8");
        assert_eq!((launcher.answer(), launcher.chosen()), (Some("88"), None));
        settle(&mut launcher);
        assert_eq!((launcher.sum.value, launcher.empty.value), (1.0, 0.0));
        launcher.write(" files");
        assert_eq!(launcher.answer(), None);
        launcher.wipe();
        launcher.write("files");
        assert_eq!((launcher.answer(), launcher.chosen()), (None, Some("Files")));
    }

    #[test]
    fn arrows_stay_on_the_list_and_scroll_with_it() {
        let names: Vec<String> = (0..60).map(|n| format!("app {n:02}")).collect();
        let mut launcher = launcher(&names.iter().map(String::as_str).collect::<Vec<_>>());
        launcher.turn(-1, 0);
        launcher.turn(0, -1);
        assert_eq!(launcher.chosen(), Some("app 00"));
        launcher.turn(1, 0);
        launcher.turn(0, 1);
        assert_eq!(launcher.chosen(), Some("app 08"));
        launcher.turn(0, -1);
        launcher.turn(0, -1);
        assert_eq!(launcher.chosen(), Some("app 01"));
        for _ in 0..20 {
            launcher.page(true);
        }
        assert_eq!((launcher.chosen(), launcher.scroll.target()), (Some("app 59"), launcher.furthest()));
        launcher.wheel(-9000.0);
        assert_eq!(launcher.scroll.target(), 0.0);
    }

    #[test]
    fn a_tile_is_hit_where_it_is_drawn_even_when_scrolled() {
        let names: Vec<String> = (0..60).map(|n| format!("app {n:02}")).collect();
        let mut launcher = launcher(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let grid = launcher.grid();
        assert!(launcher.point(grid.x + CELL.0 * 1.5, grid.y + CELL.1 * 1.5));
        assert_eq!(launcher.chosen(), Some("app 08"));
        launcher.wheel(9000.0);
        settle(&mut launcher);
        launcher.point(grid.x + 5.0, grid.y + 5.0);
        assert_eq!(launcher.chosen(), Some("app 35"));
        assert!(!launcher.point(grid.x + 5.0, grid.y - 5.0));
        let (w, h) = launcher.size();
        assert!(grid.x + grid.w <= w - MARGIN && grid.y + grid.h <= h - MARGIN && h <= 640.0);
    }

    #[test]
    fn tiles_fly_to_their_new_place_and_others_fade() {
        let mut launcher = launcher(&["alpha", "beta", "gamma"]);
        settle(&mut launcher);
        launcher.write("g");
        launcher.step(1.0 / 60.0);
        let (gamma, alpha) = (&launcher.tiles[2], &launcher.tiles[0]);
        assert!(gamma.x.value > 0.0 && gamma.x.value < CELL.0 * 2.0 && alpha.seen.value > 0.0);
        settle(&mut launcher);
        assert_eq!((launcher.tiles[2].x.value, launcher.tiles[0].seen.value), (0.0, 0.0));
        launcher.close();
        settle(&mut launcher);
        assert!(launcher.is_gone());
    }

    #[test]
    fn rows_leaving_the_grid_are_cut_off() {
        let names: Vec<String> = (0..60).map(|n| format!("app {n:02}")).collect();
        let mut launcher = launcher(&names.iter().map(String::as_str).collect::<Vec<_>>());
        settle(&mut launcher);
        launcher.wheel(20.0);
        settle(&mut launcher);
        let (w, h) = launcher.size();
        let mut canvas = Pixmap::new(w as u32, h as u32).unwrap();
        launcher.paint_tiles(&mut canvas.as_mut(), 1.0);
        let grid = launcher.grid();
        let drawn = |y: f32| (0..w as u32).any(|x| canvas.pixel(x, y as u32).unwrap().alpha() > 0);
        assert!(drawn(grid.y + 40.0) && !drawn(grid.y - 1.0) && !drawn(grid.y + grid.h + 1.0));
    }

    #[test]
    fn nothing_inside_moves_while_the_panel_opens() {
        let names: Vec<String> = (0..30).map(|n| format!("app {n:02}")).collect();
        let mut sheet = launcher(&names.iter().map(String::as_str).collect::<Vec<_>>());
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
