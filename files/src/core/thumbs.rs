use gtk::{gdk_pixbuf, gio, glib, prelude::*};
use std::{
    collections::HashMap,
    fs::{self, DirBuilder, File, Permissions},
    io::Read,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const FOLDERS: [(&str, i32); 4] = [("normal", 128), ("large", 256), ("x-large", 512), ("xx-large", 1024)];
const PATIENCE: Duration = Duration::from_secs(20);
const ENOUGH: u64 = 16 << 10;

pub fn file_name(uri: &str) -> String {
    let sum = glib::compute_checksum_for_string(glib::ChecksumType::Md5, uri);
    format!("{}.png", sum.unwrap_or_default())
}

pub fn tags(png: &[u8]) -> HashMap<String, String> {
    let mut found = HashMap::new();
    let mut rest = png.get(8..).unwrap_or_default();
    while let Some((head, after)) = rest.split_at_checked(8) {
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let Some((data, after)) = after.split_at_checked(length) else { break };
        if &head[4..] == b"tEXt" {
            let text = String::from_utf8_lossy(data);
            if let Some((key, value)) = text.split_once('\0') {
                found.insert(key.to_owned(), value.to_owned());
            }
        }
        rest = after.get(4..).unwrap_or_default();
    }
    found
}

pub fn find(cache: &Path, uri: &str, modified: i64, pixels: i32) -> Option<PathBuf> {
    let name = file_name(uri);
    let mut paths =
        FOLDERS.iter().filter(|(_, size)| *size >= pixels).map(|(folder, _)| cache.join(folder).join(&name));
    paths.find(|path| {
        let mut start = Vec::new();
        let read = File::open(path).and_then(|file| file.take(ENOUGH).read_to_end(&mut start));
        read.is_ok() && tags(&start).get("Thumb::MTime").is_some_and(|time| time.parse() == Ok(modified))
    })
}

#[derive(Default)]
pub struct Makers {
    by_kind: HashMap<String, String>,
}

impl Makers {
    pub fn load(folders: &[PathBuf]) -> Self {
        let mut by_kind = HashMap::new();
        for entry in folders.iter().filter_map(|folder| fs::read_dir(folder).ok()).flatten().flatten() {
            let file = glib::KeyFile::new();
            if file.load_from_file(entry.path(), glib::KeyFileFlags::NONE).is_err() {
                continue;
            }
            let read = |key| file.string("Thumbnailer Entry", key).ok();
            if read("TryExec").is_some_and(|tool| glib::find_program_in_path(tool.as_str()).is_none()) {
                continue;
            }
            let (Some(exec), Some(kinds)) = (read("Exec"), read("MimeType")) else { continue };
            for kind in kinds.split(';').filter(|kind| !kind.is_empty()) {
                by_kind.entry(kind.to_owned()).or_insert_with(|| exec.to_string());
            }
        }
        Self { by_kind }
    }

    pub fn can(&self, kind: &str) -> bool {
        kind.starts_with("image/") || self.by_kind.contains_key(kind)
    }

    pub fn make(&self, cache: &Path, file: &gio::File, modified: i64, kind: &str, pixels: i32) -> Option<PathBuf> {
        let path = file.path()?;
        let (folder, size) = FOLDERS.iter().find(|(_, size)| *size >= pixels).unwrap_or(&FOLDERS[3]);
        let folder = cache.join(folder);
        DirBuilder::new().recursive(true).mode(0o700).create(&folder).ok()?;
        let small = if kind.starts_with("image/") { picture(&path, *size, kind) } else { None };
        let small = small.or_else(|| self.ask(&path, &file.uri(), kind, *size))?;
        let done = folder.join(file_name(&file.uri()));
        let part = done.with_extension(format!("{}.part", std::process::id()));
        let words = [
            ("tEXt::Thumb::URI", file.uri().to_string()),
            ("tEXt::Thumb::MTime", modified.to_string()),
            ("tEXt::Software", "niri-shell-files".into()),
        ];
        let words: Vec<(&str, &str)> = words.iter().map(|(key, value)| (*key, value.as_str())).collect();
        let kept = small.savev(&part, "png", &words).is_ok()
            && fs::set_permissions(&part, Permissions::from_mode(0o600)).is_ok()
            && fs::rename(&part, &done).is_ok();
        if !kept {
            let _ = fs::remove_file(&part);
        }
        kept.then_some(done)
    }

    fn ask(&self, path: &Path, uri: &str, kind: &str, size: i32) -> Option<gdk_pixbuf::Pixbuf> {
        let exec = self.by_kind.get(kind)?;
        let room = glib::mkdtemp(std::env::temp_dir().join("nsf-anh-XXXXXX"))?;
        let boxed = glib::find_program_in_path("bwrap").is_some();
        let input = if boxed { PathBuf::from("/tmp/in").join(path.file_name()?) } else { path.to_owned() };
        let output = if boxed { PathBuf::from("/tmp/out/o.png") } else { room.join("o.png") };
        let own = if boxed {
            format!("file://{}", glib::Uri::escape_string(input.to_str()?, Some("/"), true))
        } else {
            uri.into()
        };
        let call = words(exec, input.to_str()?, &own, output.to_str()?, size);
        let (tool, rest) = call.split_first()?;
        let mut command = Command::new(if boxed { "bwrap" } else { tool });
        if boxed {
            command.args(["--ro-bind", "/usr", "/usr", "--ro-bind", "/etc", "/etc", "--symlink", "usr/bin", "/bin"]);
            command.args(["--symlink", "usr/lib", "/lib", "--symlink", "usr/lib", "/lib64", "--proc", "/proc"]);
            command.args(["--dev", "/dev", "--tmpfs", "/tmp", "--unshare-all", "--die-with-parent", "--new-session"]);
            command.arg("--ro-bind").arg(path).arg(&input).arg("--bind").arg(&room).arg("/tmp/out");
            command.arg("--").arg(tool);
        }
        command.args(rest).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let made = patient(command).then(|| gdk_pixbuf::Pixbuf::from_file(room.join("o.png")).ok()).flatten();
        let _ = fs::remove_dir_all(&room);
        made
    }
}

fn picture(path: &Path, size: i32, kind: &str) -> Option<gdk_pixbuf::Pixbuf> {
    let fits = gdk_pixbuf::Pixbuf::file_info(path).is_some_and(|(_, width, height)| width <= size && height <= size);
    let load = if fits && !kind.contains("svg") {
        gdk_pixbuf::Pixbuf::from_file(path)
    } else {
        gdk_pixbuf::Pixbuf::from_file_at_scale(path, size, size, true)
    };
    load.ok().map(|picture| picture.apply_embedded_orientation().unwrap_or(picture))
}

fn patient(mut command: Command) -> bool {
    let Ok(mut child) = command.spawn() else { return false };
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

pub fn words(exec: &str, input: &str, uri: &str, output: &str, pixels: i32) -> Vec<String> {
    let parts = glib::shell_parse_argv(exec).unwrap_or_default();
    let fill = |part: &std::ffi::OsString| {
        let part = part.to_string_lossy();
        let mut text = String::new();
        let mut letters = part.chars();
        while let Some(letter) = letters.next() {
            match (letter, if letter == '%' { letters.next() } else { None }) {
                ('%', Some('i')) => text.push_str(input),
                ('%', Some('u')) => text.push_str(uri),
                ('%', Some('o')) => text.push_str(output),
                ('%', Some('s')) => text.push_str(&pixels.to_string()),
                ('%', Some(other)) => text.push(other),
                (letter, _) => text.push(letter),
            }
        }
        text
    };
    parts.iter().map(fill).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scratch::Scratch;

    fn picture(path: &Path, width: i32, height: i32) {
        let picture = gdk_pixbuf::Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, true, 8, width, height).unwrap();
        picture.fill(0x33aa55ff);
        picture.savev(path, "png", &[]).unwrap();
    }

    #[test]
    fn names_follow_the_shared_standard() {
        assert_eq!(file_name("file:///home/jens/photos/me.png"), "c6ee772d9e49320e97ec29a7eb5b1697.png");
    }

    #[test]
    fn makes_a_picture_other_apps_can_reuse() {
        let scratch = Scratch::new();
        let path = scratch.at("ảnh.png");
        picture(&path, 1000, 500);
        let file = gio::File::for_path(&path);
        let cache = scratch.at("thumbnails");
        let made = Makers::default().make(&cache, &file, 1234, "image/png", 200).unwrap();
        assert_eq!(made, cache.join("large").join(file_name(&file.uri())));
        let small = gdk_pixbuf::Pixbuf::from_file(&made).unwrap();
        assert_eq!((small.width(), small.height()), (256, 128));
        let tags = tags(&fs::read(&made).unwrap());
        assert_eq!(tags.get("Thumb::URI").map(String::as_str), Some(file.uri().as_str()));
        assert_eq!(tags.get("Thumb::MTime").map(String::as_str), Some("1234"));
        assert_eq!(find(&cache, &file.uri(), 1234, 200), Some(made.clone()));
        assert_eq!(find(&cache, &file.uri(), 1234, 64), Some(made));
        assert_eq!(find(&cache, &file.uri(), 1234, 400), None);
        assert_eq!(find(&cache, &file.uri(), 9999, 200), None);
    }

    #[test]
    fn small_pictures_are_not_blown_up_and_broken_ones_are_refused() {
        let scratch = Scratch::new();
        picture(&scratch.at("dot.png"), 20, 10);
        let made = Makers::default().make(&scratch.at("t"), &scratch.gio("dot.png"), 1, "image/png", 100).unwrap();
        let small = gdk_pixbuf::Pixbuf::from_file(made).unwrap();
        assert_eq!((small.width(), small.height()), (20, 10));
        let bad = scratch.write("bad.png", "not a picture");
        assert_eq!(Makers::default().make(&scratch.at("t"), &bad, 1, "image/png", 100), None);
    }

    #[test]
    fn reads_the_installed_makers() {
        let scratch = Scratch::new();
        scratch.write(
            "a/v.thumbnailer",
            "[Thumbnailer Entry]\nTryExec=sh\nExec=sh -s %s %i %o\nMimeType=video/mp4;x/y;\n",
        );
        scratch.write("a/gone.thumbnailer", "[Thumbnailer Entry]\nTryExec=khong-co-lenh-nay\nExec=z\nMimeType=a/b;\n");
        let makers = Makers::load(&[scratch.at("a"), scratch.at("missing")]);
        assert!(makers.can("video/mp4") && makers.can("x/y") && makers.can("image/png"));
        assert!(!makers.can("a/b") && !makers.can("text/plain"));
    }

    #[test]
    fn odd_file_names_stay_one_word() {
        let got = words("tool -s %s -i %i --uri=%u -o %o 100%%", "/a/b c;rm.mp4", "file:///x", "/t/o.png", 256);
        assert_eq!(got, ["tool", "-s", "256", "-i", "/a/b c;rm.mp4", "--uri=file:///x", "-o", "/t/o.png", "100%"]);
    }
}
