use super::{Shell, docks::Free, launcher::Fetched, panels::Panel};
use crate::{
    clips::{
        self, Clip,
        sheet::{Clips, Wish},
    },
    sheet::Sheet,
    system,
};
use smithay_client_toolkit::{
    reexports::client::protocol::wl_surface::WlSurface,
    seat::keyboard::{KeyEvent, Keysym},
};
use std::{io, sync::Arc, thread};

const PAGE: isize = 6;

#[derive(Default)]
pub(super) struct ClipShelf {
    pub panel: Option<Panel<Clips>>,
    asked: bool,
}

fn aside(job: impl FnOnce() -> io::Result<()> + Send + 'static) {
    thread::spawn(move || {
        if let Err(error) = job() {
            eprintln!("cliphist: {error}");
        }
    });
}

impl Shell {
    pub(super) fn toggle_clips(&mut self) {
        if self.clips_are_open() || self.clips.asked {
            self.clips.asked = false;
            return self.close_clips();
        }
        let here = self.here();
        if self.clips.panel.as_ref().is_some_and(|panel| Some(&panel.output) == here.as_ref()) {
            self.clear_stage();
            self.close_flaps();
            if let Some(panel) = &mut self.clips.panel {
                panel.sheet.reopen();
            }
            self.open_catchers(Free::Nothing);
            return self.refresh_clips();
        }
        self.clips.asked = true;
        let fetched = self.fetched.clone();
        thread::spawn(move || fetched.send(Fetched::Clips(clips::list())));
    }

    pub(super) fn open_clips(&mut self, list: Vec<Clip>) {
        if !std::mem::take(&mut self.clips.asked) {
            return;
        }
        let Some(here) = self.here() else { return };
        let Some((_, height)) = self.screen(&here) else { return };
        self.clear_stage();
        self.close_flaps();
        let bar = if self.config.bar.on { self.config.bar.margin + self.config.bar.height } else { 0.0 };
        let sheet = Clips::new(list, height as f32 - bar * 2.0, self.motion);
        self.clips.panel = self.open_panel(sheet, "niri-shell-clipboard", here, Self::with_keyboard);
        if self.clips.panel.is_some() {
            self.open_catchers(Free::Nothing);
        }
    }

    pub(super) fn clips_are_open(&self) -> bool {
        self.clips.panel.as_ref().is_some_and(|panel| !panel.sheet.is_closing())
    }

    pub(super) fn close_clips(&mut self) {
        if let Some(panel) = self.clips.panel.as_mut().filter(|panel| !panel.sheet.is_closing()) {
            panel.sheet.close();
            self.catchers.clear();
            self.refresh_clips();
        }
    }

    pub(super) fn refresh_clips(&mut self) {
        if let Some(mut panel) = self.clips.panel.take()
            && panel.refresh(self)
        {
            self.clips.panel = Some(panel);
        }
        self.fetch_looks();
    }

    pub(super) fn fetch_looks(&mut self) {
        let Some(panel) = &mut self.clips.panel else { return };
        let missing = panel.sheet.missing();
        if missing.is_empty() {
            return;
        }
        let fetched = self.fetched.clone();
        thread::spawn(move || {
            for (id, room) in missing {
                let picture = clips::look(&id, room);
                if fetched.send(Fetched::Look(id, picture)).is_err() {
                    return;
                }
            }
        });
    }

    pub(super) fn look_fetched(&mut self, id: &str, picture: Option<tiny_skia::Pixmap>) {
        if let Some(panel) = &mut self.clips.panel {
            panel.sheet.learn(id, picture.map(Arc::new));
            self.refresh_clips();
        }
    }

    fn grant(&mut self, wish: Wish) {
        match wish {
            Wish::Copy(id) => {
                aside(move || clips::copy(&id));
                self.close_clips();
            }
            Wish::Forget(id) => aside(move || clips::forget(&id)),
            Wish::ForgetAll => aside(clips::forget_all),
        }
    }

    pub(super) fn clips_key(&mut self, event: &KeyEvent) -> bool {
        let Some(panel) = self.clips.panel.as_mut().filter(|panel| !panel.sheet.is_closing()) else { return false };
        let sheet = &mut panel.sheet;
        let mut wish = None;
        match event.keysym {
            Keysym::Escape if !sheet.wipe() => self.close_clips(),
            Keysym::Escape => {}
            Keysym::Return | Keysym::KP_Enter => wish = sheet.chosen().map(str::to_owned).map(Wish::Copy),
            Keysym::Delete => wish = sheet.remove_chosen().map(Wish::Forget),
            Keysym::Up | Keysym::ISO_Left_Tab => sheet.turn(-1),
            Keysym::Down | Keysym::Tab => sheet.turn(1),
            Keysym::Page_Up => sheet.turn(-PAGE),
            Keysym::Page_Down => sheet.turn(PAGE),
            Keysym::v | Keysym::V if self.ctrl => self.paste(),
            key => sheet.press(key, self.ctrl, event.utf8.as_deref().unwrap_or_default()),
        }
        wish.into_iter().for_each(|wish| self.grant(wish));
        self.refresh_clips();
        true
    }

    pub(super) fn paste(&self) {
        let fetched = self.fetched.clone();
        thread::spawn(move || {
            let text = system::ask(&["wl-paste", "-n", "-t", "text"]).unwrap_or_default();
            fetched.send(Fetched::Text(text.lines().next().unwrap_or_default().to_owned()))
        });
    }

    pub(super) fn text_pasted(&mut self, text: &str) {
        if let Some(panel) = self.shelf.panel.as_mut().filter(|panel| !panel.sheet.is_closing()) {
            panel.sheet.write(text);
            self.refresh_launcher();
        }
        if let Some(panel) = self.clips.panel.as_mut().filter(|panel| !panel.sheet.is_closing()) {
            panel.sheet.write(text);
            self.refresh_clips();
        }
    }

    pub(super) fn is_clips(&self, surface: &WlSurface) -> bool {
        self.clips.panel.as_ref().is_some_and(|panel| panel.is(surface))
    }

    pub(super) fn clips_pointed(&mut self, at: Option<(f32, f32)>) {
        if let Some(panel) = &mut self.clips.panel {
            panel.sheet.point(at);
            self.refresh_clips();
        }
    }

    pub(super) fn clips_clicked(&mut self, x: f32, y: f32) {
        let Some(panel) = self.clips.panel.as_mut().filter(|panel| !panel.sheet.is_closing()) else { return };
        if let Some(wish) = panel.sheet.click(x, y) {
            self.grant(wish);
        }
        self.refresh_clips();
    }

    pub(super) fn clips_scrolled(&mut self, distance: f64) {
        if let Some(panel) = &mut self.clips.panel {
            panel.sheet.wheel(distance as f32);
            self.refresh_clips();
        }
    }
}
