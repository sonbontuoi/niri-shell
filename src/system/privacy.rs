use super::{Words, ask, beside, gsettings, tell, words};
use serde_json::Value;
use std::{path::PathBuf, thread, time::Duration};

const SCHEMA: &str = "org.gnome.desktop.privacy";
const REMEMBER: &str = "remember-recent-files";
const TIDY: &str = "remove-old-trash-files";
const AGE: &str = "old-files-age";
const BIN: &str = "niri-shell-files";
const DEVICES: &str = "devices";
const SCREENS: &str = "screencast";
const SETTLED: Duration = Duration::from_secs(120);
const ROUND: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    pub device: String,
    pub app: String,
    pub on: bool,
}

fn granted(device: &str, said: &str) -> Vec<Grant> {
    let said: Value = serde_json::from_str(said).unwrap_or_default();
    let apps = said["data"][0].as_object().into_iter().flatten().filter(|(app, _)| !app.is_empty());
    let grant =
        |(app, held): (&String, &Value)| Grant { device: device.into(), app: app.clone(), on: held[0] == "yes" };
    let mut all: Vec<Grant> = apps.map(grant).collect();
    all.sort_by(|a, b| a.app.cmp(&b.app));
    all
}

fn listed(said: &str) -> Vec<String> {
    let said: Value = serde_json::from_str(said).unwrap_or_default();
    let names = said["data"][0].as_array().into_iter().flatten();
    names.filter_map(|name| name.as_str().map(str::to_owned)).collect()
}

fn due(tidy: &str, age: &str) -> Option<u32> {
    let days: u32 = age.trim_start_matches("uint32 ").parse().ok()?;
    (tidy == "true").then_some(days.max(1))
}

fn store(call: &[&str]) -> Words {
    let place = "/org/freedesktop/impl/portal/PermissionStore";
    let name = "org.freedesktop.impl.portal.PermissionStore";
    words(&[&["busctl", "--user", "-j", "call", name, place, name], call].concat())
}

fn told(call: &[&str]) -> String {
    let call = store(call);
    ask(&call.iter().map(String::as_str).collect::<Vec<_>>()).unwrap_or_default()
}

fn set(key: &str, value: &str) -> Words {
    words(&["gsettings", "set", SCHEMA, key, value])
}

pub fn remember(on: bool) -> Words {
    set(REMEMBER, &on.to_string())
}

pub fn tidy(on: bool) -> Words {
    set(TIDY, &on.to_string())
}

pub fn age(days: u32) -> Words {
    set(AGE, &days.to_string())
}

pub fn allow(grant: &Grant) -> Words {
    let held = if grant.on { "yes" } else { "no" };
    store(&["SetPermission", "sbssas", DEVICES, "true", &grant.device, &grant.app, "1", held])
}

pub fn empty_trash() -> Result<(), String> {
    tell(&[beside(BIN), "--empty-trash".into()])
}

pub fn forget_screens() -> Result<(), String> {
    let screens = listed(&told(&["List", "s", SCREENS]));
    screens.iter().try_for_each(|id| tell(&store(&["Delete", "ss", SCREENS, id])))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Privacy {
    pub remember: bool,
    pub recent: usize,
    pub trash: usize,
    pub tidy: bool,
    pub days: u32,
    pub screens: usize,
    pub grants: Vec<Grant>,
}

fn recent() -> usize {
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share");
    let data = std::env::var_os("XDG_DATA_HOME").map_or_else(home, PathBuf::from);
    std::fs::read_to_string(data.join("recently-used.xbel")).unwrap_or_default().matches("<bookmark ").count()
}

pub fn read() -> Option<Privacy> {
    let age = gsettings(SCHEMA, AGE);
    let devices = listed(&told(&["List", "s", DEVICES]));
    Some(Privacy {
        remember: gsettings(SCHEMA, REMEMBER) != "false",
        recent: recent(),
        trash: ask(&[&beside(BIN), "--trash"]).and_then(|said| said.trim().parse().ok()).unwrap_or(0),
        tidy: gsettings(SCHEMA, TIDY) == "true",
        days: due("true", &age).unwrap_or(30),
        screens: listed(&told(&["List", "s", SCREENS])).len(),
        grants: devices.iter().flat_map(|id| granted(id, &told(&["Lookup", "ss", DEVICES, id]))).collect(),
    })
}

pub fn keep_the_bin_tidy() {
    thread::spawn(|| {
        thread::sleep(SETTLED);
        loop {
            if let Some(days) = due(&gsettings(SCHEMA, TIDY), &gsettings(SCHEMA, AGE))
                && let Err(error) = tell(&[beside(BIN), "--tidy-trash".into(), days.to_string()])
            {
                eprintln!("niri-shell: trash: {error}");
            }
            thread::sleep(ROUND);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_permissions_become_switches() {
        let said = r#"{"type":"a{sas}v","data":[{"org.gnome.Snapshot":["yes"],"b.App":["no"],"":["yes"]},{"type":"y","data":0}]}"#;
        let grant = |app: &str, on| Grant { device: "camera".into(), app: app.into(), on };
        assert_eq!(granted("camera", said), [grant("b.App", false), grant("org.gnome.Snapshot", true)]);
        assert!(granted("camera", "Call failed: No entry").is_empty());
    }

    #[test]
    fn names_are_read_from_the_store() {
        assert_eq!(listed(r#"{"type":"as","data":[["camera","microphone"]]}"#), ["camera", "microphone"]);
        assert!(listed("").is_empty());
    }

    #[test]
    fn the_bin_is_tidied_only_when_asked_and_never_the_same_day() {
        assert_eq!(due("false", "uint32 30"), None);
        assert_eq!(due("true", "uint32 30"), Some(30));
        assert_eq!(due("true", "uint32 0"), Some(1));
        assert_eq!(due("true", ""), None);
    }
}
