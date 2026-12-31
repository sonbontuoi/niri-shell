use crate::wallpaper;
use image::codecs::jpeg::JpegEncoder;
use std::{
    ffi::c_int,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
};

const QUALITY: u8 = 92;

pub struct Shelf {
    dir: PathBuf,
    size: (u32, u32),
}

impl Shelf {
    pub fn new(dir: PathBuf, size: (u32, u32)) -> Self {
        Self { dir, size }
    }

    pub fn load(&self, picture: &Path) -> Result<Vec<u8>, String> {
        let (width, height) = self.size;
        let kept = self.place(picture);
        if let Some(pixels) = kept.as_ref().and_then(|kept| wallpaper::load(kept, width, height).ok()) {
            return Ok(pixels);
        }
        let pixels = wallpaper::load(picture, width, height)?;
        if let Some(kept) = kept {
            let _ = self.keep(&kept, &pixels);
        }
        Ok(pixels)
    }

    pub fn tidy(&self, pictures: &[PathBuf]) {
        let shown: Vec<_> = pictures.iter().filter_map(|picture| self.place(picture)).collect();
        let kept = fs::read_dir(&self.dir).into_iter().flatten().flatten().map(|file| file.path());
        for file in kept.filter(|file| !shown.contains(file)) {
            let _ = fs::remove_file(file);
        }
    }

    fn place(&self, picture: &Path) -> Option<PathBuf> {
        let about = fs::metadata(picture).ok()?;
        let mut mark = DefaultHasher::new();
        (picture, about.len(), about.modified().ok()?, self.size).hash(&mut mark);
        Some(self.dir.join(format!("{:016x}.jpg", mark.finish())))
    }

    fn keep(&self, place: &Path, pixels: &[u8]) -> io::Result<()> {
        let colors: Vec<u8> = pixels.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
        let mut small = Vec::new();
        JpegEncoder::new_with_quality(&mut small, QUALITY)
            .encode(&colors, self.size.0, self.size.1, image::ExtendedColorType::Rgb8)
            .map_err(io::Error::other)?;
        fs::create_dir_all(&self.dir)?;
        let draft = place.with_extension("part");
        fs::write(&draft, small)?;
        fs::rename(draft, place)
    }
}

pub fn give_memory_back() {
    unsafe { malloc_trim(0) };
}

unsafe extern "C" {
    fn malloc_trim(pad: usize) -> c_int;
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};
    use std::{fs, time::SystemTime};

    const SIZE: (u32, u32) = (30, 20);
    const RED: [u8; 3] = [255, 0, 0];
    const BLUE: [u8; 3] = [0, 0, 255];

    struct Room(PathBuf);

    impl Room {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("niri-shell-ke-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn shelf(&self) -> Shelf {
            Shelf::new(self.0.join("nho"), SIZE)
        }

        fn paint(&self, name: &str, color: [u8; 3]) -> PathBuf {
            let path = self.0.join(name);
            RgbImage::from_pixel(90, 60, Rgb(color)).save(&path).unwrap();
            path
        }

        fn kept(&self) -> usize {
            fs::read_dir(self.0.join("nho")).map_or(0, |files| files.count())
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn is(pixels: &[u8], [r, g, b]: [u8; 3]) -> bool {
        let near = |a: u8, b: u8| a.abs_diff(b) < 6;
        pixels.len() == 30 * 20 * 4 && pixels.chunks(4).all(|p| near(p[0], b) && near(p[1], g) && near(p[2], r))
    }

    fn spoil(path: &Path, when: SystemTime) {
        let size = fs::metadata(path).unwrap().len() as usize;
        fs::write(path, vec![0; size]).unwrap();
        fs::File::options().write(true).open(path).unwrap().set_modified(when).unwrap();
    }

    #[test]
    fn the_second_look_does_not_open_the_big_picture() {
        let room = Room::new("hai");
        let picture = room.paint("a.png", RED);
        assert!(is(&room.shelf().load(&picture).unwrap(), RED));
        spoil(&picture, fs::metadata(&picture).unwrap().modified().unwrap());
        assert!(is(&room.shelf().load(&picture).unwrap(), RED));
    }

    #[test]
    fn a_changed_picture_is_opened_again() {
        let room = Room::new("doi");
        let picture = room.paint("a.png", RED);
        room.shelf().load(&picture).unwrap();
        fs::File::options()
            .write(true)
            .open(room.paint("a.png", BLUE))
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH)
            .unwrap();
        assert!(is(&room.shelf().load(&picture).unwrap(), BLUE));
    }

    #[test]
    fn a_broken_picture_is_an_error_and_is_not_kept() {
        let room = Room::new("hong");
        let picture = room.0.join("a.png");
        fs::write(&picture, "không phải ảnh").unwrap();
        assert!(room.shelf().load(&picture).is_err());
        assert_eq!(room.kept(), 0);
    }

    #[test]
    fn a_broken_kept_one_is_made_again() {
        let room = Room::new("lai");
        let picture = room.paint("a.png", RED);
        room.shelf().load(&picture).unwrap();
        for file in fs::read_dir(room.0.join("nho")).unwrap().flatten() {
            fs::write(file.path(), "hỏng").unwrap();
        }
        assert!(is(&room.shelf().load(&picture).unwrap(), RED));
    }

    #[test]
    fn tidying_drops_only_what_is_no_longer_shown() {
        let room = Room::new("don");
        let (stays, leaves) = (room.paint("a.png", RED), room.paint("b.png", BLUE));
        room.shelf().load(&stays).unwrap();
        room.shelf().load(&leaves).unwrap();
        assert_eq!(room.kept(), 2);
        room.shelf().tidy(std::slice::from_ref(&stays));
        assert_eq!(room.kept(), 1);
        spoil(&stays, fs::metadata(&stays).unwrap().modified().unwrap());
        assert!(is(&room.shelf().load(&stays).unwrap(), RED));
    }
}
