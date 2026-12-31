use crate::{
    config::Config,
    kdl,
    system::{self, beside, words},
    wallpaper,
};
use niri_shell_tongue::say;
use std::{
    io::Cursor,
    path::{Path, PathBuf},
};

const SETUP: &str = include_str!("setup.sh");
const HOME: &str = "/etc/niri-shell";
const LINK: &str = "/etc/systemd/system/display-manager.service";
const PROGRAM: &str = "/usr/local/lib/niri-shell/niri-shell";
const FILES: [(&str, &str); 3] =
    [("niri.kdl", "niri.kdl"), ("config.toml", "niri-shell/config.toml"), ("wallpaper", "wallpaper")];
const WIDEST: u32 = 960;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    pub on: bool,
    pub current: bool,
}

pub fn is_on() -> bool {
    std::fs::read_link(LINK).is_ok_and(|unit| unit.ends_with("greetd.service"))
}

pub fn read(config: &Config) -> State {
    let on = is_on();
    let from = waiting_room();
    let staged = stage(config, &from).is_ok();
    State { on, current: staged && same(&from, Path::new(HOME)) }
}

pub fn turn_on(config: &Config) -> Result<(), String> {
    let from = waiting_room();
    stage(config, &from)?;
    as_root(&["on", &from.to_string_lossy(), &beside("niri-shell")])
}

pub fn turn_off() -> Result<(), String> {
    as_root(&["off"])
}

pub fn copy_look(config: &Config) -> Result<(), String> {
    let from = waiting_room();
    stage(config, &from)?;
    as_root(&["look", &from.to_string_lossy()])
}

fn as_root(order: &[&str]) -> Result<(), String> {
    system::tell(&words(&[&["pkexec", "/usr/bin/bash", "-c", SETUP, "niri-shell"], order].concat()))
}

pub fn picture() -> PathBuf {
    waiting_room().join("wallpaper")
}

fn waiting_room() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let cache = std::env::var_os("XDG_CACHE_HOME").map_or_else(|| home.join(".cache"), PathBuf::from);
    cache.join("niri-shell/login")
}

fn stage(config: &Config, dir: &Path) -> Result<(), String> {
    let plain = |error: std::io::Error| error.to_string();
    std::fs::create_dir_all(dir).map_err(plain)?;
    let own = config.login.picture.clone().or_else(|| config.wallpaper.clone());
    let picture = &own.or_else(|| config.look.wallpaper()).ok_or(say!("Choose a picture first"))?;
    let about = std::fs::metadata(picture).map_err(plain)?;
    let stamp = format!("{}\n{}\n{:?}", picture.display(), about.len(), about.modified().ok());
    let (kept, shrunk) = (dir.join("wallpaper"), dir.join("shrunk-from"));
    if !kept.is_file() || std::fs::read_to_string(&shrunk).ok().as_ref() != Some(&stamp) {
        let mut small = Vec::new();
        let whole = wallpaper::open(picture).map_err(|error| error.to_string())?;
        let small_enough = whole.thumbnail(WIDEST, WIDEST).into_rgb8();
        let written = small_enough.write_to(&mut Cursor::new(&mut small), image::ImageFormat::Png);
        written.map_err(|error| error.to_string())?;
        std::fs::write(&kept, small).map_err(plain)?;
        std::fs::write(&shrunk, stamp).map_err(plain)?;
    }
    let seen = format!("wallpaper = \"{HOME}/wallpaper\"\n\n[bar]\ntwelve = {}\n", config.bar.twelve);
    let niri = kdl::write_login(config, PROGRAM);
    std::fs::write(dir.join("niri.kdl"), niri).map_err(plain)?;
    std::fs::write(dir.join("config.toml"), seen).map_err(plain)
}

fn same(from: &Path, home: &Path) -> bool {
    FILES.iter().all(|(own, theirs)| {
        std::fs::read(from.join(own)).ok().is_some_and(|ours| std::fs::read(home.join(theirs)).ok() == Some(ours))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Output;
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        process::{Command, Output as Done},
    };

    struct Machine(PathBuf);

    impl Machine {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("niri-shell-login-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            for dir in ["bin", "etc/systemd/system", "etc/greetd", "from"] {
                fs::create_dir_all(root.join(dir)).unwrap();
            }
            for tool in ["pacman", "systemctl", "niri", "chown", "greetd"] {
                let path = root.join("bin").join(tool);
                fs::write(&path, format!("#!/bin/sh\necho {tool} $* >> {}/said\n", root.display())).unwrap();
                fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
            }
            let link = root.join("etc/systemd/system/display-manager.service");
            std::os::unix::fs::symlink("/usr/lib/systemd/system/gdm.service", link).unwrap();
            fs::write(root.join("etc/greetd/config.toml"), "cũ").unwrap();
            fs::write(root.join("program"), "chương trình").unwrap();
            for file in ["niri.kdl", "config.toml", "wallpaper"] {
                fs::write(root.join("from").join(file), file).unwrap();
            }
            Self(root)
        }

        fn run(&self, words: &[&str]) -> Done {
            let path = format!("{}:/usr/bin", self.0.join("bin").display());
            let mut order = Command::new("bash");
            order.args(["-c", SETUP, "setup"]).args(words).env_clear().env("PATH", path).env("ROOT", &self.0);
            order.output().unwrap()
        }

        fn on(&self) -> Done {
            self.run(&["on", self.0.join("from").to_str().unwrap(), self.0.join("program").to_str().unwrap()])
        }

        fn text(&self, file: &str) -> String {
            fs::read_to_string(self.0.join(file)).unwrap_or_default()
        }
    }

    impl Drop for Machine {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn turning_it_on_keeps_the_old_login_screen_to_fall_back_on() {
        let machine = Machine::new("on");
        let done = machine.on();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        assert_eq!(machine.text("usr/local/lib/niri-shell/niri-shell"), "chương trình");
        assert_eq!(machine.text("etc/niri-shell/niri-shell/config.toml"), "config.toml");
        assert_eq!(machine.text("etc/greetd/config.toml.before-niri-shell"), "cũ");
        assert!(machine.text("etc/greetd/config.toml").contains("niri --config /etc/niri-shell/niri.kdl"));
        assert!(machine.text("etc/pam.d/greetd").contains("pam_gnome_keyring.so auto_start"));
        let guard = machine.text("etc/systemd/system/greetd.service.d/niri-shell.conf");
        assert!(guard.contains("OnFailure=gdm.service") && guard.contains("StartLimitBurst=4"));
        assert!(guard.contains("RestartMode=direct"), "one stumble must not start both");
        let greeter = machine.text("etc/pam.d/greetd-greeter");
        for kind in ["auth", "account", "session"] {
            let lines = greeter.lines().filter(|line| line.starts_with(kind));
            assert!(lines.clone().any(|line| line.contains("user = greeter")), "{kind}");
            assert!(lines.clone().any(|line| line.contains("pam_permit.so")), "{kind}");
        }
        let said = machine.text("said");
        let order = |part: &str| said.lines().position(|line| line.starts_with(part)).unwrap_or(usize::MAX);
        assert!(order("niri validate") < order("systemctl enable --force greetd.service"));
        assert!(!said.contains("pacman") && !said.contains("gdm") && order("systemctl enable") != usize::MAX);
    }

    #[test]
    fn a_second_time_still_knows_the_old_one_and_off_brings_it_back() {
        let machine = Machine::new("off");
        machine.on();
        let link = machine.0.join("etc/systemd/system/display-manager.service");
        fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink("/usr/lib/systemd/system/greetd.service", &link).unwrap();
        assert!(machine.on().status.success());
        assert!(machine.text("etc/systemd/system/greetd.service.d/niri-shell.conf").contains("OnFailure=gdm.service"));
        assert_eq!(machine.text("etc/greetd/config.toml.before-niri-shell"), "cũ");
        assert!(machine.run(&["off"]).status.success());
        assert_eq!(machine.text("said").lines().last(), Some("systemctl enable --force gdm.service"));
    }

    #[test]
    fn a_bad_look_changes_nothing() {
        let machine = Machine::new("bad");
        fs::write(machine.0.join("bin/niri"), "#!/bin/sh\necho hỏng >&2; exit 1\n").unwrap();
        assert!(!machine.on().status.success());
        assert!(!machine.text("said").contains("systemctl"));
        let machine = Machine::new("link");
        fs::remove_file(machine.0.join("from/wallpaper")).unwrap();
        std::os::unix::fs::symlink("/etc/shadow", machine.0.join("from/wallpaper")).unwrap();
        assert!(!machine.on().status.success());
        assert!(!machine.0.join("etc/niri-shell/wallpaper").exists());
    }

    #[test]
    fn the_look_is_copied_small_and_known_to_be_current() {
        let machine = Machine::new("look");
        let picture = machine.0.join("nen.png");
        image::RgbImage::from_pixel(2400, 1200, image::Rgb([9, 90, 200])).save(&picture).unwrap();
        let mut config = Config { wallpaper: Some(picture), ..Config::default() };
        config.bar.twelve = true;
        config.outputs.push(Output { name: "DP-1".into(), on: true, scale: 1.0, ..Output::default() });
        let from = machine.0.join("from");
        stage(&config, &from).unwrap();
        let kept = image::ImageReader::open(from.join("wallpaper")).unwrap().with_guessed_format().unwrap();
        assert_eq!(kept.into_dimensions().unwrap(), (960, 480));
        let seen: Config = toml::from_str(&fs::read_to_string(from.join("config.toml")).unwrap()).unwrap();
        assert!(seen.bar.twelve && seen.wallpaper == Some("/etc/niri-shell/wallpaper".into()));
        assert!(fs::read_to_string(from.join("niri.kdl")).unwrap().contains("output \"DP-1\""));
        assert!(!same(&from, &machine.0.join("etc/niri-shell")));
        assert!(machine.on().status.success());
        assert!(same(&from, &machine.0.join("etc/niri-shell")));
        let written = fs::metadata(from.join("wallpaper")).unwrap().modified().unwrap();
        stage(&config, &from).unwrap();
        assert_eq!(fs::metadata(from.join("wallpaper")).unwrap().modified().unwrap(), written);
        image::RgbImage::new(30, 40).save(config.wallpaper.as_ref().unwrap()).unwrap();
        stage(&config, &from).unwrap();
        assert!(!same(&from, &machine.0.join("etc/niri-shell")));
    }
}
