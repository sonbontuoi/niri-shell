use super::names;
use gtk::{gio, glib, prelude::*};
use niri_shell_tongue::{say, word};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

pub const KINDS: [(&str, &str); 4] = [(".zip", "ZIP"), (".tar.xz", "TAR.XZ"), (".7z", "7Z"), (".tar.gz", "TAR.GZ")];
const TOOL: &str = "bsdtar";
const NO_PASSWORD: &str = "?";
const NOR_THESE: [&str; 2] = ["!", "%"];
const LOCKED_OUT: &str = word!("The archive needs a password");
const OPENS: [&str; 26] = [
    "application/zip",
    "application/x-zip-compressed",
    "application/x-7z-compressed",
    "application/x-tar",
    "application/gzip",
    "application/x-gzip",
    "application/x-compressed-tar",
    "application/x-xz-compressed-tar",
    "application/x-bzip-compressed-tar",
    "application/x-bzip2-compressed-tar",
    "application/x-zstd-compressed-tar",
    "application/x-lzma-compressed-tar",
    "application/x-lzip-compressed-tar",
    "application/x-tarz",
    "application/x-cpio",
    "application/x-xar",
    "application/x-lha",
    "application/x-rar",
    "application/vnd.rar",
    "application/x-iso9660-image",
    "application/x-cd-image",
    "application/vnd.efi.iso",
    "application/x-archive",
    "application/x-rpm",
    "application/vnd.debian.binary-package",
    "application/x-deb",
];

pub fn available() -> bool {
    glib::find_program_in_path(TOOL).is_some()
}

pub fn opens(kind: &str) -> bool {
    OPENS.contains(&kind)
}

fn run(mut command: Command, cancel: &gio::Cancellable) -> Result<(), String> {
    let stopped = || Err(say!("Stopped").to_owned());
    if cancel.is_cancelled() {
        return stopped();
    }
    command.env("LC_ALL", "C.UTF-8").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let mut pipe = child.stderr.take().ok_or(say!("No error pipe"))?;
    let reader = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = pipe.read_to_end(&mut text);
        String::from_utf8_lossy(&text).into_owned()
    });
    let status = loop {
        if cancel.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return stopped();
        }
        match child.try_wait().map_err(|error| error.to_string())? {
            Some(status) => break status,
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let said = reader.join().unwrap_or_default();
    let reason = said.lines().next().unwrap_or(say!("The archive could not be read"));
    let reason = reason.trim_start_matches("bsdtar: ");
    if status.success() {
        Ok(())
    } else if said.contains("assphrase") {
        Err(say(LOCKED_OUT).into())
    } else {
        Err(reason.into())
    }
}

pub fn pack(files: &[PathBuf], target: &Path, cancel: &gio::Cancellable) -> Result<(), String> {
    if target.symlink_metadata().is_ok() {
        return Err(say!("Something with that name is already there").into());
    }
    let mut command = Command::new(TOOL);
    command.arg("-a").arg("-c").arg("-f").arg(target);
    for file in files {
        let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else { continue };
        let odd = name.as_encoded_bytes().starts_with(b"-") || name.as_encoded_bytes().starts_with(b"@");
        command.arg("-C").arg(folder).arg(if odd { Path::new(".").join(name) } else { name.into() });
    }
    run(command, cancel).inspect_err(|_| drop(fs::remove_file(target)))
}

pub fn unpack(archive: &Path, into: &Path, cancel: &gio::Cancellable) -> Result<PathBuf, String> {
    let room = glib::mkdtemp(into.join(".giai-nen-XXXXXX")).ok_or(say!("This folder cannot be written to"))?;
    let mut command = Command::new(TOOL);
    command.arg("-x").arg("-f").arg(archive).arg("-C").arg(&room).args(["--passphrase", NO_PASSWORD]);
    let done =
        run(command, cancel).map_err(|reason| if locked(archive, cancel) { say(LOCKED_OUT).into() } else { reason });
    let done = done.and_then(|()| settle(archive, into, &room).map_err(|error| error.to_string()));
    if room.exists() {
        let _ = fs::remove_dir_all(&room);
    }
    done
}

fn locked(archive: &Path, cancel: &gio::Cancellable) -> bool {
    NOR_THESE.iter().any(|word| {
        let mut command = Command::new(TOOL);
        command.arg("-x").arg("-O").arg("-f").arg(archive).args(["--passphrase", word]);
        run(command, cancel).is_err_and(|reason| reason == say(LOCKED_OUT))
    })
}

fn settle(archive: &Path, into: &Path, room: &Path) -> std::io::Result<PathBuf> {
    let inside: Vec<PathBuf> = fs::read_dir(room)?.flatten().map(|entry| entry.path()).collect();
    let taken = |name: &str| into.join(name).symlink_metadata().is_ok();
    let (from, name, folder) = match &inside[..] {
        [one] => (one.as_path(), one.file_name(), one.is_dir()),
        _ => (room, archive.file_name(), false),
    };
    let name = name.map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let name = match inside.len() {
        1 => names::spare(&name, folder, taken),
        _ => names::spare(names::split(&name, false).0, true, taken),
    };
    let to = into.join(name);
    if inside.len() != 1 {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(room, fs::Permissions::from_mode(0o755))?;
    }
    fs::rename(from, &to)?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scratch::Scratch;
    use std::os::unix::fs::symlink;

    const LOCKED: &str = "504b0304140009000800ee2e9e5d00000000000000000000000005002000612e74787475780b000104e803000004e803000055540d0007613a346b613a346b613a346b102b11d2cf97ba4fee7af2bfb4f5dfe3e3504b0708f1866c7a1100000003000000504b01021403140009000800ee2e9e5df1866c7a1100000003000000050018000000000000000000a48100000000612e74787475780b000104e803000004e80300005554050001613a346b504b050600000000010001004b000000640000000000";

    fn go() -> gio::Cancellable {
        gio::Cancellable::new()
    }

    #[test]
    fn packs_and_unpacks_every_kind() {
        let scratch = Scratch::new();
        scratch.write("in/việc/a.txt", "one");
        scratch.write("in/-odd name", "two");
        scratch.write("in/@at", "three");
        let files = [scratch.at("in/việc"), scratch.at("in/-odd name"), scratch.at("in/@at")];
        for (end, _) in KINDS {
            let target = scratch.at(&format!("out/pack{end}"));
            fs::create_dir_all(scratch.at("out")).unwrap();
            pack(&files, &target, &go()).unwrap();
            let made = unpack(&target, &scratch.at("out"), &go()).unwrap();
            assert_eq!(made, scratch.at("out/pack"), "{end}");
            assert_eq!(scratch.read("out/pack/việc/a.txt"), "one");
            assert_eq!(scratch.read("out/pack/-odd name"), "two");
            assert_eq!(scratch.read("out/pack/@at"), "three");
            fs::remove_dir_all(scratch.at("out")).unwrap();
        }
    }

    #[test]
    fn one_item_inside_comes_out_alone_with_a_free_name() {
        let scratch = Scratch::new();
        scratch.write("in/a.txt", "one");
        pack(&[scratch.at("in/a.txt")], &scratch.at("in/x.zip"), &go()).unwrap();
        assert_eq!(unpack(&scratch.at("in/x.zip"), &scratch.at("in"), &go()).unwrap(), scratch.at("in/a (1).txt"));
        assert_eq!(scratch.names("in"), ["a (1).txt", "a.txt", "x.zip"]);
    }

    #[test]
    fn a_broken_archive_leaves_nothing_behind() {
        let scratch = Scratch::new();
        scratch.write("in/x.zip", "not a zip");
        assert!(unpack(&scratch.at("in/x.zip"), &scratch.at("in"), &go()).is_err());
        assert_eq!(scratch.names("in"), ["x.zip"]);
    }

    #[test]
    fn cancelling_removes_the_half_made_archive() {
        let scratch = Scratch::new();
        scratch.write("in/a.txt", "one");
        let cancel = go();
        cancel.cancel();
        assert!(pack(&[scratch.at("in/a.txt")], &scratch.at("in/x.zip"), &cancel).is_err());
        assert_eq!(scratch.names("in"), ["a.txt"]);
    }

    #[test]
    fn nothing_escapes_the_folder() {
        let scratch = Scratch::new();
        scratch.folder("safe");
        scratch.folder("outside");
        scratch.folder("in");
        symlink(scratch.at("outside"), scratch.at("in/door")).unwrap();
        let tar = |args: &[&str]| {
            assert!(Command::new("bsdtar").args(args).current_dir(scratch.at("in")).status().unwrap().success())
        };
        tar(&["-cf", "../evil.tar", "door"]);
        fs::remove_file(scratch.at("in/door")).unwrap();
        scratch.write("in/door/bad.txt", "bad");
        tar(&["-rf", "../evil.tar", "door/bad.txt"]);
        let _ = unpack(&scratch.at("evil.tar"), &scratch.at("safe"), &go());
        assert!(scratch.names("outside").is_empty());
    }

    #[test]
    fn a_locked_archive_says_so_instead_of_waiting_for_the_keyboard() {
        let scratch = Scratch::new();
        scratch.write("in/a.txt", "one");
        let lock = ["-a", "-cf", "x.zip", "--options", "zip:encryption=traditional", "--passphrase", "abc", "a.txt"];
        assert!(Command::new("bsdtar").args(lock).current_dir(scratch.at("in")).status().unwrap().success());
        let said = unpack(&scratch.at("in/x.zip"), &scratch.at("in"), &go()).unwrap_err();
        assert_eq!(said, "The archive needs a password");
        assert_eq!(scratch.names("in"), ["a.txt", "x.zip"]);
    }

    #[test]
    fn a_locked_archive_that_takes_the_wrong_password_still_says_so() {
        let scratch = Scratch::new();
        let bytes: Vec<u8> =
            (0..LOCKED.len()).step_by(2).map(|at| u8::from_str_radix(&LOCKED[at..at + 2], 16).unwrap()).collect();
        fs::create_dir_all(scratch.at("in")).unwrap();
        fs::write(scratch.at("in/x.zip"), bytes).unwrap();
        let said = unpack(&scratch.at("in/x.zip"), &scratch.at("in"), &go()).unwrap_err();
        assert_eq!(said, "The archive needs a password");
        assert_eq!(scratch.names("in"), ["x.zip"]);
    }

    #[test]
    fn knows_archives() {
        assert!(opens("application/zip") && opens("application/x-7z-compressed") && !opens("text/plain"));
    }
}
