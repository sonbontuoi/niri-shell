use image::{DynamicImage, ImageDecoder, ImageReader, imageops::FilterType, metadata::Orientation};
use niri_shell_tongue::say;
use std::path::{Path, PathBuf};

pub const EMPTY: [u8; 4] = [0x40, 0x40, 0x40, 0xff];
const DEEPEST: usize = 4;

pub fn list(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for dir in dirs {
        gather(dir, 0, &mut found);
    }
    found.sort();
    found.dedup();
    found
}

pub fn title(path: &Path) -> String {
    let name = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let above = |steps| path.ancestors().nth(steps).and_then(Path::file_name);
    if above(2).is_none_or(|folder| folder != "contents") {
        return name(path.file_stem());
    }
    let dark = above(1).is_some_and(|folder| folder == "images_dark");
    let name = name(above(3));
    if dark { say!("{} (dark)", name) } else { name }
}

fn gather(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let package = dir.join("contents");
    if package.is_dir() {
        found.extend(["images", "images_dark"].iter().filter_map(|kind| largest(&package.join(kind))));
        return;
    }
    for path in entries(dir) {
        if path.is_dir() {
            if depth < DEEPEST {
                gather(&path, depth + 1, found);
            }
        } else if is_picture(&path) {
            found.push(path);
        }
    }
}

fn entries(dir: &Path) -> impl Iterator<Item = PathBuf> {
    dir.read_dir().into_iter().flatten().flatten().map(|e| e.path())
}

fn is_picture(path: &Path) -> bool {
    let kind = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    matches!(kind.as_deref(), Some("jpg" | "jpeg" | "png" | "webp"))
}

fn largest(dir: &Path) -> Option<PathBuf> {
    let area = |path: &PathBuf| {
        let (w, h) = path.file_stem()?.to_str()?.split_once('x')?;
        Some(w.parse::<u64>().ok()? * h.parse::<u64>().ok()?)
    };
    entries(dir).filter(|p| is_picture(p)).max_by_key(area)
}

pub fn load(path: &Path, width: u32, height: u32) -> Result<Vec<u8>, String> {
    let picture = open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let fitted = picture.resize_to_fill(width, height, FilterType::Triangle).into_rgb8();
    Ok(fitted.pixels().flat_map(|p| [p[2], p[1], p[0], 0xff]).collect())
}

pub(crate) fn open(path: &Path) -> image::ImageResult<DynamicImage> {
    let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    let turned = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(turned);
    Ok(picture)
}

pub fn blend(from: &[u8], to: &[u8], amount: f32, out: &mut [u8]) {
    let new = (amount.clamp(0.0, 1.0) * 256.0) as u16;
    let old = 256 - new;
    for ((out, from), to) in out.iter_mut().zip(from).zip(to) {
        *out = ((u16::from(*from) * old + u16::from(*to) * new) >> 8) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("niri-shell-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn image(&self, name: &str, width: u32, height: u32) -> PathBuf {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let third = |x| [Rgb([255, 0, 0]), Rgb([0, 255, 0]), Rgb([0, 0, 255])][(x * 3 / width) as usize];
            RgbImage::from_fn(width, height, |x, _| third(x)).save(&path).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn wide_picture_is_cropped_to_its_middle() {
        let f = Folder::new("cat");
        let pixels = load(&f.image("a.png", 90, 30), 20, 20).unwrap();
        assert_eq!(pixels.len(), 20 * 20 * 4);
        let middle = (10 * 20 + 10) * 4;
        assert_eq!(pixels[middle..middle + 4], [0, 255, 0, 255]);
        assert_eq!(pixels[4 * 2..4 * 2 + 4], [0, 255, 0, 255]);
    }

    #[test]
    fn stores_blue_first_for_wayland() {
        let f = Folder::new("mau");
        let pixels = load(&f.image("a.png", 90, 30), 90, 30).unwrap();
        assert_eq!(pixels[..4], [0, 0, 255, 255]);
    }

    #[test]
    fn broken_picture_is_an_error() {
        let f = Folder::new("hong");
        let path = f.0.join("a.png");
        std::fs::write(&path, "không phải ảnh").unwrap();
        assert!(load(&path, 10, 10).is_err_and(|e| !e.is_empty()));
    }

    #[test]
    fn blends_from_one_picture_to_the_other() {
        let mut out = [9; 4];
        for (amount, expected) in [(0.0, [0, 100, 200, 255]), (1.0, [200, 0, 100, 255]), (0.5, [100, 50, 150, 255])] {
            blend(&[0, 100, 200, 255], &[200, 0, 100, 255], amount, &mut out);
            assert!(out.iter().zip(expected).all(|(a, b): (&u8, u8)| a.abs_diff(b) <= 1), "{amount}: {out:?}");
        }
    }

    #[test]
    fn lists_pictures_once_per_wallpaper() {
        let f = Folder::new("ds");
        f.image("b.jpg", 9, 3);
        f.image("goi/contents/images/9x3.png", 9, 3);
        f.image("goi/contents/images/90x30.png", 90, 30);
        f.image("goi/contents/images_dark/90x30.png", 90, 30);
        f.image("goi/contents/screenshot.png", 9, 3);
        std::fs::write(f.0.join("c.txt"), "").unwrap();
        let names: Vec<_> = list(std::slice::from_ref(&f.0))
            .iter()
            .map(|p| p.strip_prefix(&f.0).unwrap().to_str().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["b.jpg", "goi/contents/images/90x30.png", "goi/contents/images_dark/90x30.png"]);
        assert!(list(&["/không/có".into()]).is_empty());
    }

    #[test]
    fn title_is_the_file_name_or_the_package_name() {
        assert_eq!(title(Path::new("/a/hình nền.jpg")), "hình nền");
        assert_eq!(title(Path::new("/usr/share/wallpapers/Nuoc/contents/images_dark/3840x2160.png")), "Nuoc (dark)");
        assert_eq!(title(Path::new("/usr/share/wallpapers/Nuoc/contents/images/3840x2160.png")), "Nuoc");
    }
}
