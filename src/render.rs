use crate::{
    anim::{Fade, clear},
    smooth::{self, Shape, cover, ink, over, under},
    view::{MENU_PAD, MENU_RADIUS, MenuRow, Rect, View},
};
use ab_glyph::{Font, FontVec, GlyphId, PxScale, PxScaleFont, ScaleFont, point};
use niri_shell_tongue::say;
use std::collections::HashMap;
use std::{cell::RefCell, rc::Rc};
use tiny_skia::{BlendMode, Color, FilterQuality, Pixmap, PixmapMut, PixmapPaint, Transform};

const PANEL: [u8; 3] = [40, 40, 43];
pub(crate) const WHITE: [u8; 3] = [255, 255, 255];
pub(crate) const TEXT: [u8; 3] = [232, 232, 238];
pub(crate) const ACCENT: [u8; 3] = [143, 211, 255];
pub(crate) const BLUE: [u8; 3] = [28, 108, 214];
const SHEEN: f32 = 0.07;

pub(crate) type Stain = ([u8; 3], f32);
pub(crate) const LIT: Stain = ([2, 80, 208], 0.7);
pub(crate) const CLEAR: Stain = (WHITE, 0.07);
const AMBER: [u8; 3] = [245, 190, 90];
pub(crate) const RED: [u8; 3] = [255, 107, 107];
const DANGER: [u8; 3] = [255, 150, 150];

pub struct Look {
    pub name: String,
    pub icon: Option<Pixmap>,
}

type Letter = (u16, u32, u8);
const TRACES: usize = 2000;
const PARTS: f32 = 8.0;

pub struct Trace {
    at: (i32, i32),
    width: usize,
    ink: Vec<u8>,
}

#[derive(Default)]
pub struct Painter {
    pub font: Option<FontVec>,
    pub glyphs: HashMap<(&'static str, u32), Pixmap>,
    pub tint: f32,
    pub traces: RefCell<HashMap<Letter, Rc<Trace>>>,
}

impl Painter {
    pub fn paint(&self, canvas: &mut PixmapMut, view: &View, looks: &HashMap<String, Look>, scale: f32) {
        if view.reveal.value > 0.0 && !view.slots.is_empty() {
            let dock = view.dock();
            glass(canvas, dock, view.radius(), view.solid(), scale);
            view.glide.paint(canvas, (dock.x, dock.y), 0.13 * view.reveal.value.clamp(0.0, 1.0), scale);
            for index in 0..view.slots.len() {
                self.icon(canvas, view, index, looks, scale);
            }
            for index in 0..view.slots.len() {
                self.name(canvas, view, index, looks, scale);
            }
        }
        self.menu(canvas, view, scale);
    }

    fn icon(&self, canvas: &mut PixmapMut, view: &View, index: usize, looks: &HashMap<String, Look>, scale: f32) {
        let slot = &view.slots[index];
        let rect = view.icon(index);
        let presence = slot.presence.value.clamp(0.0, 1.0);
        let lift = slot.lift() * 14.0 * view.unit();
        let side = view.icon_size() * (1.0 + 0.16 * slot.hover.value - 0.12 * slot.press.value) * presence;
        let at = Rect { x: rect.x + (rect.w - side) / 2.0, y: rect.y + rect.h - side - lift, w: side, h: side };

        let look = looks.get(&slot.item.id);
        if let Some(icon) = look.and_then(|l| l.icon.as_ref()) {
            let paint = PixmapPaint { opacity: presence, quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
            let zoom = side * scale / icon.width() as f32;
            let transform = Transform::from_row(zoom, 0.0, 0.0, zoom, at.x * scale, at.y * scale);
            canvas.draw_pixmap(0, 0, icon.as_ref(), &paint, transform, None);
        } else {
            fill(canvas, at, side * 0.25, rgba(WHITE, 0.14 * presence), scale);
            let name = look.map_or(slot.item.id.as_str(), |l| &l.name);
            let letter: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
            let size = side * 0.44;
            let x = at.x + (side - self.measure(&letter, size)) / 2.0;
            self.text(canvas, &letter, (x, at.y + side * 0.66), size, (TEXT, presence), scale);
        }

        let focus = slot.focus.value;
        let unit = view.unit();
        let w = (5.0 + 11.0 * focus) * unit;
        let dot = Rect { x: rect.x + (rect.w - w) / 2.0, y: rect.y + rect.h + 6.0 * unit, w, h: 4.0 * unit };
        fill(canvas, dot, 2.0 * unit, rgba(mix(WHITE, ACCENT, focus), slot.dot.value * presence * 0.9), scale);
    }

    fn name(&self, canvas: &mut PixmapMut, view: &View, index: usize, looks: &HashMap<String, Look>, scale: f32) {
        let slot = &view.slots[index];
        let shown = slot.hover.value.clamp(0.0, 1.0) * view.reveal.value.clamp(0.0, 1.0) * view.voice();
        if shown < 0.01 || !view.names {
            return;
        }
        let name = looks.get(&slot.item.id).map_or(slot.item.id.as_str(), |l| &l.name);
        let icon = view.icon(index);
        let w = self.measure(name, view.text) + 24.0;
        let h = view.text * 2.3;
        let x = (icon.x + (icon.w - w) / 2.0).clamp(4.0, (view.width - w - 4.0).max(4.0));
        let at = Rect { x, y: view.dock().y - 10.0 - h, w, h };
        panel(canvas, at, 10.0, shown, scale);
        self.text(canvas, name, (at.x + 12.0, at.y + h * 0.66), view.text, (TEXT, shown), scale);
    }

    fn menu(&self, canvas: &mut PixmapMut, view: &View, scale: f32) {
        let (Some(menu), Some(sheet)) = (&view.menu, view.menu_sheet()) else { return };
        let at = sheet.whole;
        let row_h = view.row_height();
        let item = view.slots.iter().map(|s| &s.item).find(|i| i.id == menu.id);
        menu.glide.paint(canvas, (at.x, at.y), 0.11, scale);
        for (i, row) in menu.rows.iter().enumerate() {
            let line =
                Rect { x: at.x + MENU_PAD, y: at.y + MENU_PAD + i as f32 * row_h, w: at.w - MENU_PAD * 2.0, h: row_h };
            let label = match row {
                MenuRow::New => say!("New Window"),
                MenuRow::Pin if item.is_some_and(|i| i.pinned) => say!("Unpin"),
                MenuRow::Pin => say!("Pin to Dock"),
                MenuRow::Close => say!("Close"),
            };
            let color = if *row == MenuRow::Close { DANGER } else { TEXT };
            self.text(canvas, label, (line.x + 12.0, line.y + row_h * 0.64), view.text, (color, 1.0), scale);
        }
        sheet.paint(canvas, MENU_RADIUS, self.tint, scale);
    }

    pub(crate) fn glyph(&self, canvas: &mut PixmapMut, name: &str, at: Rect, opacity: f32, scale: f32) {
        self.stamp(canvas, name, at, opacity, scale, None);
    }

    pub(crate) fn tinted(&self, canvas: &mut PixmapMut, name: &str, at: Rect, (ink, seen): ([u8; 3], f32), scale: f32) {
        self.stamp(canvas, name, at, seen, scale, Some(ink));
    }

    fn stamp(&self, canvas: &mut PixmapMut, name: &str, at: Rect, opacity: f32, scale: f32, ink: Option<[u8; 3]>) {
        let side = (at.w * scale).round() as u32;
        let alike = self.glyphs.iter().filter(|((known, _), _)| *known == name);
        let Some(((_, size), glyph)) = alike.min_by_key(|((_, size), _)| (*size < side, size.abs_diff(side))) else {
            return;
        };
        let exact = *size == side;
        let quality = if exact { FilterQuality::Nearest } else { FilterQuality::Bilinear };
        let paint = PixmapPaint { opacity, quality, ..PixmapPaint::default() };
        let (x, y) = (at.x * scale, at.y * scale);
        let transform = if exact {
            Transform::from_translate(x.round(), y.round())
        } else {
            let zoom = at.w * scale / glyph.width() as f32;
            Transform::from_row(zoom, 0.0, 0.0, zoom, x, y)
        };
        let colored = ink.map(|ink| {
            let mut glyph = glyph.clone();
            for pixel in glyph.data_mut().chunks_exact_mut(4) {
                let seen = u16::from(pixel[3]);
                (0..3).for_each(|part| pixel[part] = (u16::from(ink[part]) * seen / 255) as u8);
            }
            glyph
        });
        canvas.draw_pixmap(0, 0, colored.as_ref().unwrap_or(glyph).as_ref(), &paint, transform, None);
    }

    fn px(font: &FontVec, size: f32) -> PxScale {
        PxScale::from(size * font.height_unscaled() / font.units_per_em().unwrap_or(1000.0))
    }

    pub(crate) fn changing(
        &self,
        canvas: &mut PixmapMut,
        text: &Fade<String>,
        (x, y): (f32, f32),
        size: f32,
        (color, seen): ([u8; 3], f32),
        scale: f32,
    ) {
        let Some(before) = &text.before else {
            return self.text(canvas, &text.now, (x, y), size, (color, seen), scale);
        };
        let same = before.char_indices().zip(text.now.chars()).find(|((_, a), b)| a != b).map_or(0, |((at, _), _)| at);
        let kept = &text.now[..same];
        self.text(canvas, kept, (x, y), size, (color, seen), scale);
        let (x, new) = (x + self.measure(kept, size), text.amount());
        self.text(canvas, &before[same..], (x, y), size, (color, seen * clear(new)), scale);
        self.text(canvas, &text.now[same..], (x, y), size, (color, seen * clear(1.0 - new)), scale);
    }

    pub(crate) fn measure(&self, text: &str, size: f32) -> f32 {
        let Some(font) = &self.font else { return 0.0 };
        let font = font.as_scaled(Self::px(font, size));
        text.chars().map(|c| font.h_advance(font.glyph_id(c))).sum()
    }

    pub(crate) fn text(
        &self,
        canvas: &mut PixmapMut,
        text: &str,
        (x, baseline): (f32, f32),
        size: f32,
        (color, opacity): ([u8; 3], f32),
        scale: f32,
    ) {
        let Some(font) = &self.font else { return };
        let font = font.as_scaled(Self::px(font, size * scale));
        let (width, height) = (canvas.width() as i32, canvas.height() as i32);
        let mut pen = x * scale;
        let line = (baseline * scale).round() as i32;
        let source = [color[0], color[1], color[2], 255];
        for c in text.chars() {
            let id = font.glyph_id(c);
            let part = (pen.fract().rem_euclid(1.0) * PARTS) as u8;
            let column = (pen - f32::from(part) / PARTS).round() as i32;
            pen += font.h_advance(id);
            let trace = self.trace(&font, id, part);
            let rows = trace.ink.chunks_exact(trace.width.max(1));
            for (row, ink) in (line + trace.at.1..).zip(rows).filter(|(row, _)| (0..height).contains(row)) {
                let from = column + trace.at.0;
                for (place, ink) in (from..).zip(ink).filter(|(place, ink)| **ink > 0 && (0..width).contains(place)) {
                    let at = (row * width + place) as usize * 4;
                    let alpha = (f32::from(*ink) / 255.0 * opacity).clamp(0.0, 1.0);
                    for (byte, new) in canvas.data_mut()[at..at + 4].iter_mut().zip(source) {
                        *byte = (f32::from(new) * alpha + f32::from(*byte) * (1.0 - alpha)).round() as u8;
                    }
                }
            }
        }
    }

    fn trace(&self, font: &PxScaleFont<&FontVec>, id: GlyphId, part: u8) -> Rc<Trace> {
        let mut traces = self.traces.borrow_mut();
        let letter = (id.0, font.scale().y.to_bits(), part);
        if let Some(trace) = traces.get(&letter) {
            return trace.clone();
        }
        if traces.len() >= TRACES {
            traces.clear();
        }
        let glyph = id.with_scale_and_position(font.scale(), point(f32::from(part) / PARTS, 0.0));
        let mut trace = Trace { at: (0, 0), width: 0, ink: Vec::new() };
        if let Some(outline) = font.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            let (width, height) = (bounds.width() as usize, bounds.height() as usize);
            trace = Trace { at: (bounds.min.x as i32, bounds.min.y as i32), width, ink: vec![0; width * height] };
            outline.draw(|x, y, cover| {
                if let Some(ink) = trace.ink.get_mut(y as usize * width + x as usize) {
                    *ink = (cover.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            });
        }
        let trace = Rc::new(trace);
        traces.insert(letter, trace.clone());
        trace
    }
}

pub(crate) fn to_argb(bytes: &mut [u8]) {
    for pixel in bytes.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
}

pub(crate) fn rgba(color: [u8; 3], opacity: f32) -> Color {
    let mut out = Color::from_rgba8(color[0], color[1], color[2], 255);
    out.set_alpha(opacity.clamp(0.0, 1.0));
    out
}

pub(crate) fn mix(from: [u8; 3], to: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| (f32::from(from[i]) + (f32::from(to[i]) - f32::from(from[i])) * t) as u8)
}

pub(crate) fn fill(canvas: &mut PixmapMut, rect: Rect, radius: f32, color: Color, scale: f32) {
    if color.alpha() > 0.0 && rect.w > 0.0 && rect.h > 0.0 {
        Shape::new(rect, radius, scale).fill(canvas, color);
    }
}

pub(crate) fn glass(canvas: &mut PixmapMut, rect: Rect, radius: f32, solid: f32, scale: f32) {
    if rect.w <= 1.0 || rect.h <= 1.0 {
        return;
    }
    let shape = Shape::new(rect, radius, scale);
    shape.sweep(canvas, 1.0, |pixels, _, distance| {
        let seen = cover(distance);
        if seen <= 0.0 {
            return;
        }
        under(pixels, ink(rgba(PANEL, solid), seen));
    });
}

pub(crate) fn backing(canvas: &mut PixmapMut, rect: Rect, radius: f32, picture: &Pixmap, scale: f32) {
    let Some(mut shape) = Pixmap::new(canvas.width(), canvas.height()) else { return };
    if (picture.width(), picture.height()) != (shape.width(), shape.height()) {
        return;
    }
    fill(&mut shape.as_mut(), rect, radius, rgba(WHITE, 1.0), scale);
    let below = shape.data().chunks_exact(4).zip(picture.data().chunks_exact(4));
    for (pixel, (cover, ink)) in canvas.data_mut().chunks_exact_mut(4).zip(below) {
        let room = u32::from(cover[3]) * (255 - u32::from(pixel[3]));
        if room > 0 {
            pixel.iter_mut().zip(ink).for_each(|(part, ink)| *part += ((u32::from(*ink) * room) / 65_025) as u8);
        }
    }
}

pub(crate) fn fade(canvas: &mut PixmapMut, seen: f32) {
    let share = (seen.clamp(0.0, 1.0) * 256.0) as u16;
    if share < 256 {
        canvas.data_mut().iter_mut().for_each(|part| *part = ((u16::from(*part) * share) >> 8) as u8);
    }
}

pub(crate) fn pane(canvas: &mut PixmapMut, rect: Rect, radius: f32, (color, strength): Stain, seen: f32, scale: f32) {
    if seen <= 0.0 || rect.w <= 1.0 || rect.h <= 1.0 {
        return;
    }
    Shape::new(rect, radius, scale).sweep(canvas, 1.0, |pixels, y, distance| {
        let shown = cover(distance) * seen;
        if shown <= 0.0 {
            return;
        }
        let depth = ((y / scale - rect.y) / rect.h).clamp(0.0, 1.0);
        let light = SHEEN * (1.0 - depth);
        let (above, body) = (ink(rgba(WHITE, light), shown), ink(rgba(color, strength), shown * (1.0 - light)));
        let both = std::array::from_fn(|part| above[part] + body[part]);
        over(pixels, both);
    });
}

pub(crate) fn outline(canvas: &mut PixmapMut, rect: Rect, radius: f32, width: f32, color: Color, scale: f32) {
    if color.alpha() > 0.0 && rect.w > 0.0 && rect.h > 0.0 {
        Shape::new(rect, radius, scale).outline(canvas, width * scale, color);
    }
}

pub(crate) fn stamp(canvas: &mut PixmapMut, image: &Pixmap, at: Rect, seen: f32, scale: f32) {
    let (zoom, seen) = (at.w * scale / image.width() as f32, seen.clamp(0.0, 1.0));
    let (x, y) = (at.x * scale, at.y * scale);
    if (zoom - 1.0).abs() < 0.001 {
        return lay_whole(canvas, image, (x.round() as i32, y.round() as i32), seen);
    }
    let place = Transform::from_row(zoom, 0.0, 0.0, zoom, x, y);
    let paint = PixmapPaint { opacity: seen, quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
    canvas.draw_pixmap(0, 0, image.as_ref(), &paint, place, None);
}

fn lay_whole(canvas: &mut PixmapMut, image: &Pixmap, (x, y): (i32, i32), seen: f32) {
    let (width, height) = (canvas.width() as i32, canvas.height() as i32);
    let (across, down) = (image.width() as i32, image.height() as i32);
    let (left, right) = (x.max(0), (x + across).min(width));
    if left >= right {
        return;
    }
    let part = |line: i32, row: i32, from: i32| ((line * row + from) * 4) as usize;
    for line in y.max(0)..(y + down).min(height) {
        let new = &image.data()[part(line - y, across, left - x)..part(line - y, across, right - x)];
        let old = &mut canvas.data_mut()[part(line, width, left)..part(line, width, right)];
        smooth::lay(old, new, seen);
    }
}

pub(crate) fn picture(canvas: &mut PixmapMut, image: &Pixmap, at: Rect, radius: f32, seen: f32, scale: f32) {
    let (w, h) = ((at.w * scale).round().max(1.0), (at.h * scale).round().max(1.0));
    let Some(mut cut) = Pixmap::new(w as u32, h as u32) else { return };
    fill(&mut cut.as_mut(), Rect { x: 0.0, y: 0.0, w, h }, radius * scale, rgba(WHITE, 1.0), 1.0);
    let zoom = (w / image.width() as f32, h / image.height() as f32);
    let inside =
        PixmapPaint { blend_mode: BlendMode::SourceIn, quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
    cut.draw_pixmap(0, 0, image.as_ref(), &inside, Transform::from_scale(zoom.0, zoom.1), None);
    let (x, y) = ((at.x * scale).round() as i32, (at.y * scale).round() as i32);
    let paint = PixmapPaint { opacity: seen.clamp(0.0, 1.0), ..PixmapPaint::default() };
    canvas.draw_pixmap(x, y, cut.as_ref(), &paint, Transform::identity(), None);
}

pub(crate) fn heat(calm: [u8; 3], share: f32) -> [u8; 3] {
    match (share * 100.0).round() as u32 {
        0..75 => calm,
        75..90 => AMBER,
        _ => RED,
    }
}

pub(crate) fn shortened(painter: &Painter, text: &str, size: f32, room: f32) -> String {
    if painter.measure(text, size) <= room {
        return text.to_owned();
    }
    let mut kept: String = text.to_owned();
    while !kept.is_empty() && painter.measure(&format!("{kept}…"), size) > room {
        kept.pop();
    }
    format!("{}…", kept.trim_end())
}

pub(crate) fn arc(
    canvas: &mut PixmapMut,
    (x, y): (f32, f32),
    radius: f32,
    width: f32,
    share: f32,
    color: Color,
    scale: f32,
) {
    if color.alpha() <= 0.0 || radius <= 0.0 || share <= 0.0 {
        return;
    }
    smooth::arc(canvas, (x * scale, y * scale), radius * scale, width * scale, share, color);
}

pub(crate) fn panel(canvas: &mut PixmapMut, rect: Rect, radius: f32, opacity: f32, scale: f32) {
    fill(canvas, rect, radius, rgba(PANEL, opacity), scale);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_font() -> Option<Painter> {
        let asked = std::process::Command::new("fc-match").args(["-f", "%{file}", "Noto Sans"]).output().ok()?;
        let font = std::fs::read(String::from_utf8(asked.stdout).ok()?).ok()?;
        Some(Painter { font: FontVec::try_from_vec(font).ok(), ..Painter::default() })
    }

    #[test]
    fn a_letter_is_traced_once_for_every_frame() {
        let Some(painter) = with_font() else { return };
        let draw = |x: f32| {
            let mut canvas = Pixmap::new(120, 30).unwrap();
            painter.text(&mut canvas.as_mut(), "ăn năn", (x, 20.0), 14.0, (TEXT, 0.7), 1.0);
            canvas
        };
        let first = draw(5.0);
        let known = painter.traces.borrow().len();
        assert!((3..=6).contains(&known), "{known}");
        assert_eq!(draw(5.0).data(), first.data());
        let moved = draw(25.0);
        assert_eq!(painter.traces.borrow().len(), known);
        let part = |canvas: &Pixmap, x: u32| canvas.pixel(x, 15).unwrap();
        assert!((0..90).all(|x| part(&first, x) == part(&moved, x + 20)));
        for step in 0..4000 {
            painter.text(
                &mut Pixmap::new(9, 9).unwrap().as_mut(),
                "a",
                (0.0, 5.0),
                5.0 + step as f32 * 0.01,
                (TEXT, 1.0),
                1.0,
            );
        }
        assert!(painter.traces.borrow().len() <= TRACES);
    }

    #[test]
    fn a_picture_lies_under_the_glass_and_inside_its_round_edge() {
        let mut canvas = Pixmap::new(80, 60).unwrap();
        let mut picture = Pixmap::new(80, 60).unwrap();
        picture.fill(tiny_skia::Color::from_rgba8(200, 60, 20, 255));
        let rect = Rect { x: 10.0, y: 10.0, w: 60.0, h: 40.0 };
        fill(&mut canvas.as_mut(), Rect { x: 30.0, y: 20.0, w: 10.0, h: 10.0 }, 0.0, rgba(WHITE, 1.0), 1.0);
        glass(&mut canvas.as_mut(), rect, 16.0, 0.5, 1.0);
        backing(&mut canvas.as_mut(), rect, 16.0, &picture, 1.0);
        let at = |x, y| canvas.pixel(x, y).unwrap();
        assert_eq!((at(5, 30).alpha(), at(10, 10).alpha(), at(75, 55).alpha()), (0, 0, 0));
        assert_eq!((at(35, 25).red(), at(35, 25).blue()), (255, 255));
        let glassy = at(55, 30);
        assert!(glassy.alpha() >= 254 && (110..=130).contains(&glassy.red()), "{glassy:?}");
        assert!(canvas.pixels().iter().all(|p| p.red() <= p.alpha() && p.blue() <= p.alpha()));
        fade(&mut canvas.as_mut(), 0.5);
        assert!((126..=128).contains(&canvas.pixel(35, 25).unwrap().alpha()));
    }
    use crate::{config::DockStyle, dock::Item, view::*};

    fn painter() -> Painter {
        let font = std::fs::read("/usr/share/fonts/noto/NotoSans-Regular.ttf").ok();
        Painter { font: font.and_then(|f| FontVec::try_from_vec(f).ok()), tint: 0.8, ..Painter::default() }
    }

    fn view(shown: bool) -> View {
        let mut v = View::new(600.0, false, &DockStyle::default());
        let item = |id: &str, here: &[u64], focused| Item {
            id: id.into(),
            here: here.to_vec(),
            focused,
            pinned: true,
            ..Item::default()
        };
        v.sync(vec![item("đỏ", &[1], Some(1)), item("Không icon", &[2], None), item("tắt", &[], None)]);
        v.show(shown);
        v.step(0.0);
        v
    }

    fn looks() -> HashMap<String, Look> {
        let mut icon = Pixmap::new(60, 60).unwrap();
        icon.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        HashMap::from([
            ("đỏ".to_owned(), Look { name: "Trình duyệt".into(), icon: Some(icon) }),
            ("Không icon".to_owned(), Look { name: "Ứng dụng".into(), icon: None }),
        ])
    }

    fn draw(name: &str, v: &View, scale: f32) -> Pixmap {
        let mut p = Pixmap::new((v.width * scale) as u32, (SURFACE_H * scale) as u32).unwrap();
        painter().paint(&mut p.as_mut(), v, &looks(), scale);
        if let Ok(dir) = std::env::var("NIRI_SHELL_PICTURES") {
            p.save_png(format!("{dir}/{name}.png")).unwrap();
        }
        p
    }

    fn alpha(p: &Pixmap, x: f32, y: f32) -> u8 {
        p.pixel(x as u32, y as u32).unwrap().alpha()
    }

    #[test]
    fn hidden_dock_leaves_nothing_on_screen() {
        assert!(draw("an", &view(false), 1.0).data().iter().all(|b| *b == 0));
    }

    #[test]
    fn shows_icon_of_app_at_its_place() {
        for scale in [1.0, 2.0] {
            let v = view(true);
            let p = draw(&format!("hien-{scale}"), &v, scale);
            let r = v.icon(0);
            let c = p.pixel(((r.x + 24.0) * scale) as u32, ((r.y + 24.0) * scale) as u32).unwrap();
            assert_eq!((c.red(), c.green(), c.alpha()), (255, 0, 255));
            assert_eq!(alpha(&p, 5.0, 5.0), 0);
        }
    }

    #[test]
    fn hovering_shows_the_name_above_the_dock() {
        let mut v = view(true);
        let r = v.icon(0);
        let above = |p: &Pixmap| alpha(p, r.x + 24.0, v_top(&view(true)) - 20.0);
        assert_eq!(above(&draw("khong-re", &v, 1.0)), 0);
        v.point(Some((r.x + 9.0, r.y + 9.0)));
        v.step(0.0);
        assert!(above(&draw("re", &v, 1.0)) > 200);
    }

    #[test]
    fn names_stay_away_when_turned_off() {
        let mut v = view(true);
        v.set_style(&DockStyle { names: false, ..DockStyle::default() });
        let r = v.icon(0);
        v.point(Some((r.x + 9.0, r.y + 9.0)));
        v.step(0.0);
        assert_eq!(alpha(&draw("khong-ten", &v, 1.0), r.x + 24.0, v_top(&v) - 20.0), 0);
    }

    #[test]
    fn names_step_aside_while_the_app_panel_is_open() {
        let mut v = view(true);
        let r = v.icon(0);
        v.point(Some((r.x + 9.0, r.y + 9.0)));
        while v.step(1.0 / 60.0) {}
        let seen = |v: &View| alpha(&draw("nhuong-ten", v, 1.0), r.x + 24.0, v_top(v) - 20.0);
        assert!(seen(&v) > 0);
        v.hush(true);
        while v.step(1.0 / 60.0) {}
        assert_eq!(seen(&v), 0);
    }

    fn v_top(v: &View) -> f32 {
        v.dock().y
    }

    #[test]
    fn menu_is_drawn_where_it_is_hit() {
        let mut v = view(true);
        v.open_menu(1);
        v.step(0.0);
        let m = v.menu_rect().unwrap();
        v.point(Some((m.x + 20.0, m.y + 50.0)));
        v.step(0.0);
        let p = draw("menu", &v, 1.0);
        assert!(alpha(&p, m.x + m.w / 2.0, m.y + 3.0) > 200);
    }

    #[test]
    fn panels_are_solid_with_nothing_around_them() {
        let mut v = view(true);
        v.set_style(&DockStyle { solid: 1.0, ..DockStyle::default() });
        v.step(0.0);
        let p = draw("mep", &v, 1.0);
        let d = v.dock();
        let middle = d.y + d.h / 2.0;
        assert_eq!(alpha(&p, d.x + 4.0, middle), 255);
        assert_eq!(alpha(&p, d.x - 2.0, middle), 0);
        assert_eq!(alpha(&p, d.x + d.w / 2.0, d.y + d.h + 2.0), 0);
    }

    #[test]
    fn swaps_red_and_blue_for_wayland() {
        let mut b = [1, 2, 3, 4, 5, 6, 7, 8];
        to_argb(&mut b);
        assert_eq!(b, [3, 2, 1, 4, 7, 6, 5, 8]);
    }

    #[test]
    fn glass_has_no_bright_line_along_its_edge() {
        let at = Rect { x: 4.0, y: 4.0, w: 160.0, h: 56.0 };
        let mut canvas = Pixmap::new(168, 64).unwrap();
        glass(&mut canvas.as_mut(), at, 18.0, 0.4, 1.0);
        let look = |y| canvas.pixel(80, y).unwrap();
        assert!((4..60).all(|y| look(y) == look(30)));
    }

    #[test]
    fn a_lit_pane_is_glass_yet_white_words_read_on_it_over_a_white_screen() {
        let at = Rect { x: 4.0, y: 4.0, w: 160.0, h: 56.0 };
        let mut canvas = Pixmap::new(168, 64).unwrap();
        pane(&mut canvas.as_mut(), at, 18.0, LIT, 1.0, 1.0);
        glass(&mut canvas.as_mut(), Rect { x: 0.0, y: 0.0, w: 168.0, h: 64.0 }, 20.0, 0.23, 1.0);
        let behind = |x, y| {
            let p = canvas.pixel(x, y).unwrap();
            let clear = 1.0 - f32::from(p.alpha()) / 255.0;
            [p.red(), p.green(), p.blue()].map(|part| f32::from(part) + 245.0 * clear)
        };
        assert!(canvas.pixel(80, 32).unwrap().alpha() < 200, "ô đặc quá, không còn là kính");
        let light = |part: [f32; 3]| {
            let part = part.map(|part| {
                let share = part / 255.0;
                if share <= 0.04045 { share / 12.92 } else { ((share + 0.055) / 1.055).powf(2.4) }
            });
            0.2126 * part[0] + 0.7152 * part[1] + 0.0722 * part[2] + 0.05
        };
        for y in [20, 40] {
            let apart = light([255.0; 3]) / light(behind(80, y));
            assert!(apart > 4.0, "hàng {y} chỉ {apart}");
        }
        assert_eq!(canvas.pixel(80, 62), Pixmap::clone(&canvas).pixel(20, 62));
    }

    #[test]
    fn a_picture_keeps_its_colours_inside_round_corners() {
        let mut image = Pixmap::new(112, 112).unwrap();
        image.fill(Color::from_rgba8(200, 40, 90, 255));
        let mut canvas = Pixmap::new(60, 60).unwrap();
        let at = Rect { x: 10.0, y: 10.0, w: 40.0, h: 40.0 };
        picture(&mut canvas.as_mut(), &image, at, 11.0, 1.0, 1.0);
        let middle = canvas.pixel(30, 30).unwrap();
        assert_eq!((middle.red(), middle.green(), middle.blue(), middle.alpha()), (200, 40, 90, 255));
        assert!(
            alpha(&canvas, 10.0, 10.0) == 0 && alpha(&canvas, 30.0, 10.0) == 255 && alpha(&canvas, 52.0, 30.0) == 0
        );
    }

    fn roughness(drawn: &Pixmap, strength: f32, inside: impl Fn(f32, f32) -> bool) -> f32 {
        let mut worst = 0.0f32;
        for (index, pixel) in drawn.pixels().iter().enumerate() {
            let (x, y) = ((index as u32 % drawn.width()) as f32, (index as u32 / drawn.width()) as f32);
            let hits =
                (0..256).filter(|n| inside(x + ((n % 16) as f32 + 0.5) / 16.0, y + ((n / 16) as f32 + 0.5) / 16.0));
            let ideal = hits.count() as f32 / 256.0;
            worst = worst.max((f32::from(pixel.alpha()) / 255.0 / strength - ideal).abs());
        }
        worst
    }

    fn within(r: Rect, radius: f32, x: f32, y: f32) -> bool {
        let far = |at: f32, start: f32, length: f32| (at - start - length / 2.0).abs() - (length / 2.0 - radius);
        let (across, down) = (far(x, r.x, r.w), far(y, r.y, r.h));
        across.max(0.0).hypot(down.max(0.0)) + across.max(down).min(0.0) <= radius
    }

    #[test]
    fn round_edges_are_smooth() {
        let r = Rect { x: 4.0, y: 3.0, w: 70.0, h: 30.0 };
        let mut plate = Pixmap::new(80, 40).unwrap();
        fill(&mut plate.as_mut(), r, 15.0, rgba(WHITE, 1.0), 1.0);
        let mut rim = Pixmap::new(80, 40).unwrap();
        outline(&mut rim.as_mut(), Rect { x: 4.5, y: 3.5, w: 69.0, h: 29.0 }, 14.5, 1.0, rgba(WHITE, 1.0), 1.0);
        let inner = Rect { x: 5.0, y: 4.0, w: 68.0, h: 28.0 };
        let mut ring = Pixmap::new(24, 24).unwrap();
        arc(&mut ring.as_mut(), (12.0, 12.0), 7.7, 2.6, 1.0, rgba(WHITE, 1.0), 1.0);
        let all = [
            roughness(&plate, 1.0, |x, y| within(r, 15.0, x, y)),
            roughness(&rim, 1.0, |x, y| within(r, 15.0, x, y) && !within(inner, 14.0, x, y)),
            roughness(&ring, 1.0, |x, y| (6.4..=9.0).contains(&(x - 12.0).hypot(y - 12.0))),
        ];
        assert!(all.iter().all(|worst| *worst < 0.09), "lệch {all:?}");
    }

    #[test]
    fn an_arc_starts_at_the_top_and_goes_clockwise() {
        let mut quarter = Pixmap::new(40, 40).unwrap();
        arc(&mut quarter.as_mut(), (20.0, 20.0), 12.0, 4.0, 0.25, rgba(WHITE, 1.0), 1.0);
        let seen = |x, y| quarter.pixel(x, y).unwrap().alpha();
        assert_eq!((seen(28, 11), seen(20, 8), seen(31, 20)), (255, 255, 255));
        assert_eq!((seen(11, 11), seen(28, 28), seen(20, 20)), (0, 0, 0));
    }

    #[test]
    fn a_picture_is_laid_like_tiny_skia_does_even_past_the_edges() {
        let mut image = Pixmap::new(9, 7).unwrap();
        for (place, pixel) in image.data_mut().chunks_exact_mut(4).enumerate() {
            let alpha = (place * 4) as u8;
            pixel.copy_from_slice(&[alpha / 2, alpha / 3, alpha, alpha]);
        }
        for (x, y) in [(3.0, 2.0), (-4.0, -3.0), (15.0, 9.0), (40.0, 2.0), (2.0, -30.0)] {
            let mut ours = Pixmap::new(20, 12).unwrap();
            ours.fill(Color::from_rgba8(40, 90, 20, 200));
            let mut theirs = ours.clone();
            stamp(&mut ours.as_mut(), &image, Rect { x, y, w: 9.0, h: 7.0 }, 0.7, 1.0);
            let paint = PixmapPaint { opacity: 0.7, ..PixmapPaint::default() };
            theirs.draw_pixmap(x as i32, y as i32, image.as_ref(), &paint, Transform::identity(), None);
            let far = ours.data().iter().zip(theirs.data()).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(far <= Some(1), "{x},{y}: {far:?}");
        }
    }
}
