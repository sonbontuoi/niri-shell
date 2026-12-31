use super::{Bar, CELL, CELL_GAP, ICON, LAMP, LAMP_GAP, Mark, PAD, Piece, QUIET, RING, SILENT, UNREAD};
use crate::{
    anim::{Fade, clear},
    render::{self, ACCENT, Painter, RED, TEXT, WHITE, rgba},
    status::BLUETOOTH,
    view::Rect,
};
use tiny_skia::PixmapMut;

const LINE: f32 = 2.6;
const GREEN: [u8; 3] = [126, 217, 142];
const RECORD: [u8; 3] = [237, 51, 59];

impl Bar {
    pub fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let style = &self.style;
        for plate in self.plates() {
            render::glass(canvas, plate, style.radius, style.solid, scale);
        }
        self.glide.paint_inside(canvas, style.solid, 0.12, scale);
        for (piece, place) in self.places() {
            let shown = self.presence(piece) * self.reveal.value.clamp(0.0, 1.0);
            let lit = 0.08 * self.press[piece as usize].value;
            let inner = Rect { x: place.x + 3.0, y: place.y + 3.0, w: place.w - 6.0, h: place.h - 6.0 };
            render::fill(canvas, inner, style.radius - 3.0, rgba(WHITE, lit * shown), scale);
            match piece {
                Piece::Spaces => self.paint_spaces(canvas, shown, scale),
                Piece::Clock => {
                    self.words(painter, canvas, &self.clock, place.x + PAD, place, shown, scale);
                    self.paint_news(painter, canvas, place, shown, scale);
                }
                Piece::Limits => self.paint_rings(canvas, place, shown, scale),
                Piece::Typing => self.words(painter, canvas, &self.typing, place.x + PAD, place, shown, scale),
                Piece::Tray => self.paint_tray(canvas, shown, scale),
                Piece::Status => self.paint_marks(painter, canvas, place, shown, scale),
                Piece::Film => {
                    let (x, y) = (place.x + PAD, place.y + (place.h - LAMP) / 2.0);
                    render::fill(canvas, Rect { x, y, w: LAMP, h: LAMP }, LAMP / 2.0, rgba(RECORD, shown), scale);
                    self.words(painter, canvas, &self.film, x + LAMP + LAMP_GAP, place, shown, scale);
                }
            }
        }
    }

    fn paint_news(&self, painter: &Painter, canvas: &mut PixmapMut, place: Rect, shown: f32, scale: f32) {
        let (unread, quiet) = (self.unread.value.clamp(0.0, 1.0), self.quiet.value.clamp(0.0, 1.0));
        let (x, middle) = (place.x + PAD + self.clock_width.value, place.y + place.h / 2.0);
        let bell = Rect { x: x + QUIET - ICON, y: middle - ICON / 2.0, w: ICON, h: ICON };
        painter.glyph(canvas, SILENT, bell, 0.75 * shown * clear(1.0 - quiet), scale);
        let side = 7.0 * unread;
        let middle_x = x + QUIET * quiet + UNREAD - 3.5;
        let dot = Rect { x: middle_x - side / 2.0, y: middle - side / 2.0, w: side, h: side };
        render::fill(canvas, dot, side / 2.0, rgba(ACCENT, unread * shown), scale);
    }

    fn paint_spaces(&self, canvas: &mut PixmapMut, shown: f32, scale: f32) {
        for (dot, (_, rect)) in self.spaces.iter().zip(self.dots()) {
            let grown = 1.5 * dot.hover.value * (1.0 - dot.active.value);
            let rect = Rect { x: rect.x - grown, y: rect.y - grown, w: rect.w + grown * 2.0, h: rect.h + grown * 2.0 };
            let strength = 0.38 + 0.57 * dot.active.value + 0.25 * dot.hover.value * (1.0 - dot.active.value);
            render::fill(canvas, rect, rect.h / 2.0, rgba(WHITE, strength * shown * dot.presence.value), scale);
        }
    }

    fn paint_rings(&self, canvas: &mut PixmapMut, place: Rect, shown: f32, scale: f32) {
        let y = place.y + place.h / 2.0;
        for ring in self.rings() {
            let radius = (RING * ring.opacity - LINE) / 2.0;
            let seen = ring.opacity * shown * if ring.old { 0.45 } else { 1.0 };
            let color = render::heat(ring.provider.color(), ring.arc);
            render::arc(canvas, (ring.x, y), radius, LINE, 1.0, rgba(WHITE, 0.17 * seen), scale);
            render::arc(canvas, (ring.x, y), radius, LINE, ring.arc, rgba(color, seen), scale);
        }
    }

    fn paint_marks(&self, painter: &Painter, canvas: &mut PixmapMut, place: Rect, shown: f32, scale: f32) {
        for (mark, x, presence) in self.along_marks(place.x + PAD).0 {
            let seen = presence * shown;
            let icon = Rect { x, y: place.y + (place.h - ICON) / 2.0, w: ICON, h: ICON };
            match mark {
                Mark::Bluetooth => painter.glyph(canvas, BLUETOOTH, icon, seen * 0.92, scale),
                Mark::Network => swap(painter, canvas, &self.link, icon, seen, scale),
                Mark::Sound => swap(painter, canvas, &self.sound, icon, seen, scale),
                Mark::Battery => self.paint_battery(painter, canvas, Rect { x, ..place }, seen, scale),
            }
        }
    }

    fn paint_battery(&self, painter: &Painter, canvas: &mut PixmapMut, place: Rect, seen: f32, scale: f32) {
        let Some(cell) = &self.cell else { return };
        let body = Rect { x: place.x, y: place.y + (place.h - 12.0) / 2.0, w: CELL - 3.0, h: 12.0 };
        render::outline(canvas, body, 3.8, 1.2, rgba(WHITE, 0.55 * seen), scale);
        let nub = Rect { x: body.x + body.w + 1.0, y: body.y + 3.8, w: 1.8, h: 4.4 };
        render::fill(canvas, nub, 0.9, rgba(WHITE, 0.55 * seen), scale);
        let low = !cell.battery.plugged && cell.battery.percent <= 15;
        let color = if low { RED } else { render::mix(WHITE, GREEN, cell.charging.value.clamp(0.0, 1.0)) };
        let room = body.w - 4.4;
        let fill = Rect { x: body.x + 2.2, y: body.y + 2.2, w: (room * cell.fill.value).max(2.0), h: body.h - 4.4 };
        render::fill(canvas, fill, 1.8, rgba(color, seen), scale);
        self.words(painter, canvas, &cell.text, place.x + CELL + CELL_GAP, place, seen, scale);
    }

    #[allow(clippy::too_many_arguments)]
    fn words(
        &self,
        painter: &Painter,
        canvas: &mut PixmapMut,
        text: &Fade<String>,
        x: f32,
        place: Rect,
        seen: f32,
        scale: f32,
    ) {
        let size = self.style.text;
        let baseline = place.y + place.h / 2.0 + size * 0.36;
        let before = text.before.as_deref().unwrap_or(&text.now);
        let same = before.char_indices().zip(text.now.chars()).find(|((_, a), b)| a != b).map_or(0, |((at, _), _)| at);
        let kept = if text.before.is_some() { &text.now[..same] } else { &text.now };
        painter.text(canvas, kept, (x, baseline), size, (TEXT, seen), scale);
        if text.before.is_some() {
            let x = x + painter.measure(kept, size);
            let new = text.amount();
            painter.text(canvas, &before[same..], (x, baseline), size, (TEXT, seen * clear(new)), scale);
            painter.text(canvas, &text.now[same..], (x, baseline), size, (TEXT, seen * clear(1.0 - new)), scale);
        }
    }
}

fn swap(painter: &Painter, canvas: &mut PixmapMut, icon: &Fade<&'static str>, at: Rect, seen: f32, scale: f32) {
    let new = icon.amount();
    if let Some(before) = icon.before {
        painter.glyph(canvas, before, at, seen * 0.92 * (1.0 - new), scale);
    }
    painter.glyph(canvas, icon.now, at, seen * 0.92 * new, scale);
}
