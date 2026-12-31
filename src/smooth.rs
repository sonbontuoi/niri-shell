use crate::view::Rect;
use std::{f32::consts::PI, ops::Range};
use tiny_skia::{Color, PixmapMut};

pub type Ink = [f32; 4];
const PAIR: u32 = 0x00ff_00ff;

pub fn ink(color: Color, seen: f32) -> Ink {
    let alpha = color.alpha() * seen;
    [color.red() * alpha, color.green() * alpha, color.blue() * alpha, alpha]
}

pub fn cover(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

fn whole(ink: Ink) -> u32 {
    u32::from_le_bytes(ink.map(|part| (part * 255.0 + 0.5) as u8))
}

fn shared(pixel: u32, share: u32) -> u32 {
    let shrink = |pair: u32| {
        let pair = pair * share + 0x0080_0080;
        ((pair + ((pair >> 8) & PAIR)) >> 8) & PAIR
    };
    shrink(pixel & PAIR) | (shrink((pixel >> 8) & PAIR) << 8)
}

fn laid(new: u32, old: u32) -> u32 {
    new + shared(old, 255 - (new >> 24))
}

fn each(pixels: &mut [u8], put: impl Fn(u32) -> u32) {
    for pixel in pixels.as_chunks_mut().0 {
        *pixel = put(u32::from_le_bytes(*pixel)).to_le_bytes();
    }
}

pub fn over(pixels: &mut [u8], ink: Ink) {
    let ink = whole(ink);
    each(pixels, |old| laid(ink, old));
}

pub fn under(pixels: &mut [u8], ink: Ink) {
    let ink = whole(ink);
    each(pixels, |old| laid(old, ink));
}

pub fn lay(pixels: &mut [u8], picture: &[u8], seen: f32) {
    let seen = (seen.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    for (pixel, new) in pixels.as_chunks_mut().0.iter_mut().zip(picture.as_chunks().0) {
        *pixel = laid(shared(u32::from_le_bytes(*new), seen), u32::from_le_bytes(*pixel)).to_le_bytes();
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Shape {
    middle: (f32, f32),
    half: (f32, f32),
    radius: f32,
}

impl Shape {
    pub fn new(r: Rect, radius: f32, scale: f32) -> Self {
        let half = ((r.w * scale / 2.0).max(0.0), (r.h * scale / 2.0).max(0.0));
        let middle = (r.x * scale + half.0, r.y * scale + half.1);
        Self { middle, half, radius: (radius * scale).clamp(0.0, half.0.min(half.1)) }
    }

    pub fn inset(self, by: f32) -> Self {
        let half = ((self.half.0 - by).max(0.0), (self.half.1 - by).max(0.0));
        Self { half, radius: (self.radius - by).max(0.0), ..self }
    }

    pub fn distance(&self, x: f32, y: f32) -> f32 {
        let across = (x - self.middle.0).abs() - self.half.0 + self.radius;
        let down = (y - self.middle.1).abs() - self.half.1 + self.radius;
        let outside = if across > 0.0 && down > 0.0 { across.hypot(down) } else { across.max(down).max(0.0) };
        outside + across.max(down).min(0.0) - self.radius
    }

    fn thin(&self) -> f32 {
        (self.half.0 * 2.0).min(1.0) * (self.half.1 * 2.0).min(1.0)
    }

    pub fn sweep(&self, canvas: &mut PixmapMut, reach: f32, mut put: impl FnMut(&mut [u8], f32, f32)) {
        let (width, height) = (canvas.width() as usize, canvas.height() as usize);
        let span = |middle: f32, half: f32, most: usize| -> Range<usize> {
            let end = (middle + half + reach).ceil().max(0.0) as usize;
            ((middle - half - reach).floor().max(0.0) as usize).min(most)..end.min(most)
        };
        let (columns, lines) = (span(self.middle.0, self.half.0, width), span(self.middle.1, self.half.1, height));
        let border = (self.radius + reach + 2.0).ceil() as usize;
        let even = if columns.len() > border * 2 {
            columns.start + border..columns.end - border
        } else {
            columns.end..columns.end
        };
        for y in lines {
            let line = &mut canvas.data_mut()[y * width * 4..(y + 1) * width * 4];
            let down = y as f32 + 0.5;
            for x in (columns.start..even.start).chain(even.end..columns.end) {
                put(&mut line[x * 4..x * 4 + 4], down, self.distance(x as f32 + 0.5, down));
            }
            if !even.is_empty() {
                put(&mut line[even.start * 4..even.end * 4], down, self.distance(self.middle.0, down));
            }
        }
    }

    pub fn fill(&self, canvas: &mut PixmapMut, color: Color) {
        let thin = self.thin();
        self.sweep(canvas, 1.0, |pixels, _, distance| {
            let seen = cover(distance) * thin;
            if seen > 0.0 {
                let ink = ink(color, seen);
                over(pixels, ink);
            }
        });
    }

    pub fn fill_inside(&self, canvas: &mut PixmapMut, color: Color, solid: f32) {
        let (whole, thin) = (255.0 * solid.max(0.05), self.thin());
        self.sweep(canvas, 1.0, |pixels, _, distance| {
            let seen = cover(distance) * thin;
            if seen > 0.0 {
                for pixel in pixels.chunks_exact_mut(4).filter(|pixel| pixel[3] > 0) {
                    over(pixel, ink(color, seen * (f32::from(pixel[3]) / whole).min(1.0)));
                }
            }
        });
    }

    pub fn outline(&self, canvas: &mut PixmapMut, width: f32, color: Color) {
        let thin = self.thin();
        self.sweep(canvas, width / 2.0 + 1.0, |pixels, _, distance| {
            let seen = band(distance, width) * thin;
            if seen > 0.0 {
                let ink = ink(color, seen);
                over(pixels, ink);
            }
        });
    }
}

pub fn band(distance: f32, width: f32) -> f32 {
    (cover(distance - width / 2.0) - cover(distance + width / 2.0)).max(0.0)
}

pub fn arc(canvas: &mut PixmapMut, (x, y): (f32, f32), radius: f32, width: f32, share: f32, color: Color) {
    let end = 2.0 * PI * share.clamp(0.0, 1.0);
    let tip = (radius * end.sin(), -radius * end.cos());
    let whole = Rect { x: x - radius, y: y - radius, w: radius * 2.0, h: radius * 2.0 };
    Shape { radius: 0.0, ..Shape::new(whole, 0.0, 1.0) }.each(canvas, width / 2.0 + 1.0, |pixel, px, py| {
        let (across, down) = (px - x, py - y);
        let on_ring = band(across.hypot(down) - radius, width);
        let seen = if share >= 1.0 || across.atan2(-down).rem_euclid(2.0 * PI) <= end {
            on_ring
        } else {
            let start = across.hypot(down + radius);
            cover(start.min((across - tip.0).hypot(down - tip.1)) - width / 2.0)
        };
        if seen > 0.0 {
            over(pixel, ink(color, seen));
        }
    });
}

impl Shape {
    fn each(&self, canvas: &mut PixmapMut, reach: f32, mut put: impl FnMut(&mut [u8], f32, f32)) {
        let (width, height) = (canvas.width() as usize, canvas.height() as usize);
        let from = |middle: f32, half: f32| (middle - half - reach).floor().max(0.0) as usize;
        let to = |middle: f32, half: f32, most: usize| ((middle + half + reach).ceil().max(0.0) as usize).min(most);
        for y in from(self.middle.1, self.half.1)..to(self.middle.1, self.half.1, height) {
            for x in from(self.middle.0, self.half.0)..to(self.middle.0, self.half.0, width) {
                let at = (y * width + x) * 4;
                put(&mut canvas.data_mut()[at..at + 4], x as f32 + 0.5, y as f32 + 0.5);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_without_room_draws_nothing() {
        for (w, h) in [(-0.9, 20.0), (20.0, -3.0), (0.0, 0.0)] {
            let mut canvas = tiny_skia::Pixmap::new(30, 30).unwrap();
            let rect = Rect { x: 4.0, y: 4.0, w, h };
            Shape::new(rect, 8.0, 1.0).fill(&mut canvas.as_mut(), tiny_skia::Color::WHITE);
            Shape::new(rect, 8.0, 1.0).outline(&mut canvas.as_mut(), 1.0, tiny_skia::Color::WHITE);
            assert!(canvas.data().iter().all(|part| *part == 0), "{w}x{h}");
        }
    }

    fn close(got: &[u8], wanted: impl Iterator<Item = f32>) {
        for (place, (got, wanted)) in got.iter().zip(wanted).enumerate() {
            assert!((f32::from(*got) - wanted).abs() <= 1.5, "{place}: {got} so với {wanted}");
        }
        assert!(got.chunks_exact(4).all(|pixel| pixel[..3].iter().all(|part| *part <= pixel[3])));
    }

    #[test]
    fn mixing_whole_rows_stays_next_to_the_exact_sum() {
        let row: Vec<u8> = (0..=255u8).flat_map(|a| [a / 2, a / 3, a, a]).collect();
        let other: Vec<u8> = (0..=255u8).rev().flat_map(|a| [a, a / 5, a / 2, a]).collect();
        for ink in [[0.2, 0.1, 0.33, 0.4], [0.0, 0.0, 0.0, 1.0], [1.0; 4], [0.0; 4], [0.004, 0.0, 0.002, 0.01]] {
            let whole = ink.map(|part| part * 255.0);
            let alpha = |place: usize| f32::from(row[place | 3]) / 255.0;
            let mut above = row.clone();
            over(&mut above, ink);
            close(&above, row.iter().enumerate().map(|(n, old)| whole[n % 4] + f32::from(*old) * (1.0 - ink[3])));
            let mut below = row.clone();
            under(&mut below, ink);
            close(&below, row.iter().enumerate().map(|(n, old)| f32::from(*old) + whole[n % 4] * (1.0 - alpha(n))));
        }
        for seen in [0.0, 0.3, 1.0] {
            let mut laid = row.clone();
            lay(&mut laid, &other, seen);
            let alpha = |place: usize| f32::from(other[place | 3]) / 255.0 * seen;
            let sum = |(n, old): (usize, &u8)| f32::from(other[n]) * seen + f32::from(*old) * (1.0 - alpha(n));
            close(&laid, row.iter().enumerate().map(sum));
        }
    }
}
