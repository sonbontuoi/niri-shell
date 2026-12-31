pub mod about;
pub mod address;
pub mod bluetooth;
pub mod brightness;
pub mod hotspot;
pub mod keylight;
pub mod level;
pub mod look;
pub mod network;
pub mod power;
pub mod privacy;
pub mod region;
pub mod sound;
pub mod time;
pub mod traffic;
pub mod users;
pub mod vpn;

use niri_shell_tongue::{say, word};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
};

pub type Words = Vec<String>;

pub fn words(list: &[&str]) -> Words {
    list.iter().map(|word| word.to_string()).collect()
}

pub fn tied(list: &[&str]) -> Words {
    words(&[&["setpriv", "--pdeathsig", "TERM"], list].concat())
}

pub fn beside(program: &str) -> String {
    let own = std::env::current_exe().unwrap_or_default();
    own.with_file_name(program).to_string_lossy().trim_end_matches(" (deleted)").to_owned()
}

fn command(words: &[String]) -> Command {
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]).env("LC_ALL", "C.UTF-8").stdin(Stdio::null());
    command
}

pub fn ask(list: &[&str]) -> Option<String> {
    let answer = command(&words(list)).output().ok()?;
    answer.status.success().then(|| String::from_utf8_lossy(&answer.stdout).into_owned())
}

pub fn gsettings(schema: &str, key: &str) -> String {
    ask(&["gsettings", "get", schema, key]).unwrap_or_default().trim().trim_matches('\'').to_owned()
}

pub fn sound_file(name: &str) -> Option<PathBuf> {
    let theme = gsettings("org.gnome.desktop.sound", "theme-name");
    let file = |theme: &str| PathBuf::from(format!("/usr/share/sounds/{theme}/stereo/{name}.oga"));
    [theme.as_str(), "freedesktop"].map(file).into_iter().find(|file| file.exists())
}

pub fn new_file(place: &str, folder: &str, name: &str, kind: &str) -> Result<PathBuf, String> {
    let said = |list: &[&str]| ask(list).map(|text| text.trim().to_owned()).filter(|text| !text.is_empty());
    let home = said(&["xdg-user-dir", place]).ok_or_else(|| format!("could not find the {place} folder"))?;
    let time = said(&["date", "+%Y-%m-%d %H-%M-%S"]).ok_or("could not read the time")?;
    let dir = PathBuf::from(home).join(folder);
    std::fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let file = |extra: &str| dir.join(format!("{name} {time}{extra}.{kind}"));
    let files = std::iter::once(file("")).chain((2..100).map(|n| file(&format!("-{n}"))));
    files.into_iter().find(|path| !path.exists()).ok_or_else(|| "the file name is taken".to_owned())
}

pub fn tell(words: &[String]) -> Result<(), String> {
    let answer = command(words).output().map_err(|error| format!("{}: {error}", words[0]))?;
    if answer.status.success() {
        return Ok(());
    }
    Err(reason(&answer.stderr, &answer.stdout))
}

fn reason(stderr: &[u8], stdout: &[u8]) -> String {
    let said = [stderr, stdout].map(|text| String::from_utf8_lossy(text).trim().to_owned());
    let last = said
        .iter()
        .find_map(|text| text.lines().rfind(|line| !line.starts_with("Hint: ")))
        .unwrap_or(say!("unknown error"));
    plain_error(last)
}

fn plain_error(error: &str) -> String {
    if was_refused(error) { say(REFUSED) } else { error.trim_start_matches("Error: ") }.to_owned()
}

const REFUSED: &str = word!("Nothing was changed, this needs an administrator\u{2019}s password");

fn was_refused(error: &str) -> bool {
    let error = error.to_lowercase();
    ["authentication required", "access denied", "not authorized", "permission denied"]
        .iter()
        .any(|told| error.contains(told))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_told_in_plain_words() {
        assert!(was_refused("Failed to set time zone: Interactive authentication required."));
        assert!(was_refused("Failed to set ntp: Access denied") && was_refused("Call failed: Not authorized"));
        assert!(!was_refused("Failed to set time zone: Invalid or not installed time zone"));
    }

    #[test]
    fn a_hint_for_the_log_is_not_the_reason() {
        let said = "Error: Connection activation failed: No secrets\nHint: use 'journalctl -xe' to get more details.\n";
        assert_eq!(reason(said.as_bytes(), b""), "Connection activation failed: No secrets");
        assert_eq!(reason(b"", b"one\ntwo\n"), "two");
    }

    #[test]
    fn a_listener_ends_with_whoever_started_it() {
        use std::{io::Read, process::Command, process::Stdio, time::Duration};
        let order = format!("{} & echo $!; wait", tied(&["sleep", "60"]).join(" "));
        let mut parent = Command::new("sh").args(["-c", &order]).stdout(Stdio::piped()).spawn().unwrap();
        let mut said = [0; 32];
        let size = parent.stdout.take().unwrap().read(&mut said).unwrap();
        let child = format!("/proc/{}/comm", String::from_utf8_lossy(&said[..size]).trim());
        let name = || std::fs::read_to_string(&child).unwrap_or_default();
        let wait_for = |name_now: &str| {
            (0..100).any(|_| {
                std::thread::sleep(Duration::from_millis(10));
                name().trim() == name_now
            })
        };
        assert!(wait_for("sleep"));
        parent.kill().unwrap();
        parent.wait().unwrap();
        assert!(wait_for(""), "còn sống sau khi cha đã tắt");
    }
}
