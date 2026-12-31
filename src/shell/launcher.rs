use super::{Shell, docks::Free, panels::Panel};
use crate::{
    clips::Clip,
    film, icons,
    launcher::{self, Launcher},
    sheet::Sheet,
    view::{BOTTOM, Hit, dock_height},
};
use serde_json::json;
use smithay_client_toolkit::{
    reexports::client::protocol::wl_surface::WlSurface,
    seat::keyboard::{KeyEvent, Keysym},
    shell::wlr_layer::Anchor,
};
use std::{
    collections::HashSet,
    process::{Command, Stdio},
    sync::Arc,
};
use tiny_skia::Pixmap;

const GAP: f32 = 4.0;

#[derive(Default)]
pub(super) struct Shelf {
    pub panel: Option<Panel<Launcher>>,
    pub icons: launcher::Icons,
    asked: HashSet<String>,
    side: u32,
}

pub(super) enum Fetched {
    Icon(String, u32, Option<Pixmap>),
    Text(String),
    Clips(Vec<Clip>),
    Look(String, Option<Pixmap>),
    Film(film::News),
}

impl Shell {
    pub(super) fn toggle_launcher(&mut self, here: Option<String>) {
        if self.launcher_is_open() {
            return self.close_launcher();
        }
        let Some(here) = here else { return };
        let Some((_, height)) = self.screen(&here) else { return };
        self.clear_stage();
        self.close_flaps();
        if let Some(panel) = self.shelf.panel.as_mut().filter(|panel| panel.output == here) {
            panel.sheet.reopen();
            self.open_catchers(Free::Docks);
            self.refresh_launcher();
            return self.dodge();
        }
        self.rescan();
        self.fetch_icons();
        let bar = if self.config.bar.on { self.config.bar.margin + self.config.bar.height } else { 0.0 };
        let below = dock_height(self.config.dock.icon) + BOTTOM + GAP;
        let sheet = Launcher::new(&self.apps.list, &self.shelf.icons, height as f32 - bar - below, self.motion);
        self.shelf.panel = self.open_panel(sheet, "niri-shell-apps", here, |shell, layer| {
            Self::with_keyboard(shell, layer);
            layer.set_anchor(Anchor::BOTTOM);
            layer.set_margin(0, 0, below as i32, 0);
        });
        if self.shelf.panel.is_some() {
            self.open_catchers(Free::Docks);
        }
        self.dodge();
    }

    pub(super) fn launcher_is_open(&self) -> bool {
        self.shelf.panel.as_ref().is_some_and(|panel| !panel.sheet.is_closing())
    }

    pub(super) fn close_launcher(&mut self) {
        if let Some(panel) = self.shelf.panel.as_mut().filter(|panel| !panel.sheet.is_closing()) {
            panel.sheet.close();
            self.catchers.clear();
            self.refresh_launcher();
            self.dodge();
        }
    }

    pub(super) fn refresh_launcher(&mut self) {
        if let Some(mut panel) = self.shelf.panel.take()
            && panel.refresh(self)
        {
            self.shelf.panel = Some(panel);
        }
    }

    pub(super) fn fetch_icons(&mut self) {
        let scale = self.docks.iter().map(|dock| dock.scale).fold(1.0, f32::max);
        let side = (launcher::SIDE * scale).round() as u32;
        if self.shelf.side != side {
            self.forget_icons();
            self.shelf.side = side;
        }
        let wanted = self.apps.list.iter().filter(|app| app.shown);
        let missing: Vec<(String, String)> = wanted
            .filter(|app| self.shelf.asked.insert(app.id.clone()))
            .map(|app| (app.id.clone(), app.icon.clone()))
            .collect();
        if missing.is_empty() {
            return;
        }
        let (roots, theme, fetched) = (self.icon_roots.clone(), self.icon_theme.clone(), self.fetched.clone());
        std::thread::spawn(move || {
            for (id, icon) in missing {
                let picture = icons::find(&roots, &theme, &icon, side).and_then(|path| icons::load(&path, side));
                if fetched.send(Fetched::Icon(id, side, picture)).is_err() {
                    return;
                }
            }
        });
    }

    pub(super) fn forget_icons(&mut self) {
        self.shelf.icons.clear();
        self.shelf.asked.clear();
    }

    pub(super) fn fetched(&mut self, fetched: Fetched) {
        match fetched {
            Fetched::Icon(id, side, picture) => self.icon_fetched(id, side, picture),
            Fetched::Text(text) => self.text_pasted(&text),
            Fetched::Clips(list) => self.open_clips(list),
            Fetched::Look(id, picture) => self.look_fetched(&id, picture),
            Fetched::Film(news) => self.film_news(news),
        }
    }

    fn icon_fetched(&mut self, id: String, side: u32, picture: Option<Pixmap>) {
        let Some(picture) = picture.filter(|_| side == self.shelf.side) else { return };
        let picture = Arc::new(picture);
        if let Some(panel) = &mut self.shelf.panel {
            panel.sheet.learn(&id, &picture);
        }
        self.shelf.icons.insert(id, picture);
        self.refresh_launcher();
    }

    fn copy(&self, of: impl Fn(&Launcher) -> Option<&str>) -> bool {
        let Some(text) = self.shelf.panel.as_ref().and_then(|panel| of(&panel.sheet)).map(str::to_owned) else {
            return false;
        };
        std::thread::spawn(move || {
            let mut copying = Command::new("wl-copy");
            let quiet = copying.args(["--", &text]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            if let Err(error) = quiet.status() {
                eprintln!("wl-copy: {error}");
            }
        });
        true
    }

    fn start_chosen(&mut self) {
        if self.copy(Launcher::answer) {
            return self.close_launcher();
        }
        let chosen = self.shelf.panel.as_ref().and_then(|panel| panel.sheet.chosen());
        let Some(app) = chosen.and_then(|id| self.apps.resolve(id)) else { return };
        self.socket.act("Spawn", json!({ "command": app.argv }));
        self.socket.act("CloseOverview", json!({}));
        self.close_launcher();
    }

    pub(super) fn launcher_key(&mut self, event: &KeyEvent) -> bool {
        let Some(panel) = self.shelf.panel.as_mut().filter(|panel| !panel.sheet.is_closing()) else { return false };
        let sheet = &mut panel.sheet;
        match event.keysym {
            Keysym::c | Keysym::C if self.ctrl => {
                self.copy(Launcher::to_copy);
            }
            Keysym::x | Keysym::X if self.ctrl => {
                if self.copy(Launcher::to_copy)
                    && let Some(panel) = &mut self.shelf.panel
                {
                    panel.sheet.wipe();
                }
            }
            Keysym::v | Keysym::V if self.ctrl => self.paste(),
            Keysym::Escape if !sheet.wipe() => self.close_launcher(),
            Keysym::Escape => {}
            Keysym::Return | Keysym::KP_Enter => self.start_chosen(),
            Keysym::Left | Keysym::ISO_Left_Tab => sheet.turn(-1, 0),
            Keysym::Right | Keysym::Tab => sheet.turn(1, 0),
            Keysym::Up => sheet.turn(0, -1),
            Keysym::Down => sheet.turn(0, 1),
            Keysym::Page_Up => sheet.page(false),
            Keysym::Page_Down => sheet.page(true),
            key => sheet.press(key, self.ctrl, event.utf8.as_deref().unwrap_or_default()),
        }
        self.refresh_launcher();
        true
    }

    pub(super) fn is_launcher(&self, surface: &WlSurface) -> bool {
        self.shelf.panel.as_ref().is_some_and(|panel| panel.is(surface))
    }

    pub(super) fn launcher_pointed(&mut self, x: f32, y: f32) {
        if let Some(panel) = &mut self.shelf.panel {
            panel.sheet.point(x, y);
            self.refresh_launcher();
        }
    }

    pub(super) fn launcher_clicked(&mut self, x: f32, y: f32) {
        if self.launcher_is_open() && self.shelf.panel.as_mut().is_some_and(|panel| panel.sheet.point(x, y)) {
            self.start_chosen();
        }
    }

    pub(super) fn launcher_scrolled(&mut self, distance: f64) {
        if let Some(panel) = &mut self.shelf.panel {
            panel.sheet.wheel(distance as f32);
            self.refresh_launcher();
        }
    }

    pub(super) fn is_apps_button(&self, surface: &WlSurface, x: f32, y: f32) -> bool {
        self.dock_of(surface).is_some_and(|index| {
            let view = &self.docks[index].view;
            matches!(view.hit(x, y), Hit::Icon(icon) if view.slots[icon].item.id == launcher::BUTTON)
        })
    }
}
