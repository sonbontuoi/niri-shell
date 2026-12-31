use std::path::{Path, PathBuf};
use tiny_skia::{Pixmap, PremultipliedColorU8};

pub const SIDE: u32 = 112;
const LARGEST: usize = 8192;

pub fn file_of(text: &str) -> Option<PathBuf> {
    let path = text.strip_prefix("file://").map(decoded).unwrap_or_else(|| text.to_owned());
    path.starts_with('/').then(|| PathBuf::from(path))
}

fn decoded(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        let pair = after.get(..2).and_then(|pair| std::str::from_utf8(pair).ok());
        match pair.and_then(|pair| u8::from_str_radix(pair, 16).ok()).filter(|_| *first == b'%') {
            Some(byte) => (bytes.push(byte), rest = &after[2..]).0,
            None => (bytes.push(*first), rest = after).0,
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn load(path: &Path) -> Option<Pixmap> {
    if path.extension().is_some_and(|kind| kind == "svg") {
        return crate::icons::load(path, SIDE);
    }
    let (width, height) = image::image_dimensions(path).ok()?;
    if width.max(height) as usize > LARGEST {
        return None;
    }
    let picture = image::open(path).ok()?.into_rgba8();
    from_rows(width as usize, height as usize, |x, y| picture.get_pixel(x as u32, y as u32).0)
}

pub fn from_rows(width: usize, height: usize, pixel: impl Fn(usize, usize) -> [u8; 4]) -> Option<Pixmap> {
    squared(SIDE, width, height, pixel)
}

pub fn squared(out: u32, width: usize, height: usize, pixel: impl Fn(usize, usize) -> [u8; 4]) -> Option<Pixmap> {
    if !(1..=LARGEST).contains(&width) || !(1..=LARGEST).contains(&height) {
        return None;
    }
    let side = width.min(height);
    let (left, top) = ((width - side) / 2, (height - side) / 2);
    let wide = out as usize;
    let mut out = Pixmap::new(out, out)?;
    let span = |place: usize| {
        let from = place * side / wide;
        from..((place + 1) * side / wide).max(from + 1)
    };
    for (place, target) in out.pixels_mut().iter_mut().enumerate() {
        let (columns, rows) = (span(place % wide), span(place / wide));
        let count = (columns.len() * rows.len()) as u32;
        let mut sum = [0u32; 4];
        for y in rows {
            for x in columns.clone() {
                let [red, green, blue, seen] = pixel(left + x, top + y).map(u32::from);
                for (total, part) in sum.iter_mut().zip([red * seen, green * seen, blue * seen, seen * 255]) {
                    *total += part / 255;
                }
            }
        }
        let [red, green, blue, seen] = sum.map(|total| (total / count) as u8);
        *target = PremultipliedColorU8::from_rgba(red.min(seen), green.min(seen), blue.min(seen), seen)?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_on_this_machine_are_opened() {
        let path = |text| file_of(text).map(|path| path.to_string_lossy().into_owned());
        assert_eq!(path("file:///tmp/%E1%BA%A3nh%20m%E1%BB%9Bi.png").as_deref(), Some("/tmp/ảnh mới.png"));
        assert_eq!(path("/tmp/a%b.png").as_deref(), Some("/tmp/a%b.png"));
        assert_eq!([path("https://a.b/c.png"), path("telegram"), path("")], [None, None, None]);
    }

    #[test]
    fn the_middle_square_is_kept_and_edges_stay_see_through() {
        let drawn = from_rows(400, 200, |x, _| if (100..300).contains(&x) { [255, 0, 0, 128] } else { [0; 4] });
        let drawn = drawn.unwrap();
        let sides = [drawn.pixel(0, 50).unwrap(), drawn.pixel(SIDE - 1, 50).unwrap()];
        assert!(sides.iter().all(|pixel| pixel.red() == 128 && pixel.alpha() == 128));
        assert!(from_rows(0, 5, |_, _| [0; 4]).is_none());
        assert!(from_rows(20, 20, |_, _| [9, 9, 9, 255]).unwrap().pixels().iter().all(|p| p.red() == 9));
    }
}
