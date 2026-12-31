use super::area::overlap;
use crate::view::Rect;
pub use smithay_client_toolkit::reexports::client::protocol::wl_output::Transform as Turn;
use std::borrow::Cow;
use tiny_skia::{FilterQuality, IntSize, Pixmap, PixmapPaint, Transform};

pub struct Shot {
    pub place: Rect,
    pub pixels: Pixmap,
}

impl Shot {
    fn scale(&self) -> f32 {
        self.pixels.width() as f32 / self.place.w
    }
}

pub fn upright(bytes: &[u8], (width, height, stride): (u32, u32, u32), turn: Turn) -> (Cow<'_, [u8]>, u32, u32) {
    if turn == Turn::Normal && stride == width * 4 {
        return (bytes.into(), width, height);
    }
    let lying = matches!(turn, Turn::_90 | Turn::_270 | Turn::Flipped90 | Turn::Flipped270);
    let (w, h) = if lying { (height, width) } else { (width, height) };
    let from = |x: u32, y: u32| match turn {
        Turn::_90 => (y, w - 1 - x),
        Turn::_180 => (w - 1 - x, h - 1 - y),
        Turn::_270 => (h - 1 - y, x),
        Turn::Flipped => (w - 1 - x, y),
        Turn::Flipped90 => (y, x),
        Turn::Flipped180 => (x, h - 1 - y),
        Turn::Flipped270 => (h - 1 - y, w - 1 - x),
        _ => (x, y),
    };
    let mut stood = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            let (from_x, from_y) = from(x, y);
            let at = from_y as usize * stride as usize + from_x as usize * 4;
            stood.extend_from_slice(&bytes[at..at + 4]);
        }
    }
    (stood.into(), w, h)
}

pub fn from_screen(bytes: &[u8], width: u32, height: u32, stride: u32) -> Option<Pixmap> {
    let row = width as usize * 4;
    let mut solid: Vec<u8> =
        bytes.chunks_exact(stride as usize).take(height as usize).flat_map(|line| &line[..row]).copied().collect();
    for pixel in solid.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    Pixmap::from_vec(solid, IntSize::from_wh(width, height)?)
}

pub fn crop(shots: &[Shot], area: Rect) -> Option<Pixmap> {
    let seen: Vec<&Shot> = shots.iter().filter(|shot| overlap(shot.place, area).is_some()).collect();
    let scale = seen.iter().map(|shot| shot.scale()).reduce(f32::max)?;
    let side = |length: f32| (length * scale).round() as u32;
    let mut picture = Pixmap::new(side(area.w), side(area.h))?;
    for shot in seen {
        let zoom = scale / shot.scale();
        let quality = if zoom == 1.0 { FilterQuality::Nearest } else { FilterQuality::Bilinear };
        let at = |from: f32, start: f32| ((from - start) * scale).round();
        let transform = Transform::from_row(zoom, 0.0, 0.0, zoom, at(shot.place.x, area.x), at(shot.place.y, area.y));
        let paint = PixmapPaint { quality, ..PixmapPaint::default() };
        picture.draw_pixmap(0, 0, shot.pixels.as_ref(), &paint, transform, None);
    }
    Some(picture)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Color;

    fn shot(x: f32, scale: f32, color: Color) -> Shot {
        let mut pixels = Pixmap::new((100.0 * scale) as u32, (50.0 * scale) as u32).unwrap();
        pixels.fill(color);
        Shot { place: Rect { x, y: 0.0, w: 100.0, h: 50.0 }, pixels }
    }

    fn at(picture: &Pixmap, x: u32, y: u32) -> (u8, u8, u8, u8) {
        let p = picture.pixel(x, y).unwrap();
        (p.red(), p.green(), p.blue(), p.alpha())
    }

    const RED: (u8, u8, u8, u8) = (255, 0, 0, 255);
    const BLUE: (u8, u8, u8, u8) = (0, 0, 255, 255);

    fn red() -> Color {
        Color::from_rgba8(255, 0, 0, 255)
    }

    fn blue() -> Color {
        Color::from_rgba8(0, 0, 255, 255)
    }

    #[test]
    fn joins_two_screens_at_the_right_place() {
        let shots = [shot(0.0, 1.0, red()), shot(100.0, 1.0, blue())];
        let picture = crop(&shots, Rect { x: 90.0, y: 10.0, w: 30.0, h: 20.0 }).unwrap();
        assert_eq!((picture.width(), picture.height()), (30, 20));
        assert_eq!((at(&picture, 9, 0), at(&picture, 10, 0), at(&picture, 29, 19)), (RED, BLUE, BLUE));
    }

    #[test]
    fn keeps_every_pixel_of_a_scaled_screen() {
        let picture = crop(&[shot(0.0, 2.0, red())], Rect { x: 10.0, y: 10.0, w: 30.0, h: 20.0 }).unwrap();
        assert_eq!((picture.width(), picture.height(), at(&picture, 59, 39)), (60, 40, RED));
    }

    #[test]
    fn mixed_scales_follow_the_sharper_screen() {
        let shots = [shot(0.0, 1.0, red()), shot(100.0, 2.0, blue())];
        let picture = crop(&shots, Rect { x: 90.0, y: 0.0, w: 20.0, h: 10.0 }).unwrap();
        assert_eq!((picture.width(), at(&picture, 18, 5), at(&picture, 21, 5)), (40, RED, BLUE));
        let one = crop(&shots, Rect { x: 0.0, y: 0.0, w: 20.0, h: 10.0 }).unwrap();
        assert_eq!(one.width(), 20);
    }

    #[test]
    fn nothing_there_gives_no_picture() {
        assert!(crop(&[shot(0.0, 1.0, red())], Rect { x: 500.0, y: 0.0, w: 20.0, h: 10.0 }).is_none());
    }

    #[test]
    fn a_turned_screen_stands_up_again() {
        let pixel = |n: u8| [n, n, n, n];
        let bytes: Vec<u8> = (1..=6).flat_map(pixel).collect();
        let stood = |turn| {
            let (bytes, w, h) = upright(&bytes, (3, 2, 12), turn);
            (w, h, bytes.chunks(4).map(|pixel| pixel[0]).collect::<Vec<_>>())
        };
        assert_eq!(stood(Turn::Normal), (3, 2, vec![1, 2, 3, 4, 5, 6]));
        assert_eq!(stood(Turn::_180), (3, 2, vec![6, 5, 4, 3, 2, 1]));
        assert_eq!(stood(Turn::Flipped), (3, 2, vec![3, 2, 1, 6, 5, 4]));
        assert_eq!(stood(Turn::Flipped180), (3, 2, vec![4, 5, 6, 1, 2, 3]));
        assert_eq!(stood(Turn::_90), (2, 3, vec![4, 1, 5, 2, 6, 3]));
        assert_eq!(stood(Turn::_270), (2, 3, vec![3, 6, 2, 5, 1, 4]));
        assert_eq!(stood(Turn::Flipped90), (2, 3, vec![1, 4, 2, 5, 3, 6]));
        assert_eq!(stood(Turn::Flipped270), (2, 3, vec![6, 3, 5, 2, 4, 1]));
    }

    #[test]
    fn screen_bytes_become_solid_colours() {
        let bytes = [10, 20, 30, 0, 40, 50, 60, 77, 1, 1, 1, 1];
        let picture = from_screen(&bytes, 2, 1, 12).unwrap();
        assert_eq!((at(&picture, 0, 0), at(&picture, 1, 0)), ((30, 20, 10, 255), (60, 50, 40, 255)));
    }
}
