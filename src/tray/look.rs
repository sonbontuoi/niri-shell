use super::{Facts, told};
use crate::{icons, picture};
use std::path::PathBuf;
use tiny_skia::{Pixmap, PremultipliedColorU8};

pub const SIDE: u32 = 32;
const PANEL: u32 = 22;
const PLAIN: &str = "application-x-executable-symbolic";
const DARK: u32 = 96;
const GREY: u8 = 40;

type Raw = Vec<(i32, i32, Vec<u8>)>;

#[derive(Debug, Clone, Default)]
pub struct Shelf {
    pub roots: Vec<PathBuf>,
    pub theme: String,
}

impl Shelf {
    pub fn look(&self, facts: &Facts, calls: bool) -> Option<Pixmap> {
        let kinds: &[&str] = if calls { &["AttentionIcon", "Icon"] } else { &["Icon"] };
        let own = told::<String>(facts, "IconThemePath").filter(|path| !path.is_empty()).map(PathBuf::from);
        let found = kinds.iter().find_map(|kind| {
            let name = told::<String>(facts, &format!("{kind}Name")).filter(|name| !name.is_empty());
            let named = name.and_then(|name| self.named(&name, own.clone()));
            named.or_else(|| drawn(&told::<Raw>(facts, &format!("{kind}Pixmap"))?))
        });
        let mut found = found.or_else(|| icons::symbolic(&self.roots, &self.theme, PLAIN, SIDE))?;
        make_readable(&mut found);
        Some(found)
    }

    fn named(&self, name: &str, own: Option<PathBuf>) -> Option<Pixmap> {
        if name.ends_with("-symbolic") {
            let roots: Vec<PathBuf> = own.into_iter().chain(self.roots.iter().cloned()).collect();
            return icons::symbolic(&roots, &self.theme, name, SIDE);
        }
        let own = own.and_then(|own| icons::find(&[own], &self.theme, name, SIDE));
        let small = || icons::find(&self.roots, &self.theme, name, PANEL);
        let path = own.or_else(|| small().filter(|path| path.extension().is_some_and(|kind| kind == "svg")));
        icons::load(&path.or_else(|| icons::find(&self.roots, &self.theme, name, SIDE))?, SIDE)
    }
}

fn drawn(sizes: &Raw) -> Option<Pixmap> {
    let whole = |(w, h, bytes): &&(i32, i32, Vec<u8>)| *w > 0 && *h > 0 && bytes.len() >= (*w * *h * 4) as usize;
    let far = |(w, _, _): &&(i32, i32, Vec<u8>)| (*w < SIDE as i32, w.abs_diff(SIDE as i32));
    let (w, h, bytes) = sizes.iter().filter(whole).min_by_key(far)?;
    picture::squared(SIDE, *w as usize, *h as usize, |x, y| {
        let at = (y * *w as usize + x) * 4;
        [bytes[at + 1], bytes[at + 2], bytes[at + 3], bytes[at]]
    })
}

fn make_readable(look: &mut Pixmap) {
    let seen: Vec<_> =
        look.pixels().iter().filter(|pixel| pixel.alpha() > 60).map(|pixel| pixel.demultiply()).collect();
    let plain = seen.iter().all(|c| {
        let (low, high) = (c.red().min(c.green()).min(c.blue()), c.red().max(c.green()).max(c.blue()));
        high - low < GREY
    });
    let light: u32 = seen.iter().map(|c| (u32::from(c.red()) + u32::from(c.green()) + u32::from(c.blue())) / 3).sum();
    if plain && !seen.is_empty() && light / (seen.len() as u32) < DARK {
        for pixel in look.pixels_mut() {
            let seen = pixel.alpha();
            *pixel = PremultipliedColorU8::from_rgba(seen, seen, seen, seen).unwrap_or(*pixel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::facts, *};
    use zbus::Variant;

    fn raw(side: i32, color: [u8; 4]) -> (i32, i32, Vec<u8>) {
        (side, side, color.repeat((side * side) as usize))
    }

    fn middle(look: &Pixmap) -> [u8; 4] {
        let pixel = look.pixel(SIDE / 2, SIDE / 2).unwrap();
        [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
    }

    #[test]
    fn sent_pictures_are_read_in_the_right_order_and_the_nearest_size_wins() {
        let sizes = vec![raw(16, [255, 0, 200, 0]), raw(48, [255, 200, 0, 0]), raw(256, [255, 0, 0, 200])];
        let look = Shelf::default().look(&facts(&[("IconPixmap", Variant::from(sizes))]), false).unwrap();
        assert_eq!((look.width(), middle(&look)), (SIDE, [200, 0, 0, 255]));
    }

    #[test]
    fn a_broken_picture_is_not_read_past_its_end() {
        let sizes = vec![(64, 64, vec![255; 40]), (-1, 5, vec![]), (0, 0, vec![])];
        assert!(drawn(&sizes).is_none());
    }

    #[test]
    fn a_calling_app_may_have_its_own_picture() {
        let both = facts(&[
            ("IconPixmap", Variant::from(vec![raw(32, [255, 200, 0, 0])])),
            ("AttentionIconPixmap", Variant::from(vec![raw(32, [255, 0, 200, 0])])),
        ]);
        let look = |calls| middle(&Shelf::default().look(&both, calls).unwrap());
        assert_eq!((look(false), look(true)), ([200, 0, 0, 255], [0, 200, 0, 255]));
        let one = facts(&[("IconPixmap", Variant::from(vec![raw(32, [255, 200, 0, 0])]))]);
        assert_eq!(middle(&Shelf::default().look(&one, true).unwrap()), [200, 0, 0, 255]);
    }

    #[test]
    fn a_black_drawing_turns_white_on_dark_glass_but_colours_stay() {
        let look = |color| {
            let one = facts(&[("IconPixmap", Variant::from(vec![raw(32, color)]))]);
            middle(&Shelf::default().look(&one, false).unwrap())
        };
        assert_eq!(look([255, 35, 38, 41]), [255, 255, 255, 255]);
        assert_eq!(look([255, 20, 20, 120]), [20, 20, 120, 255]);
        assert_eq!(look([255, 230, 230, 230]), [230, 230, 230, 255]);
    }
}
