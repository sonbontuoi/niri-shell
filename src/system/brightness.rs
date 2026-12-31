use super::{Words, ask, tell, words};
use crate::{
    config::write_whole,
    message::{Message, runtime_file},
};
use std::{path::PathBuf, thread, time::Duration};

const PANELS: &str = "/sys/class/backlight";
const BRIGHTNESS: &str = "10";
const BREATH: Duration = Duration::from_millis(40);
const TRIES: usize = 3;
pub const STEP: i32 = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    pub output: String,
    pub percent: u32,
    pub way: Way,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Way {
    Cable { tool: String, bus: String, most: u32 },
    Panel { name: String, most: u32 },
}

impl Light {
    pub fn stepped(&self, step: i32) -> Self {
        Self { percent: self.percent.saturating_add_signed(step).min(100), ..self.clone() }
    }
}

pub fn notice() -> PathBuf {
    runtime_file("sang")
}

pub fn write_notice(lights: &[Light]) {
    let lines: String = lights.iter().map(|light| format!("{} {}\n", light.output, light.percent)).collect();
    if let Err(error) = write_whole(&notice(), &lines) {
        eprintln!("could not report the brightness: {error}");
    }
}

pub fn with_notice(lights: &[Light], notice: &str) -> Vec<Light> {
    let told = |output: &str| {
        let (_, percent) = notice.lines().filter_map(|line| line.rsplit_once(' ')).find(|(name, _)| *name == output)?;
        percent.parse().ok()
    };
    let follow = |light: &Light| Light { percent: told(&light.output).unwrap_or(light.percent), ..light.clone() };
    lights.iter().map(follow).collect()
}

pub fn press(step: i32) -> Result<(), String> {
    if Message::Shine(step).send().is_ok() {
        return Ok(());
    }
    let lights = read().unwrap_or_default();
    lights.iter().map(|light| light.stepped(step)).try_for_each(|light| put(&light.way, light.percent))
}

pub fn read() -> Option<Vec<Light>> {
    let tool = tool();
    let found = ask(&[&tool, "detect", "--brief"]).unwrap_or_default();
    let cabled = cables(&found).into_iter().filter_map(|(output, bus)| {
        let (now, most) = level(&ask(&[&tool, "--bus", &bus, "getvcp", BRIGHTNESS, "--brief"])?)?;
        Some(Light { output, percent: share(now, most), way: Way::Cable { tool: tool.clone(), bus, most } })
    });
    Some(panels().into_iter().chain(cabled).collect())
}

fn tool() -> String {
    let own = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/bin"));
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let mut tools = std::env::split_paths(&paths).chain(own).map(|dir| dir.join("ddcutil-nv"));
    tools.find(|tool| tool.is_file()).map_or("ddcutil".into(), |tool| tool.to_string_lossy().into_owned())
}

fn panels() -> Vec<Light> {
    let panel = |dir: PathBuf| {
        let number = |file: &str| std::fs::read_to_string(dir.join(file)).ok()?.trim().parse::<u32>().ok();
        let (now, most) = (number("brightness")?, number("max_brightness").filter(|most| *most > 0)?);
        let output = after_card(dir.join("device").canonicalize().ok()?.file_name()?.to_str()?)?.to_owned();
        let name = dir.file_name()?.to_str()?.to_owned();
        Some(Light { output, percent: share(now, most), way: Way::Panel { name, most } })
    };
    std::fs::read_dir(PANELS).into_iter().flatten().flatten().filter_map(|entry| panel(entry.path())).collect()
}

fn after_card(connector: &str) -> Option<&str> {
    connector.split_once('-').map(|(_, output)| output)
}

fn part(percent: u32, most: u32) -> u32 {
    (f64::from(percent.min(100)) * f64::from(most) / 100.0).round() as u32
}

fn share(now: u32, most: u32) -> u32 {
    (f64::from(now) * 100.0 / f64::from(most)).round() as u32
}

fn cables(found: &str) -> Vec<(String, String)> {
    let screen = |block: &str| {
        let value = |name: &str| block.lines().find_map(|line| Some(line.trim().strip_prefix(name)?.trim()));
        let bus = value("I2C bus:")?.rsplit('-').next()?;
        Some((after_card(value("DRM connector:")?)?.to_owned(), bus.to_owned()))
    };
    found.split("\n\n").filter(|block| block.trim_start().starts_with("Display ")).filter_map(screen).collect()
}

fn level(said: &str) -> Option<(u32, u32)> {
    let mut numbers = said.split_whitespace().skip(3).map(str::parse);
    Some((numbers.next()?.ok()?, numbers.next()?.ok().filter(|most| *most > 0)?))
}

pub fn put(way: &Way, percent: u32) -> Result<(), String> {
    if let Some(order) = quick(way, percent) {
        for _ in 0..TRIES {
            let sent = tell(&order);
            thread::sleep(BREATH);
            if sent.is_ok() {
                return Ok(());
            }
        }
    }
    tell(&set(way, percent))
}

fn quick(way: &Way, percent: u32) -> Option<Words> {
    let Way::Cable { bus, most, .. } = way else { return None };
    let [high, low] = (part(percent, *most) as u16).to_be_bytes();
    let order = [0x51, 0x84, 0x03, 0x10, high, low];
    let check = order.iter().fold(0x6e, |sum: u8, byte| sum ^ byte);
    let bytes = order.into_iter().chain([check]).map(|byte| format!("{byte:#04x}"));
    Some(words(&["i2ctransfer", "-y", bus, "w7@0x37"]).into_iter().chain(bytes).collect())
}

fn set(way: &Way, percent: u32) -> Words {
    match way {
        Way::Cable { tool, bus, most } => {
            words(&[tool, "--bus", bus, "setvcp", BRIGHTNESS, &part(percent, *most).to_string()])
        }
        Way::Panel { name, most } => {
            let level = u64::from(*most) * u64::from(percent.clamp(1, 100)) / 100;
            let session =
                ["org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session"];
            let order = ["SetBrightness", "ssu", "backlight", name, &level.to_string()];
            words(&[&["busctl", "call"], session.as_slice(), order.as_slice()].concat())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_stays_within_what_the_screen_can_do() {
        let way = Way::Panel { name: "x".into(), most: 100 };
        let light = |percent| Light { output: "DP-1".into(), percent, way: way.clone() };
        let steps = [(81, 10), (95, 10), (5, -10), (0, 10)];
        assert_eq!(steps.map(|(now, step)| light(now).stepped(step).percent), [91, 100, 0, 10]);
    }

    #[test]
    fn a_dragged_level_goes_straight_down_the_cable() {
        let cable = |most| Way::Cable { tool: "ddcutil".into(), bus: "3".into(), most };
        let said = |most, percent| quick(&cable(most), percent).unwrap().join(" ");
        assert_eq!(said(100, 80), "i2ctransfer -y 3 w7@0x37 0x51 0x84 0x03 0x10 0x00 0x50 0xf8");
        assert_eq!(said(300, 100), "i2ctransfer -y 3 w7@0x37 0x51 0x84 0x03 0x10 0x01 0x2c 0x85");
        assert_eq!(set(&cable(255), 50).last().unwrap(), "128");
        assert_eq!(quick(&Way::Panel { name: "x".into(), most: 9 }, 80), None);
    }

    const FOUND: &str = "Display 1\n   I2C bus:          /dev/i2c-2\n   DRM connector:    card1-HDMI-A-1\n   drm_connector_id: 774\n   Monitor:          GSM:LG ULTRAGEAR:312\n\nDisplay 2\n   I2C bus:          /dev/i2c-3\n   DRM connector:    card1-DP-1\n   Monitor:          GSM:LG ULTRAGEAR:310\n\nInvalid display\n   I2C bus:          /dev/i2c-8\n   DRM connector:    card2-eDP-1\n   Monitor:          CMN::\n";

    #[test]
    fn finds_the_cable_of_each_screen() {
        let pair = |output: &str, bus: &str| (output.to_owned(), bus.to_owned());
        assert_eq!(cables(FOUND), [pair("HDMI-A-1", "2"), pair("DP-1", "3")]);
        assert_eq!(cables("No displays found."), []);
    }

    #[test]
    fn level_is_a_share_of_the_most() {
        assert_eq!(level("VCP 10 C 81 100\n"), Some((81, 100)));
        assert_eq!(level("VCP 10 C 120 255\n"), Some((120, 255)));
        assert_eq!(share(120, 255), 47);
        assert_eq!(level("VCP 10 ERR\n"), None);
    }

    #[test]
    fn tells_the_right_one() {
        let cable = Way::Cable { tool: "ddcutil".into(), bus: "3".into(), most: 100 };
        assert_eq!(set(&cable, 40).join(" "), "ddcutil --bus 3 setvcp 10 40");
        let panel = Way::Panel { name: "intel_backlight".into(), most: 120_000 };
        assert!(set(&panel, 50).join(" ").ends_with("Session SetBrightness ssu backlight intel_backlight 60000"));
        assert!(set(&panel, 0).join(" ").ends_with(" 1200"));
    }

    #[test]
    fn a_notice_moves_only_the_displays_it_names() {
        let light = |output: &str, percent| Light {
            output: output.into(),
            percent,
            way: Way::Panel { name: "x".into(), most: 100 },
        };
        let known = [light("DP-1", 40), light("HDMI-A-1", 70)];
        assert_eq!(with_notice(&known, "DP-1 55\nVGA-1 9\n"), [light("DP-1", 55), light("HDMI-A-1", 70)]);
        assert_eq!(with_notice(&known, "rubbish"), known);
    }
}
