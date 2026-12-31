use super::Shell;
use crate::{
    lock::guard,
    rest::{Button, Rest},
    status::chores::{Chore, Lane},
    system::words,
};
use serde_json::json;
use smithay_client_toolkit::{
    dispatch2::Dispatch2,
    reexports::{
        client::{Connection, QueueHandle, globals::GlobalList},
        protocols::ext::idle_notify::v1::client::{
            ext_idle_notification_v1::{Event, ExtIdleNotificationV1},
            ext_idle_notifier_v1::ExtIdleNotifierV1,
        },
    },
};

#[derive(Default)]
pub(super) struct Idle {
    notifier: Option<ExtIdleNotifierV1>,
    watches: Vec<ExtIdleNotificationV1>,
    plan: Vec<(Rest, u32)>,
    power_key: Option<zbus::OwnedFd>,
}

pub(super) struct Resting(Rest);

impl Dispatch2<ExtIdleNotificationV1, Shell> for Resting {
    fn event(
        &self,
        shell: &mut Shell,
        _: &ExtIdleNotificationV1,
        event: Event,
        _: &Connection,
        _: &QueueHandle<Shell>,
    ) {
        shell.rested(self.0, matches!(event, Event::Idled));
    }
}

impl Idle {
    pub fn bind(globals: &GlobalList, qh: &QueueHandle<Shell>) -> Self {
        Self { notifier: globals.bind(qh, 1..=1, super::Quiet).ok(), ..Self::default() }
    }
}

impl Shell {
    pub(super) fn follow_idle(&mut self) {
        self.hold_power_key();
        let plugged = self.status.facts.battery.is_none_or(|battery| battery.plugged);
        let plan = if self.status.facts.awake { Vec::new() } else { self.config.power.plan(plugged) };
        let (Some(notifier), Some(seat)) = (&self.idle.notifier, self.seats.seats().next()) else { return };
        if self.idle.plan == plan {
            return;
        }
        let watch = |(rest, wait): &(Rest, u32)| notifier.get_idle_notification(*wait, &seat, &self.qh, Resting(*rest));
        let watches = plan.iter().map(watch).collect();
        for old in std::mem::replace(&mut self.idle.watches, watches) {
            old.destroy();
        }
        self.idle.plan = plan;
    }

    fn rested(&mut self, rest: Rest, idle: bool) {
        match (rest, idle) {
            (Rest::Screen, true) => self.socket.act("PowerOffMonitors", json!({})),
            (Rest::Screen, false) => self.socket.act("PowerOnMonitors", json!({})),
            (Rest::Lock, true) => drop(guard::lock()),
            (Rest::Sleep, true) => self.give(Lane::System, Chore::Order(words(&["systemctl", "suspend"]))),
            (Rest::Lock | Rest::Sleep, false) => {}
        }
    }

    fn hold_power_key(&mut self) {
        let wanted = self.config.power.button.shell_holds();
        if !wanted {
            self.idle.power_key = None;
        } else if self.idle.power_key.is_none() {
            self.idle.power_key = power_key(self.config.power.button).inspect_err(|error| eprintln!("{error}")).ok();
        }
    }
}

fn power_key(button: Button) -> zbus::Result<zbus::OwnedFd> {
    zbus::block_on(async {
        let bus = zbus::Connection::system().await?;
        let place = "/org/freedesktop/login1";
        let logind = zbus::Proxy::new(&bus, "org.freedesktop.login1", place, "org.freedesktop.login1.Manager").await?;
        let why = if button == Button::Menu { "Shows the power menu" } else { "The power button is turned off" };
        logind.call("Inhibit", &("handle-power-key", "niri-shell", why, "block")).await
    })
}
