use super::{Words, words};
use niri_shell_tongue::{say, word};
use std::path::{Path, PathBuf};

const LIGHTS: &str = "/sys/class/leds";
const NAMES: [&str; 3] = [word!("Low"), word!("Medium"), word!("High")];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keylight {
    pub name: String,
    pub level: u32,
    pub most: u32,
}

pub fn read() -> Option<Keylight> {
    find(Path::new(LIGHTS))
}

fn find(folder: &Path) -> Option<Keylight> {
    let lights = std::fs::read_dir(folder).ok()?.flatten().map(|entry| entry.path());
    let place: PathBuf = lights.into_iter().find(|path| path.to_string_lossy().ends_with("kbd_backlight"))?;
    let number = |file: &str| std::fs::read_to_string(place.join(file)).ok()?.trim().parse().ok();
    let most = number("max_brightness").filter(|most| *most > 0)?;
    Some(Keylight { name: place.file_name()?.to_str()?.to_owned(), level: number("brightness")?, most })
}

impl Keylight {
    pub fn choices(&self) -> Vec<String> {
        let named = self.most as usize == NAMES.len();
        let name = |level: u32| match level {
            0 => say!("Off").to_owned(),
            level if named => say(NAMES[level as usize - 1]).to_owned(),
            level => format!("{}%", level * 100 / self.most),
        };
        (0..=self.most).map(name).collect()
    }

    pub fn set(&self, level: u32) -> Words {
        let session =
            ["org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session"];
        let order = ["SetBrightness", "ssu", "leds", &self.name, &level.min(self.most).to_string()];
        words(&[&["busctl", "call"], session.as_slice(), order.as_slice()].concat())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_is_found_and_named() {
        let folder = std::env::temp_dir().join(format!("niri-shell-den-phim-{}", std::process::id()));
        let place = folder.join("asus::kbd_backlight");
        std::fs::create_dir_all(&place).unwrap();
        std::fs::create_dir_all(folder.join("input4::numlock")).unwrap();
        std::fs::write(place.join("brightness"), "1\n").unwrap();
        std::fs::write(place.join("max_brightness"), "3\n").unwrap();
        let found = find(&folder).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((found.level, found.choices().join(" ")), (1, "Off Low Medium High".into()));
        assert!(found.set(9).join(" ").ends_with("ssu leds asus::kbd_backlight 3"));
        assert_eq!(find(&folder), None);
        assert_eq!(Keylight { most: 5, ..found }.choices()[1], "20%");
    }
}
