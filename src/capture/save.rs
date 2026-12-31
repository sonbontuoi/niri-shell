use crate::system::{ask, new_file as new, sound_file, words};
use std::{
    fs::File,
    path::PathBuf,
    process::{Command, Stdio},
};
use tiny_skia::Pixmap;

fn new_file() -> Result<PathBuf, String> {
    new("PICTURES", "Screenshots", "Screenshot from", "png")
}

pub fn shutter() {
    if let Some(file) = sound_file("screen-capture") {
        let list = words(&["pw-play", "--media-role", "Notification"]);
        let _ = Command::new(&list[0]).args(&list[1..]).arg(file).stdin(Stdio::null()).spawn();
    }
}

pub fn keep(picture: &Pixmap) -> Result<(), String> {
    let path = new_file()?;
    let bytes = picture.encode_png().map_err(|error| error.to_string())?;
    std::fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    let file = File::open(&path).map_err(|error| error.to_string())?;
    let copied = Command::new("wl-copy").args(["-t", "image/png"]).stdin(file).status();
    copied.map(drop).map_err(|error| format!("wl-copy: {error}"))
}

pub fn pick() -> Result<Option<u64>, String> {
    let picked = ask(&["niri", "msg", "-j", "pick-window"]).ok_or("niri did not let a window be picked")?;
    Ok(serde_json::from_str::<serde_json::Value>(&picked).unwrap_or_default()["id"].as_u64())
}

pub fn window(id: u64) -> Result<(), String> {
    let path = new_file()?;
    let order =
        ["niri", "msg", "action", "screenshot-window", "--id", &id.to_string(), "--path", &path.to_string_lossy()];
    shutter();
    ask(&order).map(drop).ok_or_else(|| "niri could not capture the window".to_owned())
}
