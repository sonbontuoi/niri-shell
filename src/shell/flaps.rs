use super::{
    Shell,
    docks::Free,
    panels::{Moment, Panel},
};
use crate::{
    bar::Piece,
    flap::{self, Deed, Flap, calendar::CalendarFlap, control::ControlFlap, limits::LimitsFlap, world::WorldFlap},
    lock::guard,
    notify::card::Part,
    sheet::Sheet,
    status::{
        chores::{Chore, Lane},
        limits,
    },
    system::{Words, beside, words},
    tray::Order,
};
use serde_json::json;
use smithay_client_toolkit::{
    reexports::client::protocol::wl_surface::WlSurface,
    shell::wlr_layer::{Anchor, LayerSurface},
};

const BELOW_BAR: f32 = 8.0;

pub(super) type AnyFlap = Box<dyn Flap>;

pub(super) enum Next {
    Run(Words),
    Order(Words),
    Lock,
}

impl Next {
    fn run(words: &[&str]) -> Self {
        let rest = words[1..].iter().filter(|word| !word.is_empty()).map(|word| (*word).to_owned());
        Self::Run(std::iter::once(beside(words[0])).chain(rest).collect())
    }
}

impl Shell {
    fn flap_for(&self, piece: Piece, output: &str) -> Option<AnyFlap> {
        let facts = &self.status.facts;
        match piece {
            Piece::Limits => {
                Some(Box::new(LimitsFlap::new(&facts.reports, facts.asking.as_ref(), &facts.note, self.motion)))
            }
            Piece::Clock => Some(Box::new(CalendarFlap::new(chrono::Local::now().date_naive(), facts, self.motion))),
            Piece::World => Some(Box::new(WorldFlap::new(&facts.world, self.motion))),
            Piece::Status => Some(Box::new(ControlFlap::new(facts, output, self.motion))),
            _ => None,
        }
    }

    pub(super) fn toggle_flap(&mut self, bar: usize, piece: Piece) {
        let here = self.bars[bar].output.clone();
        let is_open =
            |panel: &Panel<AnyFlap>| panel.output == here && panel.sheet.piece() == piece && !panel.sheet.is_closing();
        let was_open = self.flaps.iter().any(is_open);
        self.clear_stage();
        self.close_flaps();
        if was_open {
            return;
        }
        self.status.next = None;
        if !self.bring_back(|panel| panel.output == here && panel.sheet.piece() == piece) {
            let Some(sheet) = self.flap_for(piece, &here) else { return };
            self.hang_flap(bar, sheet, self.bars[bar].sheet.middle(piece));
        }
        if piece == Piece::Clock {
            self.move_notes_in();
        }
        if piece == Piece::Limits && self.status.facts.asking.is_none() {
            self.order(limits::Order::Now);
        }
        if piece == Piece::Status {
            self.give(Lane::Light, Chore::Look);
            self.give(Lane::System, Chore::Look);
        }
    }

    pub(super) fn bring_back(&mut self, wanted: impl Fn(&Panel<AnyFlap>) -> bool) -> bool {
        let Some(panel) = self.flaps.iter_mut().rev().find(|panel| wanted(panel)) else { return false };
        panel.sheet.reopen();
        panel.sheet.tell(&self.status.facts);
        self.open_catchers(Free::Bar);
        self.refresh_flaps();
        true
    }

    pub(super) fn hang_flap(&mut self, bar: usize, sheet: AnyFlap, middle: f32) {
        let here = self.bars[bar].output.clone();
        let bar = &self.bars[bar].sheet;
        let left = flap::hang(sheet.size().0 - flap::MARGIN * 2.0, middle, bar.width);
        let top = bar.style.margin + bar.style.height + BELOW_BAR - flap::MARGIN;
        let panel = self.open_panel(sheet, "niri-shell-flap", here, |shell, layer: &LayerSurface| {
            Self::with_keyboard(shell, layer);
            layer.set_anchor(Anchor::TOP | Anchor::LEFT);
            layer.set_margin(top as i32, 0, 0, left as i32);
        });
        self.flaps.extend(panel);
        self.open_catchers(Free::Bar);
    }

    pub(super) fn power_menu(&mut self) {
        let here = self.niri.workspaces.iter().find(|w| w.is_focused).and_then(|w| w.output.as_ref());
        let Some(bar) = self.bars.iter().position(|bar| Some(&bar.output) == here) else {
            return self.give(Lane::System, Chore::Order(words(&["systemctl", "suspend"])));
        };
        self.toggle_flap(bar, Piece::Status);
        if let Some(panel) = self.flaps.iter_mut().find(|panel| !panel.sheet.is_closing()) {
            panel.sheet.offer_to_leave();
        }
        self.refresh_flaps();
    }

    pub(super) fn close_flaps(&mut self) {
        if self.flaps.is_empty() {
            return;
        }
        self.catchers.clear();
        self.leave_guest();
        for panel in &mut self.flaps {
            panel.sheet.close();
        }
        self.refresh_flaps();
    }

    pub(super) fn tell_flaps(&mut self) {
        for panel in &mut self.flaps {
            panel.sheet.tell(&self.status.facts);
        }
        self.status.facts.refused = None;
        self.refresh_flaps();
    }

    fn refresh_flaps(&mut self) {
        let mut flaps = std::mem::take(&mut self.flaps);
        flaps.retain_mut(|panel| panel.sheet.at_rest() || panel.refresh(self));
        self.flaps = flaps;
        self.run_next();
    }

    pub(super) fn flap_moment(&mut self, surface: &WlSurface, moment: Moment) -> bool {
        let flaps = std::mem::take(&mut self.flaps);
        let (flaps, ours) = self.meet_all(flaps, surface, moment);
        self.flaps = flaps;
        self.run_next();
        ours
    }

    pub(super) fn flap_of(&self, surface: &WlSurface) -> Option<usize> {
        self.flaps.iter().position(|panel| panel.is(surface))
    }

    pub(super) fn flap_pointed(&mut self, index: usize, at: Option<(f32, f32)>) {
        let deed = self.flaps[index].sheet.point(at);
        self.carry_out(deed);
    }

    pub(super) fn flap_pressed(&mut self, index: usize, x: f32, y: f32) {
        let deed = self.flaps[index].sheet.press(x, y);
        self.carry_out(deed);
    }

    pub(super) fn flap_clicked(&mut self, index: usize, x: f32, y: f32) {
        let deed = self.flaps[index].sheet.click(x, y);
        self.carry_out(deed);
    }

    pub(super) fn flap_scrolled(&mut self, index: usize, (x, y): (f32, f32), distance: f64) {
        if self.flaps[index].sheet.wheel(x, y, distance as f32) {
            self.refresh_flaps();
        } else if let Some(down) = self.status.notch(distance) {
            let deed = self.flaps[index].sheet.scroll(x, y, down);
            self.carry_out(deed);
        }
    }

    fn carry_out(&mut self, deed: Option<Deed>) {
        match deed {
            Some(Deed::AskLimits) => self.order(limits::Order::Now),
            Some(Deed::Do(lane, chore)) => self.give(lane, chore),
            Some(Deed::Open(page)) => self.after_flaps(Next::run(&["niri-shell-settings", page])),
            Some(Deed::Night(on)) => self.set_night(on),
            Some(Deed::Awake(on)) => {
                self.status.facts.awake = on;
                self.follow_idle();
                self.tell_flaps();
            }
            Some(Deed::Capture) => self.after_flaps(Next::run(&["niri-shell", "capture"])),
            Some(Deed::Leave(order)) => self.after_flaps(Next::Order(order)),
            Some(Deed::Lock) => self.after_flaps(Next::Lock),
            Some(Deed::LogOut) => self.socket.act("Quit", json!({ "skip_confirmation": true })),
            Some(Deed::Note(id, part)) => {
                self.act_on_note(id, part);
                if part == Part::Body {
                    self.close_flaps();
                }
                self.tell_facts();
            }
            Some(Deed::ClearNotes) => self.clear_notes(),
            Some(Deed::Quiet(on)) => {
                self.edit_config(|config| config.notices.quiet = on);
                self.tell_facts();
            }
            Some(Deed::Front(zone)) => self.edit_config(|config| config.world.shown.clone_from(&zone)),
            Some(Deed::GuestMenu(key, id)) => self.ask_tray(Order::Menu(key, id)),
            Some(Deed::GuestChoice { key, id, opens }) => {
                self.ask_tray(Order::Choose { key, id, opens });
                self.close_flaps();
            }
            None => {}
        }
        self.refresh_flaps();
    }

    pub(super) fn is_inbox_open(&self) -> bool {
        self.flaps.iter().any(|panel| panel.sheet.piece() == Piece::Clock && !panel.sheet.is_closing())
    }

    fn after_flaps(&mut self, next: Next) {
        self.status.next = Some(next);
        self.close_flaps();
        self.run_next();
    }

    fn run_next(&mut self) {
        if self.flaps.is_empty()
            && let Some(next) = self.status.next.take()
        {
            match next {
                Next::Run(command) => self.socket.act("Spawn", json!({ "command": command })),
                Next::Order(order) => self.give(Lane::System, Chore::Order(order)),
                Next::Lock => drop(guard::lock()),
            }
        }
    }
}
