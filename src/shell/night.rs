use super::Shell;
use crate::{
    anim::Spring,
    night::{DAY, ramps},
};
use calloop::timer::{TimeoutAction, Timer};
use chrono::Timelike;
use rustix::fs::{MemfdFlags, SeekFrom, memfd_create, seek};
use smithay_client_toolkit::{
    dispatch2::Dispatch2,
    reexports::{
        client::{Connection, Proxy, QueueHandle, globals::GlobalList, protocol::wl_output::WlOutput},
        protocols_wlr::gamma_control::v1::client::{
            zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1,
            zwlr_gamma_control_v1::{Event, ZwlrGammaControlV1},
        },
    },
};
use std::{fs::File, io::Write, os::fd::AsFd, time::Duration};

const TICK: Duration = Duration::from_millis(33);
const SPEED: f32 = 2.4;
const UNIT: f32 = 100.0;

pub(super) struct Lamp {
    manager: Option<ZwlrGammaControlManagerV1>,
    warmth: Spring,
    screens: Vec<Screen>,
    turning: bool,
}

struct Screen {
    output: WlOutput,
    control: ZwlrGammaControlV1,
    size: usize,
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.control.destroy();
    }
}

struct Gamma;

impl Dispatch2<ZwlrGammaControlV1, Shell> for Gamma {
    fn event(
        &self,
        shell: &mut Shell,
        control: &ZwlrGammaControlV1,
        event: Event,
        _: &Connection,
        _: &QueueHandle<Shell>,
    ) {
        match event {
            Event::GammaSize { size } => {
                let kelvin = shell.lamp.warmth.value * UNIT;
                if let Some(screen) = shell.lamp.screens.iter_mut().find(|screen| screen.control == *control) {
                    screen.size = size as usize;
                    screen.color(kelvin);
                }
            }
            Event::Failed => shell.lamp.screens.retain(|screen| screen.control != *control),
            _ => {}
        }
    }
}

impl Screen {
    fn color(&self, kelvin: f32) {
        if self.size == 0 {
            return;
        }
        let sent = || -> std::io::Result<()> {
            let mut file = File::from(memfd_create("niri-shell-gamma", MemfdFlags::CLOEXEC)?);
            let bytes: Vec<u8> = ramps(self.size, kelvin).into_iter().flat_map(u16::to_ne_bytes).collect();
            file.write_all(&bytes)?;
            seek(&file, SeekFrom::Start(0))?;
            self.control.set_gamma(file.as_fd());
            Ok(())
        };
        if let Err(error) = sent() {
            eprintln!("could not change the display colour: {error}");
        }
    }
}

impl Lamp {
    pub fn bind(globals: &GlobalList, qh: &QueueHandle<Shell>) -> Self {
        Self {
            manager: globals.bind(qh, 1..=1, super::Quiet).ok(),
            warmth: Spring::new(DAY / UNIT, SPEED),
            screens: Vec::new(),
            turning: false,
        }
    }
}

impl Shell {
    pub(super) fn follow_night(&mut self) {
        let now = chrono::Local::now();
        let wanted = self.config.night.kelvin((now.hour() * 60 + now.minute()) as u16);
        self.lamp.warmth.to(wanted / UNIT);
        if self.status.facts.night != self.config.night {
            self.status.facts.night = self.config.night.clone();
            self.tell_flaps();
        }
        if self.lamp.warmth.resting() && wanted == DAY {
            return;
        }
        self.light_screens();
        if !self.lamp.turning && !self.lamp.warmth.resting() {
            self.lamp.turning = true;
            let _ = self.handle.insert_source(Timer::immediate(), |_, _, shell: &mut Shell| shell.turn_lamp());
        }
    }

    fn light_screens(&mut self) {
        let outputs: Vec<WlOutput> = self.outputs.outputs().collect();
        self.lamp.screens.retain(|screen| outputs.contains(&screen.output) && screen.control.is_alive());
        let Some(manager) = &self.lamp.manager else { return };
        for output in outputs {
            if self.lamp.screens.iter().all(|screen| screen.output != output) {
                let control = manager.get_gamma_control(&output, &self.qh, Gamma);
                self.lamp.screens.push(Screen { output, control, size: 0 });
            }
        }
    }

    fn turn_lamp(&mut self) -> TimeoutAction {
        let lamp = &mut self.lamp;
        if !self.motion {
            lamp.warmth.snap();
        }
        let moving = lamp.warmth.step(TICK.as_secs_f32());
        lamp.screens.iter().for_each(|screen| screen.color(lamp.warmth.value * UNIT));
        if moving {
            return TimeoutAction::ToDuration(TICK);
        }
        lamp.turning = false;
        if lamp.warmth.value * UNIT >= DAY {
            lamp.screens.clear();
        }
        TimeoutAction::Drop
    }

    pub(super) fn set_night(&mut self, on: bool) {
        self.edit_config(|config| config.night.on = on);
    }
}
