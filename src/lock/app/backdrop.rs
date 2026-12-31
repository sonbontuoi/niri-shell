use crate::{anim::Spring, wallpaper};
use image::RgbaImage;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
};

pub(super) struct Backdrop {
    pub width: i32,
    pub height: i32,
    waiting: Option<Receiver<Vec<u8>>>,
    pixels: Vec<u8>,
    dark: Vec<u8>,
    light: Spring,
    last: Option<f32>,
}

impl Backdrop {
    pub fn new((w, h): (u32, u32), path: Option<PathBuf>, ask: bool) -> Self {
        let ratio = 320.0 / w.max(h) as f32;
        let (width, height) = if ask {
            (1, 1)
        } else {
            (((w as f32 * ratio).round() as u32).max(1), ((h as f32 * ratio).round() as u32).max(1))
        };
        let mut waiting = None;
        if let Some(path) = path.filter(|_| !ask) {
            let (tx, rx) = mpsc::channel();
            waiting = Some(rx);
            let _ = std::thread::Builder::new().spawn(move || {
                if let Ok(pixels) = wallpaper::load(&path, width, height)
                    && let Some(image) = RgbaImage::from_raw(width, height, pixels)
                {
                    let mut blurred = image::imageops::blur(&image, 5.0);
                    for (x, y, pixel) in blurred.enumerate_pixels_mut() {
                        let edge = (x as f32 / width as f32 - 0.5).hypot(y as f32 / height as f32 - 0.38);
                        for (part, base) in pixel.0[..3].iter_mut().zip([16.0, 10.0, 7.0]) {
                            *part = (base + f32::from(*part) * (0.56 - edge * 0.36)) as u8;
                        }
                        pixel.0[3] = 255;
                    }
                    let _ = tx.send(blurred.into_raw());
                }
            });
        }
        let (dark, pixels) = if ask {
            (vec![0; 4], vec![19, 12, 9, 152])
        } else {
            let dark = [17, 11, 8, 255].repeat((width * height) as usize);
            let mut gradient = dark.clone();
            for (i, pixel) in gradient.chunks_exact_mut(4).enumerate() {
                let x = (i as u32 % width) as f32 / width as f32;
                let y = (i as u32 / width) as f32 / height as f32;
                let t = (1.0 - (x - 0.38).hypot(y - 0.14)).max(0.0);
                pixel.copy_from_slice(&[
                    (38.0 + 78.0 * t) as u8,
                    (22.0 + 55.0 * t) as u8,
                    (18.0 + 29.0 * t) as u8,
                    255,
                ]);
            }
            (dark, gradient)
        };
        Self {
            width: width as i32,
            height: height as i32,
            waiting,
            pixels,
            dark,
            light: Spring::new(1.0, 14.0),
            last: None,
        }
    }

    pub fn step(&mut self, dt: f32, motion: bool) -> bool {
        if let Some(reply) = self.waiting.as_ref().map(Receiver::try_recv) {
            match reply {
                Ok(pixels) => {
                    self.waiting = None;
                    self.dark = std::mem::replace(&mut self.pixels, pixels);
                    self.last = None;
                    self.light = Spring::new(0.0, 14.0);
                    self.light.to(1.0);
                }
                Err(TryRecvError::Disconnected) => self.waiting = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if !motion {
            self.light.snap();
        }
        self.light.step(dt) || self.waiting.is_some()
    }

    pub fn changed(&mut self, shown: f32) -> bool {
        let amount = self.light.value * shown;
        self.last.replace(amount) != Some(amount)
    }

    pub fn paint(&self, bytes: &mut [u8]) {
        wallpaper::blend(&self.dark, &self.pixels, self.last.unwrap_or_default(), bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_wallpaper_replaces_the_fallback_without_motion() {
        let mut background = Backdrop::new((1280, 720), None, false);
        assert!(background.changed(1.0));
        let (send, recv) = mpsc::channel();
        background.waiting = Some(recv);
        send.send([9, 8, 7, 255].repeat(background.dark.len() / 4)).unwrap();
        assert!(!background.step(0.0, false));
        assert!(background.changed(1.0));
        let mut pixels = vec![0; background.pixels.len()];
        background.paint(&mut pixels);
        assert_eq!(&pixels[..4], &[9, 8, 7, 255]);
    }

    #[test]
    fn lock_frames_are_always_opaque_but_dialog_can_fade_to_clear() {
        for ask in [false, true] {
            let mut bg = Backdrop::new((1920, 1080), None, ask);
            for amount in [0.0, 0.4, 1.0] {
                bg.changed(amount);
                let mut bytes = vec![0; bg.pixels.len()];
                bg.paint(&mut bytes);
                assert!(bytes.chunks_exact(4).all(|pixel| (pixel[3] == 255) != ask));
                if ask && amount == 0.0 {
                    assert!(bytes.iter().all(|b| *b == 0));
                }
            }
        }
    }
}
