use super::{Shell, docks::Free};
use crate::{
    config::Config,
    displays, kdl,
    message::Message,
    picker::Picker,
    project::{self, Tile},
    sheet::Sheet,
};
use calloop::timer::{TimeoutAction, Timer};
use serde_json::json;
use smithay_client_toolkit::seat::keyboard::Keysym;
use std::{
    process::{ChildStdin, Command, Stdio},
    time::Duration,
};

const PATIENCE: Duration = Duration::from_secs(2);

pub(super) struct Mirror {
    source: String,
    targets: Vec<String>,
    visitors: Vec<(u64, String)>,
    _leash: Option<ChildStdin>,
}

impl Shell {
    pub(super) fn project(&mut self) {
        if let Some(panel) = self.picker.as_mut().filter(|panel| !panel.sheet.is_closing()) {
            panel.sheet.turn(1);
            return self.refresh_picker();
        }
        let here = self.here();
        if let Some(mut panel) = self.picker.take_if(|panel| Some(&panel.output) == here.as_ref()) {
            self.clear_stage();
            self.close_flaps();
            self.wish = None;
            panel.sheet.reopen();
            self.picker = Some(panel);
            self.open_catchers(Free::Nothing);
            return self.refresh_picker();
        }
        let monitors = self.socket.outputs();
        let tiles = project::tiles(&monitors, project::lid_is_closed());
        let now = project::in_use(&tiles, &monitors, self.config.mirrored().is_some());
        let Some(here) = self.here().filter(|_| !tiles.is_empty()) else { return };
        self.clear_stage();
        self.close_flaps();
        self.wish = None;
        let sheet = Picker::new(tiles, now, self.motion);
        self.picker = self.open_panel(sheet, "niri-shell-project", here, Self::with_keyboard);
        if self.picker.is_some() {
            self.open_catchers(Free::Nothing);
        }
    }

    pub(super) fn refresh_picker(&mut self) {
        let Some(mut panel) = self.picker.take() else { return };
        if panel.refresh(self) {
            self.picker = Some(panel);
        } else {
            self.picker_gone();
        }
    }

    pub(super) fn close_picker(&mut self) {
        if let Some(panel) = &mut self.picker {
            panel.sheet.close();
            self.catchers.clear();
            self.refresh_picker();
        }
    }

    fn accept(&mut self) {
        if let Some(panel) = self.picker.as_ref().filter(|panel| !panel.sheet.is_closing()) {
            self.wish = panel.sheet.tile().cloned();
            self.close_picker();
        }
    }

    pub(super) fn picker_gone(&mut self) {
        self.catchers.clear();
        if let Some(tile) = self.wish.take() {
            self.light_up(&tile);
        }
    }

    pub(super) fn picker_key(&mut self, key: Keysym) {
        let Some(panel) = &mut self.picker else { return };
        match key {
            Keysym::Left | Keysym::ISO_Left_Tab => panel.sheet.turn(-1),
            Keysym::Right | Keysym::Tab | Keysym::p | Keysym::P => panel.sheet.turn(1),
            Keysym::Return | Keysym::KP_Enter | Keysym::space => return self.accept(),
            Keysym::Escape => return self.close_picker(),
            _ => return,
        }
        self.refresh_picker();
    }

    pub(super) fn super_changed(&mut self, held: bool) {
        let released = std::mem::replace(&mut self.super_held, held) && !held;
        if released && self.picker.as_ref().is_some_and(|panel| panel.sheet.was_moved()) {
            self.accept();
        }
    }

    pub(super) fn picker_pointed(&mut self, at: Option<(f32, f32)>) {
        let Some(panel) = &mut self.picker else { return };
        let hit = at.and_then(|(x, y)| panel.sheet.hit(x, y));
        panel.sheet.point(hit);
        self.refresh_picker();
    }

    pub(super) fn picker_clicked(&mut self, x: f32, y: f32) {
        let Some(panel) = &mut self.picker else { return };
        if let Some(index) = panel.sheet.hit(x, y) {
            panel.sheet.choose(index);
            self.accept();
        }
    }

    fn light_up(&mut self, tile: &Tile) {
        let monitors = self.socket.outputs();
        let outputs = displays::merge(&self.config.outputs, &monitors);
        let (outputs, mirror) = project::plan(tile, &outputs, &monitors);
        self.change_displays(|config| (config.outputs, config.mirror) = (outputs, mirror));
    }

    fn change_displays(&mut self, change: impl FnOnce(&mut Config)) {
        let niri_dir = crate::config::dir().join("niri");
        let changed = Config::edit(&self.config_path, change).and_then(|config| {
            kdl::apply(&config, &niri_dir)?;
            Ok(config)
        });
        match changed {
            Ok(config) => {
                self.socket.act("LoadConfigFile", json!({}));
                self.keep(config);
            }
            Err(error) => eprintln!("could not change the display mode: {error}"),
        }
    }

    pub(super) fn mirror_lost(&mut self) {
        self.mirror = None;
        self.change_displays(|config| config.mirror = None);
    }

    pub(super) fn follow_displays(&mut self) {
        let lit: Vec<String> = self.docks.iter().map(|dock| dock.name.clone()).collect();
        let source = self.config.mirrored().filter(|source| lit.iter().any(|name| name == source)).map(str::to_owned);
        let wanted = source.map(|source| {
            let targets: Vec<String> = lit.iter().filter(|name| **name != source).cloned().collect();
            (source, targets)
        });
        let wanted = wanted.filter(|(_, targets)| !targets.is_empty());
        let now = self.mirror.as_ref().map(|mirror| (mirror.source.clone(), mirror.targets.clone()));
        if wanted == now {
            return;
        }
        let old = self.mirror.take().map(|mirror| mirror.visitors).unwrap_or_default();
        let Some((source, targets)) = wanted else {
            return self.act_all(project::send_home(&self.niri, &old, &lit));
        };
        let mut visitors = project::visitors(&self.niri, &targets);
        self.act_all(project::bring(&self.niri, &source, &visitors));
        visitors.extend(old);
        let leash = start(&source, &targets);
        self.mirror = Some(Mirror { source, targets, visitors, _leash: leash });
    }

    pub(super) fn keep_in_sight(&self) {
        if let Some(mirror) = self.mirror.as_ref().filter(|mirror| project::is_astray(&self.niri, &mirror.targets)) {
            self.socket.act("FocusMonitor", json!({ "output": mirror.source }));
        }
    }

    pub(super) fn act_all(&self, steps: Vec<crate::minimize::Step>) {
        for (name, args) in steps {
            self.socket.act(name, args);
        }
    }

    pub(super) fn displays_changed(&mut self) {
        self.follow_displays();
        let wait = if self.docks.is_empty() { PATIENCE } else { Duration::ZERO };
        let _ = self.handle.insert_source(Timer::from_duration(wait), |_, _, shell: &mut Shell| {
            shell.rescue();
            TimeoutAction::Drop
        });
    }

    fn rescue(&mut self) {
        if self.docks.is_empty() || !self.rescued.is_empty() {
            for (name, on) in project::rescue(&self.config.outputs, &self.socket.outputs(), &self.rescued) {
                self.socket.light(&name, on);
                self.rescued.retain(|lit| *lit != name);
                if on {
                    self.rescued.push(name);
                }
            }
        }
    }
}

fn start(source: &str, targets: &[String]) -> Option<ChildStdin> {
    let program = std::env::current_exe().ok()?;
    let mut order = Command::new(program);
    let child = order.arg("mirror").arg(source).args(targets).stdin(Stdio::piped()).spawn();
    let mut child = child.inspect_err(|error| eprintln!("could not mirror the display: {error}")).ok()?;
    let leash = child.stdin.take();
    std::thread::spawn(move || {
        if child.wait().is_ok_and(|status| !status.success()) {
            let _ = Message::MirrorLost.send();
        }
    });
    leash
}
