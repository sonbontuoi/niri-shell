use niri_shell_tongue::{say, word};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
};

const KNOWN: [(&str, &str); 8] = [
    ("gnome/default/alerts/click.ogg", word!("Click")),
    ("gnome/default/alerts/hum.ogg", word!("Hum")),
    ("gnome/default/alerts/string.ogg", word!("String")),
    ("gnome/default/alerts/swing.ogg", word!("Swing")),
    ("freedesktop/stereo/message.oga", word!("Message")),
    ("freedesktop/stereo/message-new-instant.oga", word!("Pop")),
    ("freedesktop/stereo/bell.oga", word!("Bell")),
    ("freedesktop/stereo/complete.oga", word!("Chime")),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub name: &'static str,
    pub file: PathBuf,
}

pub fn within(roots: &[PathBuf]) -> Vec<Alert> {
    let first = |file: &str| roots.iter().map(|root| root.join(file)).find(|path| path.is_file());
    KNOWN.iter().filter_map(|(file, name)| Some(Alert { name: say(name), file: first(file)? })).collect()
}

pub fn all() -> Vec<Alert> {
    let own = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let own = own.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")));
    let shared = ["/usr/local/share", "/usr/share"].map(PathBuf::from);
    let roots: Vec<PathBuf> = own.into_iter().chain(shared).map(|root| root.join("sounds")).collect();
    within(&roots)
}

#[derive(Debug, Default)]
pub struct Voice(Option<Child>);

impl Voice {
    pub fn say(&mut self, file: &Path) {
        let singing = |child: &mut Child| child.try_wait().is_ok_and(|ended| ended.is_none());
        if !self.0.as_mut().is_some_and(singing) {
            self.0 = Command::new("pw-play").args(["--media-role", "Notification"]).arg(file).spawn().ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_only_sounds_this_machine_has_nearest_folder_first() {
        let home = std::env::temp_dir().join(format!("tieng-bao-{}", std::process::id()));
        let (own, system) = (home.join("rieng"), home.join("chung"));
        for file in [
            own.join("freedesktop/stereo/bell.oga"),
            system.join("freedesktop/stereo/bell.oga"),
            system.join("gnome/default/alerts/hum.ogg"),
        ] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "").unwrap();
        }
        let found = within(&[own.clone(), system.clone()]);
        std::fs::remove_dir_all(&home).unwrap();
        let hum = Alert { name: "Hum", file: system.join("gnome/default/alerts/hum.ogg") };
        let bell = Alert { name: "Bell", file: own.join("freedesktop/stereo/bell.oga") };
        assert_eq!(found, [hum, bell]);
    }
}
