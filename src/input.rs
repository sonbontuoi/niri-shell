use serde::{Deserialize, Serialize};

const GNOME: &str = "org.gnome.desktop.peripherals";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Input {
    pub mouse: Mouse,
    pub touchpad: Touchpad,
    pub keyboard: Keyboard,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Mouse {
    pub speed: f32,
    pub flat: bool,
    pub natural: bool,
    pub left_handed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Touchpad {
    pub on: bool,
    pub speed: f32,
    pub natural: bool,
    pub tap: bool,
    pub fingers: bool,
    pub typing: bool,
    pub with_mouse: bool,
}

impl Default for Touchpad {
    fn default() -> Self {
        Self { on: true, speed: 0.0, natural: true, tap: true, fingers: true, typing: false, with_mouse: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Keyboard {
    pub delay: u32,
    pub rate: u32,
    pub numlock: bool,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self { delay: 500, rate: 33, numlock: true }
    }
}

fn speed(value: f32) -> String {
    let value = if value.is_finite() { value.clamp(-1.0, 1.0) } else { 0.0 };
    format!("accel-speed {value}")
}

fn block(name: &str, lines: &[(bool, &str)]) -> String {
    let lines: String = lines.iter().filter(|(on, _)| *on).map(|(_, line)| format!("        {line}\n")).collect();
    format!("    {name} {{\n{lines}    }}\n")
}

impl Input {
    pub fn write(&self, power_key_is_free: bool) -> String {
        let Self { mouse, touchpad, keyboard } = self;
        let mouse = block(
            "mouse",
            &[
                (true, &speed(mouse.speed)),
                (mouse.flat, "accel-profile \"flat\""),
                (mouse.natural, "natural-scroll"),
                (mouse.left_handed, "left-handed"),
            ],
        );
        let touchpad = block(
            "touchpad",
            &[
                (!touchpad.on, "off"),
                (true, &speed(touchpad.speed)),
                (touchpad.natural, "natural-scroll"),
                (touchpad.tap, "tap"),
                (touchpad.fingers, "click-method \"clickfinger\""),
                (!touchpad.fingers, "click-method \"button-areas\""),
                (!touchpad.typing, "dwt"),
                (!touchpad.with_mouse, "disabled-on-external-mouse"),
            ],
        );
        let keyboard = block(
            "keyboard",
            &[
                (true, &format!("repeat-delay {}", keyboard.delay.clamp(100, 2000))),
                (true, &format!("repeat-rate {}", keyboard.rate.clamp(1, 100))),
                (true, &format!("numlock {}", keyboard.numlock)),
            ],
        );
        let power = if power_key_is_free { "    disable-power-key-handling\n" } else { "" };
        format!("input {{\n{power}{keyboard}{touchpad}{mouse}}}\n")
    }

    pub fn from_gnome(ask: impl Fn(&str, &str) -> String) -> Self {
        let said = |device: &str, key: &str| ask(&format!("{GNOME}.{device}"), key);
        let flag = |device: &str, key: &str, usual: bool| said(device, key).parse().unwrap_or(usual);
        let share = |device: &str| said(device, "speed").parse().unwrap_or(0.0);
        let count = |key: &str| said("keyboard", key).rsplit(' ').next().and_then(|n| n.parse::<u32>().ok());
        let usual = Self::default();
        let events = said("touchpad", "send-events");
        Self {
            mouse: Mouse {
                speed: share("mouse"),
                flat: said("mouse", "accel-profile") == "flat",
                natural: flag("mouse", "natural-scroll", usual.mouse.natural),
                left_handed: flag("mouse", "left-handed", usual.mouse.left_handed),
            },
            touchpad: Touchpad {
                on: events != "disabled",
                speed: share("touchpad"),
                natural: flag("touchpad", "natural-scroll", usual.touchpad.natural),
                tap: flag("touchpad", "tap-to-click", usual.touchpad.tap),
                fingers: said("touchpad", "click-method") != "areas",
                typing: !flag("touchpad", "disable-while-typing", !usual.touchpad.typing),
                with_mouse: events != "disabled-on-external-mouse",
            },
            keyboard: Keyboard {
                delay: count("delay").unwrap_or(usual.keyboard.delay),
                rate: count("repeat-interval").filter(|ms| *ms > 0).map_or(usual.keyboard.rate, |ms| 1000 / ms),
                numlock: flag("keyboard", "numlock-state", usual.keyboard.numlock),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_on_is_written_because_niri_replaces_the_whole_block() {
        let mut input = Input::default();
        input.touchpad.tap = false;
        input.mouse.flat = true;
        input.mouse.speed = -0.25;
        input.keyboard.numlock = false;
        let text = input.write(false);
        assert!(!text.contains("tap") && text.contains("natural-scroll") && text.contains("dwt"));
        assert!(text.contains("accel-speed -0.25") && text.contains("accel-profile \"flat\""));
        assert!(text.contains("numlock false") && text.contains("repeat-delay 500"));
    }

    #[test]
    fn a_broken_file_cannot_make_niri_refuse_everything() {
        let mut input = Input::default();
        input.mouse.speed = 7.0;
        input.touchpad.speed = f32::NAN;
        input.keyboard.rate = 0;
        let text = input.write(false);
        assert!(text.contains("accel-speed 1") && text.contains("accel-speed 0") && text.contains("repeat-rate 1"));
    }

    #[test]
    fn habits_from_gnome_are_kept() {
        let said = |schema: &str, key: &str| {
            match (schema.rsplit('.').next().unwrap(), key) {
                ("mouse", "speed") => "0.5",
                ("mouse", "accel-profile") => "flat",
                ("mouse", "left-handed") => "true",
                ("touchpad", "speed") => "0.27049180327868849",
                ("touchpad", "click-method") => "areas",
                ("touchpad", "send-events") => "disabled-on-external-mouse",
                ("keyboard", "delay") => "uint32 400",
                ("keyboard", "repeat-interval") => "uint32 20",
                ("touchpad", "tap-to-click" | "natural-scroll") => "true",
                _ => "false",
            }
            .to_owned()
        };
        let input = Input::from_gnome(said);
        assert_eq!(input.mouse, Mouse { speed: 0.5, flat: true, natural: false, left_handed: true });
        assert!(input.touchpad.tap && input.touchpad.natural && !input.touchpad.fingers && input.touchpad.typing);
        assert!(!input.touchpad.with_mouse && input.touchpad.on && (input.touchpad.speed - 0.27).abs() < 0.01);
        assert_eq!(input.keyboard, Keyboard { delay: 400, rate: 50, numlock: false });
        assert_eq!(Input::from_gnome(|_, _| String::new()), Input::default());
    }
}
