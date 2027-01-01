use super::{
    Result, Shell,
    flaps::Next,
    panels::{Moment, Panel},
    tray::Reception,
};
use crate::{
    bar::{Bar, Hit, Piece, Space, clock_text},
    notify::Why,
    osd::{Gauge, Level},
    sheet::Sheet,
    status::{
        self, Facts, News,
        chores::{self, Chore, Lane},
        limits::Order,
    },
    system::{
        self,
        brightness::{self, Light},
    },
    tray::Press,
    volume,
};
use calloop::{
    Interest, LoopHandle, Mode, PostAction,
    channel::{Event, channel},
    generic::Generic,
};
use rustix::time::{
    Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec, timerfd_create, timerfd_settime,
};
use serde_json::json;
use smithay_client_toolkit::{
    reexports::client::protocol::wl_surface::WlSurface,
    shell::wlr_layer::{Anchor, Layer},
};
use std::sync::mpsc::Sender;

const MINUTE: i64 = 60;
const NOTCH: f64 = 14.0;
const NAME: &str = "niri-shell-bar";

#[derive(Default)]
pub(super) struct Status {
    pub facts: Facts,
    clock: String,
    scrolled: f64,
    ask: Option<Sender<Order>>,
    chores: Option<[Sender<Chore>; 3]>,
    pub next: Option<Next>,
    pub tray: Reception,
}

impl Status {
    pub fn notch(&mut self, distance: f64) -> Option<bool> {
        self.scrolled += distance;
        let turned = self.scrolled.abs() >= NOTCH;
        turned.then(|| std::mem::take(&mut self.scrolled) > 0.0)
    }
}

impl Shell {
    pub(super) fn watch_status(&mut self, handle: &LoopHandle<'static, Self>) -> Result<()> {
        let (told, news) = channel();
        handle.insert_source(news, |event, (), shell: &mut Self| {
            if let Event::Msg(news) = event {
                let shone = matches!(news, News::Light(_));
                shell.heard(news);
                if shone {
                    brightness::write_notice(&shell.status.facts.lights);
                }
            }
        })?;
        let tell = move |news| told.send(news).is_ok();
        status::watch(tell.clone());
        self.hear_notes(tell.clone())?;
        self.host_tray(tell.clone())?;
        self.status.chores = Some(chores::start(tell.clone())?);
        self.give(Lane::Light, Chore::Look);

        let (ask, orders) = std::sync::mpsc::channel();
        std::thread::Builder::new().name("limits".into()).spawn(move || status::limits::listen(&orders, tell))?;
        self.status.ask = Some(ask);
        self.follow_accounts();

        self.read_clock();
        let clock = timerfd_create(TimerfdClockId::Realtime, TimerfdFlags::NONBLOCK | TimerfdFlags::CLOEXEC)?;
        let wind = |clock: &rustix::fd::OwnedFd| {
            let next = (chrono::Local::now().timestamp() / MINUTE + 1) * MINUTE;
            let every = Timespec { tv_sec: MINUTE, tv_nsec: 0 };
            let spec = Itimerspec { it_interval: every, it_value: Timespec { tv_sec: next, tv_nsec: 0 } };
            timerfd_settime(clock, TimerfdTimerFlags::ABSTIME | TimerfdTimerFlags::CANCEL_ON_SET, &spec)
        };
        wind(&clock)?;
        handle.insert_source(Generic::new(clock, Interest::READ, Mode::Level), move |_, clock, shell: &mut Self| {
            if rustix::io::read(&**clock, &mut [0; 8]).is_err() {
                wind(clock)?;
            }
            shell.tell_clock();
            shell.tell_flaps();
            shell.follow_night();
            Ok(PostAction::Continue)
        })?;
        Ok(())
    }

    fn read_clock(&mut self) {
        let (now, twelve) = (chrono::Local::now(), self.config.bar.twelve);
        self.status.clock = clock_text(&now.naive_local(), twelve);
        self.status.facts.world = self.config.world.places(now.fixed_offset(), twelve);
    }

    pub(super) fn tell_clock(&mut self) {
        self.read_clock();
        self.tell_bars(|bar, status| {
            bar.set_clock(status.clock.clone());
            bar.set_world(&status.facts.world);
        });
    }

    fn heard(&mut self, news: News) {
        match news {
            News::Note(note) => self.noted(*note),
            News::NoteClosed(id) => self.drop_note(id, Why::Asked),
            News::Called { key, pid } => self.guest_called(key, pid),
            News::Menu(menu) => self.guest_menu(menu),
            News::Keys(percent) => return self.show_gauge(Gauge::keys(percent)),
            news => self.status.facts.hear(news),
        }
        self.miss_guest();
        self.tell_facts();
        self.follow_idle();
    }

    pub(super) fn tell_facts(&mut self) {
        self.status.facts.quiet = self.config.notices.quiet;
        self.tell_bars(|bar, status| bar.tell(&status.facts));
        self.tell_flaps();
    }

    pub(super) fn bar_level(&mut self, level: Level) {
        self.heard(News::Level(level));
    }

    pub(super) fn shine(&mut self, step: i32) {
        let here = self.here();
        let lights = &self.status.facts.lights;
        let light = lights.iter().find(|light| Some(&light.output) == here.as_ref()).or_else(|| lights.first());
        let Some(light) = light.map(|light| light.stepped(step)) else {
            return self.give(Lane::Light, Chore::Look);
        };
        self.show_gauge(Gauge::light(light.percent));
        self.heard(News::Light(light.clone()));
        self.give(Lane::Light, Chore::Light(light));
    }

    pub(super) fn shone(&mut self, output: &str, percent: u32) {
        if let Some(light) = self.status.facts.lights.iter().find(|light| light.output == output) {
            self.heard(News::Light(Light { percent, ..light.clone() }));
        }
    }

    pub(super) fn follow_accounts(&mut self) {
        let accounts = if self.config.bar.on { self.config.bar.accounts.clone() } else { Vec::new() };
        if self.status.facts.follow(&accounts) {
            self.order(Order::Accounts(accounts));
            self.tell_facts();
        }
    }

    pub(super) fn order(&self, order: Order) {
        if let Some(ask) = &self.status.ask {
            let _ = ask.send(order);
        }
    }

    pub(super) fn give(&self, lane: Lane, chore: Chore) {
        if let Some(lanes) = &self.status.chores {
            let _ = lanes[lane as usize].send(chore);
        }
    }

    fn tell_bars(&mut self, change: impl Fn(&mut Bar, &Status)) {
        for panel in &mut self.bars {
            change(&mut panel.sheet, &self.status);
        }
        self.refresh_bars();
    }

    fn refresh_bars(&mut self) {
        let mut bars = std::mem::take(&mut self.bars);
        bars.retain_mut(|panel| panel.sheet.at_rest() || panel.refresh(self));
        self.bars = bars;
    }

    pub(super) fn bar_moment(&mut self, surface: &WlSurface, moment: Moment) -> bool {
        let bars = std::mem::take(&mut self.bars);
        let (bars, ours) = self.meet_all(bars, surface, moment);
        self.bars = bars;
        ours
    }

    pub(super) fn follow_bars(&mut self) {
        let names: Vec<String> = self.docks.iter().map(|dock| dock.name.clone()).collect();
        for name in names {
            let on = self.config.bar.on && self.is_host(self.config.bar.only_main, &name);
            let here = self.bars.iter_mut().find(|panel| panel.output == name);
            match (here, on) {
                (Some(panel), true) => {
                    panel.sheet.set_style(&self.config.bar);
                    panel.sheet.tell(&self.status.facts);
                    let (_, height) = panel.sheet.size();
                    panel.layer.set_size(0, height as u32);
                }
                (Some(panel), false) => panel.sheet.close(),
                (None, true) => self.add_bar(name),
                (None, false) => {}
            }
        }
        self.sync_bars();
    }

    fn add_bar(&mut self, name: String) {
        let mut bar = Bar::new(0.0, self.motion, &self.config.bar);
        bar.set_clock(self.status.clock.clone());
        bar.tell(&self.status.facts);
        let height = bar.size().1 as u32;
        let panel = self.open_panel(bar, NAME, name, |_, layer| {
            layer.set_layer(Layer::Top);
            layer.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
            layer.set_size(0, height);
        });
        self.bars.extend(panel);
    }

    pub(super) fn sync_bars(&mut self) {
        for Panel { sheet, output, .. } in &mut self.bars {
            let ours = self.niri.workspaces.iter().filter(|w| w.output.as_ref() == Some(output));
            let used = |id| self.niri.windows.iter().any(|w| w.workspace_id == Some(id));
            let mut spaces: Vec<_> =
                ours.map(|w| (w.idx, Space { id: w.id, active: w.is_active, used: used(w.id) })).collect();
            spaces.sort_by_key(|(place, _)| *place);
            let spaces: Vec<Space> = spaces.into_iter().map(|(_, space)| space).collect();
            sheet.set_spaces(&spaces);
        }
        self.refresh_bars();
    }

    pub(super) fn bar_of(&self, surface: &WlSurface) -> Option<usize> {
        self.bars.iter().position(|panel| panel.is(surface))
    }

    pub(super) fn bar_pointed(&mut self, index: usize, at: Option<(f32, f32)>) {
        if at.is_none() {
            self.status.scrolled = 0.0;
        }
        self.bars[index].sheet.point(at);
        if at.is_none() {
            self.bars[index].sheet.press(None);
            self.bars[index].sheet.press_guest(None);
        }
        self.refresh_bars();
    }

    pub(super) fn bar_pressed(&mut self, index: usize, x: f32, y: f32) {
        let hit = self.bars[index].sheet.hit(x, y);
        if !matches!(hit, Some(Hit::Piece(_) | Hit::Guest(_))) {
            self.close_flaps();
        }
        match hit {
            Some(Hit::Space(id)) if self.is_here(id) => self.socket.act("ToggleOverview", json!({})),
            Some(Hit::Space(id)) => self.go_to(id),
            Some(Hit::Piece(piece)) => self.bars[index].sheet.press(Some(piece)),
            Some(Hit::Guest(guest)) => self.bars[index].sheet.press_guest(Some(guest)),
            None => {}
        }
        self.refresh_bars();
    }

    pub(super) fn bar_released(&mut self, index: usize, x: f32, y: f32) {
        let bar = &mut self.bars[index].sheet;
        bar.press(None);
        bar.press_guest(None);
        match bar.hit(x, y) {
            Some(Hit::Guest(guest)) => self.guest_clicked(index, guest, Press::Main),
            Some(Hit::Piece(Piece::Typing)) => {
                self.close_flaps();
                self.give(Lane::System, Chore::Order(system::words(&["fcitx5-remote", "-t"])));
            }
            Some(Hit::Piece(Piece::Film)) => self.stop_filming(),
            Some(Hit::Piece(piece)) => self.toggle_flap(index, piece),
            _ => {}
        }
        self.refresh_bars();
    }

    pub(super) fn bar_scrolled(&mut self, index: usize, (x, y): (f32, f32), distance: f64) {
        let Some(down) = self.status.notch(distance) else { return };
        if let Some(Hit::Guest(guest)) = self.bars[index].sheet.hit(x, y) {
            return self.guest_turned(index, guest, down);
        }
        match self.bars[index].sheet.hit(x, y) {
            Some(Hit::Space(_)) => {
                let dots = self.bars[index].sheet.dots();
                let active = |id: &u64| self.niri.workspaces.iter().any(|w| w.id == *id && w.is_active);
                let Some(place) = dots.iter().position(|(id, _)| active(id)) else { return };
                let next = if down { place + 1 } else { place.wrapping_sub(1) };
                if let Some((id, _)) = dots.get(next) {
                    self.go_to(*id);
                }
            }
            Some(Hit::Piece(Piece::Status)) => {
                let key = if down { volume::Key::Down } else { volume::Key::Up };
                std::thread::spawn(move || volume::press(key));
            }
            _ => {}
        }
    }

    fn is_here(&self, id: u64) -> bool {
        self.niri.workspaces.iter().any(|w| w.id == id && w.is_active)
    }

    fn go_to(&self, id: u64) {
        self.socket.act("FocusWorkspace", json!({ "reference": { "Id": id } }));
    }
}
