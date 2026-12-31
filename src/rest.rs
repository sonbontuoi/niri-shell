use niri_shell_tongue::{say, word};
use serde::{Deserialize, Serialize};

pub const SCREEN: [u32; 9] = [0, 60, 120, 180, 300, 600, 900, 1800, 3600];
pub const SLEEP: [u32; 8] = [0, 300, 600, 900, 1200, 1800, 3600, 7200];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rest {
    Screen,
    Lock,
    Sleep,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Button {
    Menu,
    Sleep,
    Off,
    Nothing,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Lid {
    Nothing,
    Sleep,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Power {
    pub screen_off: u32,
    pub lock: u32,
    pub lock_first: bool,
    pub sleep_battery: u32,
    pub sleep_plugged: u32,
    pub button: Button,
    pub lid: Lid,
}

impl Default for Power {
    fn default() -> Self {
        Self {
            screen_off: 300,
            lock: 0,
            lock_first: true,
            sleep_battery: 900,
            sleep_plugged: 0,
            button: Button::Menu,
            lid: Lid::Nothing,
        }
    }
}

impl Button {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::Menu, word!("Show the power menu")),
        (Self::Sleep, word!("Suspend")),
        (Self::Off, word!("Power off")),
        (Self::Nothing, word!("Nothing")),
    ];

    pub fn niri_lets_go(self) -> bool {
        self != Self::Sleep
    }

    pub fn shell_holds(self) -> bool {
        matches!(self, Self::Menu | Self::Nothing)
    }
}

impl Lid {
    pub const ALL: [(Self, &'static str); 2] =
        [(Self::Nothing, word!("Turn off its display")), (Self::Sleep, word!("Suspend"))];
}

impl Power {
    pub fn plan(&self, plugged: bool) -> Vec<(Rest, u32)> {
        let sleep = if plugged { self.sleep_plugged } else { self.sleep_battery };
        let waits = [(Rest::Screen, self.screen_off), (Rest::Lock, self.lock), (Rest::Sleep, sleep)];
        waits.into_iter().filter(|(_, wait)| *wait > 0).map(|(rest, wait)| (rest, wait.saturating_mul(1000))).collect()
    }

    pub fn write(&self, program: &str) -> String {
        let menu = format!("binds {{\n    XF86PowerOff repeat=false {{ spawn {program:?} \"nguon\"; }}\n}}\n");
        let lid = "switch-events {\n    lid-close { spawn \"systemctl\" \"suspend\"; }\n}\n";
        let parts = [(self.button == Button::Menu, menu.as_str()), (self.lid == Lid::Sleep, lid)];
        parts.into_iter().filter(|(on, _)| *on).map(|(_, text)| text).collect()
    }
}

pub fn span(seconds: u32) -> String {
    match seconds {
        0 => say!("Never").into(),
        60 => say!("1 minute").into(),
        3600 => say!("1 hour").into(),
        hours if hours % 3600 == 0 => say!("{} hours", hours / 3600),
        minutes if minutes % 60 == 0 => say!("{} minutes", minutes / 60),
        seconds => say!("{} seconds", seconds),
    }
}

pub fn nearest(choices: &[u32], wanted: u32) -> usize {
    let far = |place: &usize| choices[*place].abs_diff(wanted) + if choices[*place] == 0 { wanted } else { 0 };
    (0..choices.len()).min_by_key(far).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_battery_sleeps_and_the_plug_does_not() {
        let power = Power::default();
        assert_eq!(power.plan(true), [(Rest::Screen, 300_000)]);
        assert_eq!(power.plan(false), [(Rest::Screen, 300_000), (Rest::Sleep, 900_000)]);
        let locking = Power { lock: 600, ..power.clone() };
        assert_eq!(locking.plan(true), [(Rest::Screen, 300_000), (Rest::Lock, 600_000)]);
        let never = Power { screen_off: 0, sleep_battery: 0, ..power };
        assert_eq!(never.plan(false), []);
    }

    #[test]
    fn the_power_button_belongs_to_whoever_was_chosen() {
        let text = |button, lid| Power { button, lid, ..Power::default() }.write("/x/niri-shell");
        assert_eq!(text(Button::Sleep, Lid::Nothing), "");
        assert_eq!(text(Button::Nothing, Lid::Nothing), "");
        assert!(
            text(Button::Menu, Lid::Nothing)
                .contains("XF86PowerOff repeat=false { spawn \"/x/niri-shell\" \"nguon\"; }")
        );
        assert!(text(Button::Sleep, Lid::Sleep).contains("lid-close { spawn \"systemctl\" \"suspend\"; }"));
        assert_eq!(
            [Button::Sleep, Button::Menu, Button::Off, Button::Nothing].map(Button::niri_lets_go),
            [false, true, true, true]
        );
        assert_eq!(
            [Button::Sleep, Button::Menu, Button::Off, Button::Nothing].map(Button::shell_holds),
            [false, true, false, true]
        );
    }

    #[test]
    fn times_are_told_in_words() {
        assert_eq!([0, 60, 900, 3600, 5400].map(span), ["Never", "1 minute", "15 minutes", "1 hour", "90 minutes"]);
        assert_eq!(nearest(&SCREEN, 300), 4);
        assert_eq!(nearest(&SCREEN, 77), 1);
    }
}
