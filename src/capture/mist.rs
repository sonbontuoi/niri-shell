use crate::view::Rect;
use tiny_skia::{FilterQuality, IntSize, Pixmap, PixmapPaint, Transform};

pub struct Seen<'a> {
    pub bytes: &'a [u8],
    pub width: usize,
    pub height: usize,
    pub stride: usize,
}

const CELL: usize = 4;
const VIVID: f32 = 1.2;

type Ink = [f32; 3];

pub fn reach(mist: f32) -> f32 {
    1.6 * 2f32.powf(1.0 + mist.clamp(0.0, 1.0) * 4.5)
}

impl Seen<'_> {
    fn at(&self, x: i64, y: i64) -> Ink {
        let (x, y) = (x.clamp(0, self.width as i64 - 1) as usize, y.clamp(0, self.height as i64 - 1) as usize);
        let at = y * self.stride + x * 4;
        [self.bytes[at + 2], self.bytes[at + 1], self.bytes[at]].map(f32::from)
    }

    fn cell(&self, x: i64, y: i64) -> Ink {
        let side = CELL as i64;
        let mut sum = [0.0; 3];
        for spot in 0..side * side {
            let ink = self.at(x * side + spot % side, y * side + spot / side);
            (0..3).for_each(|part| sum[part] += ink[part]);
        }
        sum.map(|part| part / (side * side) as f32)
    }
}

fn smear(line: &mut [Ink], old: &mut Vec<Ink>, radius: usize) {
    old.clear();
    old.extend_from_slice(line);
    let last = old.len() - 1;
    let share = 1.0 / (2 * radius + 1) as f32;
    let mut sum = [0.0; 3];
    for at in 0..=2 * radius {
        let ink = old[at.saturating_sub(radius).min(last)];
        (0..3).for_each(|part| sum[part] += ink[part]);
    }
    for (at, ink) in line.iter_mut().enumerate() {
        *ink = sum.map(|part| part * share);
        let (coming, going) = (old[(at + radius + 1).min(last)], old[at.saturating_sub(radius)]);
        (0..3).for_each(|part| sum[part] += coming[part] - going[part]);
    }
}

fn vivid(ink: Ink) -> [u8; 3] {
    let gray = ink[0] * 0.299 + ink[1] * 0.587 + ink[2] * 0.114;
    ink.map(|part| (gray + (part - gray) * VIVID).round().clamp(0.0, 255.0) as u8)
}

pub fn behind(seen: &Seen, area: Rect, reach: f32) -> Option<Pixmap> {
    if seen.width == 0 || seen.height == 0 || area.w < 1.0 || area.h < 1.0 {
        return None;
    }
    let cell = CELL as f32;
    let margin = (reach * 2.0 / cell).ceil() as i64;
    let (left, top) = ((area.x / cell).floor() as i64 - margin, (area.y / cell).floor() as i64 - margin);
    let columns = ((area.x + area.w) / cell).ceil() as i64 + margin - left;
    let rows = ((area.y + area.h) / cell).ceil() as i64 + margin - top;
    let (columns, rows) = (columns as usize, rows as usize);
    let spots = (0..rows * columns).map(|at| ((at % columns) as i64, (at / columns) as i64));
    let mut cells: Vec<Ink> = spots.map(|(x, y)| seen.cell(left + x, top + y)).collect();

    let radius = (reach / cell).round().max(1.0) as usize;
    let (mut old, mut column) = (Vec::new(), vec![[0.0; 3]; rows]);
    for _ in 0..3 {
        cells.chunks_exact_mut(columns).for_each(|line| smear(line, &mut old, radius));
        for x in 0..columns {
            (0..rows).for_each(|y| column[y] = cells[y * columns + x]);
            smear(&mut column, &mut old, radius);
            (0..rows).for_each(|y| cells[y * columns + x] = column[y]);
        }
    }

    let bytes = cells.into_iter().flat_map(|ink| {
        let [r, g, b] = vivid(ink);
        [r, g, b, 255]
    });
    let small = Pixmap::from_vec(bytes.collect(), IntSize::from_wh(columns as u32, rows as u32)?)?;
    let mut whole = Pixmap::new(area.w.round() as u32, area.h.round() as u32)?;
    let place =
        Transform::from_scale(cell, cell).post_translate(left as f32 * cell - area.x, top as f32 * cell - area.y);
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
    whole.draw_pixmap(0, 0, small.as_ref(), &paint, place, None);
    Some(whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: usize = 240;

    fn screen(color: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        let spots = (0..SIDE * SIDE).map(|at| (at % SIDE, at / SIDE));
        spots
            .flat_map(|(x, y)| {
                let [r, g, b] = color(x, y);
                [b, g, r, 0]
            })
            .collect()
    }

    fn mist(bytes: &[u8], area: Rect) -> Pixmap {
        let seen = Seen { bytes, width: SIDE, height: SIDE, stride: SIDE * 4 };
        behind(&seen, area, 24.0).unwrap()
    }

    fn red(picture: &Pixmap, x: u32) -> u8 {
        picture.pixel(x, picture.height() / 2).unwrap().red()
    }

    #[test]
    fn one_color_stays_that_color_right_up_to_the_screen_edge() {
        let picture = mist(&screen(|_, _| [90, 90, 90]), Rect { x: 0.0, y: 180.0, w: 240.0, h: 60.0 });
        assert_eq!((picture.width(), picture.height()), (240, 60));
        assert!(
            picture
                .pixels()
                .iter()
                .all(|p| p.alpha() == 255 && p.red().abs_diff(90) <= 1 && p.blue().abs_diff(90) <= 1)
        );
    }

    #[test]
    fn a_hard_edge_melts_into_a_slope() {
        let picture =
            mist(&screen(|x, _| [if x < 120 { 0 } else { 200 }; 3]), Rect { x: 40.0, y: 80.0, w: 160.0, h: 60.0 });
        let line: Vec<i32> = (0..160).map(|x| i32::from(red(&picture, x))).collect();
        assert!(line.windows(2).all(|pair| (0..=8).contains(&(pair[1] - pair[0]))), "{line:?}");
        assert!(line[0] < 20 && line[159] > 180 && (80..120).contains(&line[80]), "{line:?}");
    }

    #[test]
    fn colors_keep_their_places() {
        let picture = mist(&screen(|_, _| [200, 100, 20]), Rect { x: 100.0, y: 100.0, w: 40.0, h: 40.0 });
        let middle = picture.pixel(20, 20).unwrap();
        assert!(middle.red() > 190 && (85..=110).contains(&middle.green()) && middle.blue() < 30, "{middle:?}");
    }

    #[test]
    fn stronger_mist_reaches_further() {
        assert!(reach(0.0) < reach(0.5) && reach(0.5) < reach(1.0) && reach(1.0) < 80.0);
    }
}
