use super::{Fit, Shell};
use crate::wallpaper::{self, EMPTY};
use calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::{
    compositor::Region,
    reexports::client::protocol::{wl_output::WlOutput, wl_shm},
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, Layer, LayerSurface},
    },
    shm::slot::{Buffer, SlotPool},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const FADE: Duration = Duration::from_millis(450);
const FADE_FRAME: Duration = Duration::from_millis(16);

type Size = (u32, u32);

pub(super) struct Backdrop {
    pub layer: LayerSurface,
    pub output: WlOutput,
    pub logical: Size,
    pub scale: f32,
    fit: Fit,
}

impl Backdrop {
    fn size(&self) -> Size {
        let pixels = |side: u32| (side as f32 * self.scale).round() as u32;
        (pixels(self.logical.0), pixels(self.logical.1))
    }
}

pub(super) struct Scene {
    size: Size,
    wanted: Option<PathBuf>,
    still: Option<Still>,
    fade: Option<Fade>,
}

struct Still {
    pool: SlotPool,
    buffer: Buffer,
}

struct Fade {
    from: Vec<u8>,
    to: Vec<u8>,
    started: Instant,
    pool: SlotPool,
}

impl Fade {
    fn amount(&self) -> f32 {
        let t = (self.started.elapsed().as_secs_f32() / FADE.as_secs_f32()).min(1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

pub(super) struct Loaded {
    path: Option<PathBuf>,
    size: Size,
    pixels: Result<Vec<u8>, String>,
}

fn plain((width, height): Size) -> Vec<u8> {
    EMPTY.repeat((width * height) as usize)
}

impl Shell {
    pub(super) fn add_backdrop(&mut self, output: WlOutput) {
        let surface = self.compositor.create_surface(&self.qh);
        let fit = self.fit(&surface);
        if let Ok(nowhere) = Region::new(&self.compositor) {
            surface.set_input_region(Some(nowhere.wl_region()));
        }
        let name = Some("niri-shell-wallpaper");
        let layer = self.layers.create_layer_surface(&self.qh, surface, Layer::Background, name, Some(&output));
        layer.set_anchor(Anchor::all());
        layer.set_exclusive_zone(-1);
        layer.commit();
        self.backdrops.push(Backdrop { layer, output, logical: (0, 0), scale: 1.0, fit });
    }

    pub(super) fn fill_backdrops(&mut self) {
        let mut sizes: Vec<Size> = self.backdrops.iter().map(Backdrop::size).filter(|s| s.0 > 0 && s.1 > 0).collect();
        sizes.sort_unstable();
        sizes.dedup();
        self.scenes.retain(|s| sizes.contains(&s.size));
        for size in sizes {
            let index = self.scenes.iter().position(|s| s.size == size).unwrap_or_else(|| {
                self.scenes.push(Scene { size, wanted: None, still: None, fade: None });
                self.scenes.len() - 1
            });
            let scene = &mut self.scenes[index];
            if scene.wanted != self.config.wallpaper {
                scene.wanted = self.config.wallpaper.clone();
                self.load(size);
            }
            if let Some(still) = &self.scenes[index].still {
                self.put(size, &still.buffer);
            }
        }
    }

    fn load(&self, size: Size) {
        let (path, done) = (self.config.wallpaper.clone(), self.loaded.clone());
        std::thread::spawn(move || {
            let pixels = path.as_ref().map_or_else(|| Ok(plain(size)), |path| wallpaper::load(path, size.0, size.1));
            let _ = done.send(Loaded { path, size, pixels });
        });
    }

    pub(super) fn picture_ready(&mut self, loaded: Loaded) {
        let Some(index) = self.scenes.iter().position(|s| s.size == loaded.size && s.wanted == loaded.path) else {
            return;
        };
        let to = match loaded.pixels {
            Ok(pixels) => pixels,
            Err(error) => return eprintln!("{error}"),
        };
        if !self.motion {
            return self.settle(index, &to);
        }
        let Ok(pool) = SlotPool::new(to.len(), &self.shm) else { return self.settle(index, &to) };
        let idle = self.scenes.iter().all(|s| s.fade.is_none());
        let scene = &mut self.scenes[index];
        let from = match (scene.fade.take(), &mut scene.still) {
            (Some(fade), _) => {
                let mut now = vec![0; to.len()];
                wallpaper::blend(&fade.from, &fade.to, fade.amount(), &mut now);
                now
            }
            (None, Some(still)) => still.pool.raw_data_mut(&still.buffer.slot())[..to.len()].to_vec(),
            (None, None) => plain(loaded.size),
        };
        scene.fade = Some(Fade { from, to, started: Instant::now(), pool });
        if idle {
            let _ = self.handle.insert_source(Timer::immediate(), |_, _, shell: &mut Shell| shell.fade());
        }
    }

    fn fade(&mut self) -> TimeoutAction {
        for index in 0..self.scenes.len() {
            let Some(mut fade) = self.scenes[index].fade.take() else { continue };
            let amount = fade.amount();
            if amount >= 1.0 {
                self.settle(index, &fade.to);
                continue;
            }
            let size = self.scenes[index].size;
            if let Some((buffer, bytes)) = canvas(&mut fade.pool, size) {
                wallpaper::blend(&fade.from, &fade.to, amount, bytes);
                self.put(size, &buffer);
            }
            self.scenes[index].fade = Some(fade);
        }
        if self.scenes.iter().any(|s| s.fade.is_some()) {
            TimeoutAction::ToDuration(FADE_FRAME)
        } else {
            TimeoutAction::Drop
        }
    }

    fn settle(&mut self, index: usize, pixels: &[u8]) {
        let size = self.scenes[index].size;
        let Ok(mut pool) = SlotPool::new(pixels.len(), &self.shm) else { return };
        let Some((buffer, bytes)) = canvas(&mut pool, size) else { return };
        bytes[..pixels.len()].copy_from_slice(pixels);
        self.put(size, &buffer);
        self.scenes[index].still = Some(Still { pool, buffer });
    }

    fn put(&self, size: Size, buffer: &Buffer) {
        let _ = buffer.activate();
        for backdrop in self.backdrops.iter().filter(|b| b.size() == size) {
            let surface = backdrop.layer.wl_surface();
            backdrop.fit.viewport.set_destination(backdrop.logical.0 as i32, backdrop.logical.1 as i32);
            surface.attach(Some(buffer.wl_buffer()), 0, 0);
            surface.damage_buffer(0, 0, size.0 as i32, size.1 as i32);
            backdrop.layer.commit();
        }
    }
}

fn canvas(pool: &mut SlotPool, (width, height): Size) -> Option<(Buffer, &mut [u8])> {
    pool.create_buffer(width as i32, height as i32, width as i32 * 4, wl_shm::Format::Xrgb8888).ok()
}
