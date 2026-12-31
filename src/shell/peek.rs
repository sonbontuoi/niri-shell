use super::{Shell, panels::Panel};
use crate::{
    flap::{self, MARGIN},
    peek::Peek,
    sheet::Sheet,
    view::{BOTTOM, Hit},
};
use calloop::{
    RegistrationToken,
    timer::{TimeoutAction, Timer},
};
use smithay_client_toolkit::{reexports::client::protocol::wl_surface::WlSurface, shell::wlr_layer::Anchor};
use std::time::Duration;

const WAIT: Duration = Duration::from_millis(280);
const SWITCH: Duration = Duration::from_millis(150);
const LINGER: Duration = Duration::from_millis(350);
const ABOVE: f32 = 10.0;

#[derive(Debug, Clone, PartialEq)]
struct Spot {
    dock: String,
    app: String,
}

#[derive(Default)]
pub(super) struct Peeks {
    pub panels: Vec<Panel<Peek>>,
    aim: Option<Spot>,
    timer: Option<RegistrationToken>,
    quiet: Option<String>,
}

impl Peeks {
    fn live(&self) -> Option<&Panel<Peek>> {
        self.panels.iter().find(|panel| !panel.sheet.is_closing())
    }

    fn spot(&self) -> Option<Spot> {
        self.live().map(|panel| Spot { dock: panel.output.clone(), app: panel.sheet.app.clone() })
    }

    pub fn is_over(&self, dock: &str) -> bool {
        self.live().is_some_and(|panel| panel.output == dock)
    }

    pub fn of(&self, surface: &WlSurface) -> Option<usize> {
        self.panels.iter().position(|panel| panel.is(surface))
    }
}

impl Shell {
    pub(super) fn peek_from(&mut self, dock: usize, hit: Hit) {
        let dock = &self.docks[dock];
        let item = match hit {
            Hit::Icon(icon) => Some(&dock.view.slots[icon].item),
            _ => None,
        };
        if self.peeks.quiet.as_ref() != item.map(|item| &item.id) {
            self.peeks.quiet = None;
        }
        let ready = self.peeks.quiet.is_none() && !dock.view.menu_is_open() && !self.launcher_is_open();
        let many = item.filter(|item| ready && item.count() > 1);
        let spot = many.map(|item| Spot { dock: dock.name.clone(), app: item.id.clone() });
        let wait = match (item, &spot) {
            (Some(_), Some(_)) if self.peeks.live().is_none() => WAIT,
            (Some(_), _) => SWITCH,
            _ => LINGER,
        };
        self.aim_peek(spot, wait);
    }

    fn aim_peek(&mut self, aim: Option<Spot>, wait: Duration) {
        if self.peeks.aim == aim {
            return;
        }
        self.forget_peek_timer();
        self.peeks.aim = aim;
        if self.peeks.aim == self.peeks.spot() {
            return;
        }
        let timer = self.handle.insert_source(Timer::from_duration(wait), |_, _, shell: &mut Shell| {
            shell.peeks.timer = None;
            shell.settle_peek();
            TimeoutAction::Drop
        });
        self.peeks.timer = timer.ok();
    }

    fn forget_peek_timer(&mut self) {
        if let Some(timer) = self.peeks.timer.take() {
            self.handle.remove(timer);
        }
    }

    fn settle_peek(&mut self) {
        if self.peeks.aim == self.peeks.spot() {
            return;
        }
        self.peeks.panels.iter_mut().filter(|panel| !panel.sheet.is_closing()).for_each(|panel| panel.sheet.close());
        if let Some(spot) = self.peeks.aim.clone() {
            self.show_peek(&spot);
        }
        self.refresh_peeks();
        self.dodge();
    }

    fn show_peek(&mut self, spot: &Spot) {
        let Some(dock) = self.docks.iter().find(|dock| dock.name == spot.dock) else { return };
        let view = &dock.view;
        let Some(slot) = view.slots.iter().position(|slot| slot.item.id == spot.app) else { return };
        let rows = view.slots[slot].item.opened(&self.niri);
        let known = |panel: &&mut Panel<Peek>| {
            panel.output == spot.dock && panel.sheet.app == spot.app && panel.sheet.lists_the_same(&rows)
        };
        if let Some(panel) = self.peeks.panels.iter_mut().find(known) {
            panel.sheet.learn(rows);
            return panel.sheet.reopen();
        }
        let icon = view.icon(slot);
        let sheet = Peek::new(spot.app.clone(), rows, &self.painter, self.motion);
        let left = flap::hang(sheet.width(), icon.x + icon.w / 2.0, view.width) as i32;
        let below = (view.dock_when_shown().h + BOTTOM + ABOVE - MARGIN) as i32;
        let panel = self.open_panel(sheet, "niri-shell-windows", spot.dock.clone(), |_, layer| {
            layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT);
            layer.set_margin(0, 0, below, left);
        });
        self.peeks.panels.extend(panel);
    }

    pub(super) fn close_peek(&mut self) {
        self.forget_peek_timer();
        self.peeks.aim = None;
        self.settle_peek();
    }

    pub(super) fn hush_peek(&mut self, app: Option<String>) {
        self.peeks.quiet = app;
        self.close_peek();
    }

    pub(super) fn refresh_peeks(&mut self) {
        let panels = std::mem::take(&mut self.peeks.panels);
        self.peeks.panels = panels.into_iter().filter_map(|mut panel| panel.refresh(self).then_some(panel)).collect();
    }

    pub(super) fn follow_peek(&mut self) {
        let Some(spot) = self.peeks.spot() else { return };
        let docks = self.docks.iter().filter(|dock| dock.name == spot.dock);
        let item = docks.flat_map(|dock| &dock.view.slots).map(|slot| &slot.item).find(|item| item.id == spot.app);
        let rows = item.map(|item| item.opened(&self.niri)).unwrap_or_default();
        let Some(panel) = self.peeks.panels.iter_mut().find(|panel| !panel.sheet.is_closing()) else { return };
        if !panel.sheet.lists_the_same(&rows) {
            self.close_peek();
        } else if panel.sheet.learn(rows) {
            self.refresh_peeks();
        }
    }

    pub(super) fn peek_pointed(&mut self, index: usize, at: Option<(f32, f32)>) {
        let panel = &mut self.peeks.panels[index];
        if panel.sheet.is_closing() {
            return;
        }
        panel.sheet.point(at);
        let aim = at.and_then(|_| self.peeks.spot());
        self.aim_peek(aim, LINGER);
        self.refresh_peeks();
    }

    pub(super) fn peek_clicked(&mut self, index: usize, x: f32, y: f32) {
        let sheet = &self.peeks.panels[index].sheet;
        if let Some(id) = sheet.hit(x, y).filter(|_| !sheet.is_closing()) {
            self.focus(id);
            self.close_peek();
        }
    }
}
