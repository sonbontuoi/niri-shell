use super::Shell;
use crate::{
    bar::{Hit, Piece},
    flap::tray::TrayFlap,
    line::Line,
    minimize,
    status::News,
    tray::{Guest, Menu, Order, Press, bus, look::Shelf},
};
use calloop::timer::{TimeoutAction, Timer};
use serde_json::json;
use std::{io, time::Duration};

const SETTLE: Duration = Duration::from_millis(180);
const NOTCH: i32 = 120;

#[derive(Default)]
pub(super) struct Reception {
    line: Line<Order>,
    dressed: Option<(bool, String)>,
    wanted: Option<(String, String)>,
}

impl Shell {
    pub(super) fn host_tray(&mut self, tell: impl Fn(News) -> bool + Send + 'static) -> io::Result<()> {
        self.follow_tray();
        let line = self.status.tray.line.clone();
        let shelf = Shelf { roots: self.icon_roots.clone(), theme: self.icon_theme.clone() };
        std::thread::Builder::new().name("tray".into()).spawn(move || bus::listen(&line, shelf, &tell)).map(drop)
    }

    pub(super) fn follow_tray(&mut self) {
        let look = (self.config.bar.on && self.config.bar.tray, self.icon_theme.clone());
        if self.status.tray.dressed.as_ref() != Some(&look) {
            self.status.tray.dressed = Some(look.clone());
            self.ask_tray(Order::Dress { shown: look.0, theme: look.1 });
        }
    }

    pub(super) fn ask_tray(&self, order: Order) {
        self.status.tray.line.send(order);
    }

    fn guest_open(&self) -> Option<&str> {
        self.flaps.iter().filter(|panel| !panel.sheet.is_closing()).find_map(|panel| panel.sheet.guest())
    }

    pub(super) fn leave_guest(&mut self) {
        if let Some(key) = self.guest_open() {
            self.ask_tray(Order::Closed(key.to_owned()));
        }
    }

    pub(super) fn miss_guest(&mut self) {
        let here = |key: &str| self.status.facts.tray.iter().any(|guest| guest.key == key);
        if self.guest_open().is_some_and(|key| !here(key)) {
            self.close_flaps();
        }
    }

    pub(super) fn guest_clicked(&mut self, bar: usize, guest: usize, press: Press) {
        let Some(Guest { key, only_menu, .. }) = self.bars[bar].sheet.guest(guest).cloned() else { return };
        let was_open = self.guest_open() == Some(key.as_str());
        self.clear_stage();
        self.close_flaps();
        if was_open {
            return;
        }
        self.status.tray.wanted = Some((self.bars[bar].output.clone(), key.clone()));
        let order = if only_menu && press == Press::Main { Order::Menu(key, 0) } else { Order::Press(key, press) };
        self.ask_tray(order);
    }

    pub(super) fn guest_asked(&mut self, bar: usize, x: f32, y: f32) {
        let Some(Hit::Guest(guest)) = self.bars[bar].sheet.hit(x, y) else { return self.close_flaps() };
        let Some(guest) = self.bars[bar].sheet.guest(guest).cloned() else { return };
        let was_open = self.guest_open() == Some(guest.key.as_str());
        self.clear_stage();
        self.close_flaps();
        if !was_open && guest.menu.is_some() {
            self.status.tray.wanted = Some((self.bars[bar].output.clone(), guest.key.clone()));
            self.ask_tray(Order::Menu(guest.key, 0));
        }
    }

    pub(super) fn guest_poked(&mut self, bar: usize, x: f32, y: f32) {
        if let Some(Hit::Guest(guest)) = self.bars[bar].sheet.hit(x, y) {
            self.guest_clicked(bar, guest, Press::Second);
        }
    }

    pub(super) fn guest_turned(&self, bar: usize, guest: usize, down: bool) {
        if let Some(guest) = self.bars[bar].sheet.guest(guest) {
            self.ask_tray(Order::Turn(guest.key.clone(), if down { -NOTCH } else { NOTCH }));
        }
    }

    pub(super) fn guest_menu(&mut self, menu: Menu) {
        let wanted = self.status.tray.wanted.take_if(|(_, key)| *key == menu.key);
        let bar = wanted.and_then(|(output, _)| self.bars.iter().position(|bar| bar.output == output));
        self.status.facts.menu = Some(menu.clone());
        let Some(bar) = bar.filter(|_| !menu.entries.is_empty()) else { return };
        if self.bring_back(|panel| panel.sheet.guest() == Some(menu.key.as_str())) {
            return;
        }
        let sheet = &self.bars[bar].sheet;
        let middle = sheet.guest_middle(&menu.key).unwrap_or_else(|| sheet.middle(Piece::Tray));
        let flap = Box::new(TrayFlap::new(menu, &self.painter, self.motion));
        self.hang_flap(bar, flap, middle);
    }

    pub(super) fn guest_called(&mut self, key: String, pid: Option<u32>) {
        self.status.tray.wanted = None;
        let later = Timer::from_duration(SETTLE);
        let shown = self.handle.insert_source(later, move |_, (), shell: &mut Self| {
            shell.show_guest(&key, pid);
            TimeoutAction::Drop
        });
        if let Err(error) = shown {
            eprintln!("could not start a timer: {error}");
        }
    }

    fn show_guest(&self, key: &str, pid: Option<u32>) {
        let guest = self.status.facts.tray.iter().find(|guest| guest.key == key);
        let called =
            |id: &str| guest.is_some_and(|g| [&g.name, &g.title].iter().any(|name| name.eq_ignore_ascii_case(id)));
        let windows = &self.niri.windows;
        let by_pid = windows.iter().filter(|w| pid.is_some() && w.pid == pid).max_by_key(|w| w.focus_timestamp);
        let by_name =
            || windows.iter().filter(|w| w.app_id.as_deref().is_some_and(called)).max_by_key(|w| w.focus_timestamp);
        let Some(window) = by_pid.or_else(by_name).filter(|window| !window.is_focused) else { return };
        for (name, fields) in minimize::show(&self.niri, Some(window.id)) {
            self.socket.act(name, fields);
        }
        self.socket.act("CloseOverview", json!({}));
    }
}
