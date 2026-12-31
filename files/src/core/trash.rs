use gtk::glib;
use niri_shell_tongue::say;
use std::{
    ffi::{OsStr, OsString},
    fs::{self, DirBuilder, OpenOptions, Permissions},
    io::{self, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
};

const INFO: &str = ".trashinfo";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub file: PathBuf,
    pub info: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub kept: Kept,
    pub origin: PathBuf,
    pub when: i64,
}

#[derive(Clone, Debug)]
pub struct Bin {
    home: PathBuf,
    tops: Vec<PathBuf>,
    user: u32,
}

impl Bin {
    pub fn at(home: PathBuf, tops: Vec<PathBuf>, user: u32) -> Self {
        Self { home, tops, user }
    }

    pub fn mine() -> Self {
        let user = fs::metadata("/proc/self").map(|me| me.uid()).unwrap_or_default();
        let mounts = fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
        Self::at(glib::user_data_dir().join("Trash"), drives(&mounts), user)
    }

    pub fn put(&self, path: &Path) -> io::Result<Kept> {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let path = parent.canonicalize()?.join(name);
        path.symlink_metadata()?;
        if self.places().iter().any(|(bin, _)| bin.starts_with(&path)) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, say!("The trash cannot go into the trash")));
        }
        match keep(&self.home, &path, &path) {
            Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {}
            done => return done,
        }
        let top = self.tops.iter().filter(|top| path.starts_with(top) && **top != path);
        let top = top.max_by_key(|top| top.as_os_str().len()).ok_or(io::ErrorKind::Unsupported)?;
        let shared = top.join(".Trash");
        let sticky = shared.symlink_metadata().is_ok_and(|meta| meta.is_dir() && meta.mode() & 0o1000 != 0);
        let short = path.strip_prefix(top).unwrap_or(&path);
        if sticky && let Ok(kept) = keep(&shared.join(self.user.to_string()), &path, short) {
            return Ok(kept);
        }
        keep(&top.join(format!(".Trash-{}", self.user)), &path, short)
    }

    pub fn items(&self) -> Vec<Item> {
        self.places().iter().flat_map(|(bin, top)| read(bin, top)).collect()
    }

    pub fn restore(&self, kept: &Kept, to: &Path) -> io::Result<()> {
        if to.symlink_metadata().is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                say!("Something with that name is already there"),
            ));
        }
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&kept.file, to)?;
        fs::remove_file(&kept.info)
    }

    pub fn tidy(&self, until: Option<i64>) -> usize {
        let old = |item: &Item| until.is_none_or(|until| item.when > 0 && item.when <= until);
        let gone = |item: &Item| wipe(&item.kept.file).and_then(|()| fs::remove_file(&item.kept.info)).is_ok();
        self.items().iter().filter(|item| old(item) && gone(item)).count()
    }

    pub fn folders(&self) -> Vec<PathBuf> {
        self.places().into_iter().map(|(bin, _)| bin.join("files")).collect()
    }

    fn places(&self) -> Vec<(PathBuf, PathBuf)> {
        let mut all = vec![(self.home.clone(), PathBuf::from("/"))];
        for top in &self.tops {
            let bins = [top.join(".Trash").join(self.user.to_string()), top.join(format!(".Trash-{}", self.user))];
            all.extend(bins.into_iter().filter(|bin| bin.join("files").is_dir()).map(|bin| (bin, top.clone())));
        }
        all
    }
}

fn drives(mounts: &str) -> Vec<PathBuf> {
    let real = mounts.lines().filter_map(|line| {
        let (left, right) = line.split_once(" - ")?;
        let mut right = right.split(' ');
        let (kind, source) = (right.next()?, right.next()?);
        let place = left.split(' ').nth(4)?.replace("\\040", " ").replace("\\011", "\t");
        let real = source.starts_with("/dev/") || kind.starts_with("nfs") || kind == "cifs";
        (real && place != "/" && !place.starts_with("/boot")).then(|| place.into())
    });
    real.collect()
}

fn keep(bin: &Path, path: &Path, noted: &Path) -> io::Result<Kept> {
    let (files, infos) = (bin.join("files"), bin.join("info"));
    for folder in [&files, &infos] {
        DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    }
    let when = glib::DateTime::now_local().and_then(|now| now.format("%Y-%m-%dT%H:%M:%S"));
    let when = when.map_err(io::Error::other)?;
    let place = glib::Uri::escape_bytes(noted.as_os_str().as_bytes(), Some("/"));
    let text = format!("[Trash Info]\nPath={place}\nDeletionDate={when}\n");
    let name = path.file_name().unwrap_or(OsStr::new("file"));
    for n in 1.. {
        let mut own = name.to_owned();
        if n > 1 {
            own.push(format!(".{n}"));
        }
        let mut info = own.clone();
        info.push(INFO);
        let kept = Kept { file: files.join(&own), info: infos.join(info) };
        if kept.file.symlink_metadata().is_ok() {
            continue;
        }
        match OpenOptions::new().write(true).create_new(true).mode(0o600).open(&kept.info) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            opened => opened?.write_all(text.as_bytes())?,
        }
        return match fs::rename(path, &kept.file) {
            Ok(()) => Ok(kept),
            Err(error) => {
                let _ = fs::remove_file(&kept.info);
                Err(error)
            }
        };
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn read(bin: &Path, top: &Path) -> Vec<Item> {
    let Ok(infos) = fs::read_dir(bin.join("info")) else { return vec![] };
    let items = infos.flatten().filter_map(|entry| {
        let name = entry.file_name();
        let own = OsString::from_vec(name.as_bytes().strip_suffix(INFO.as_bytes())?.to_vec());
        let kept = Kept { file: bin.join("files").join(own), info: entry.path() };
        kept.file.symlink_metadata().ok()?;
        let text = fs::read_to_string(&kept.info).ok()?;
        let line = |key: &str| text.lines().find_map(|line| line.strip_prefix(key));
        let place = glib::Uri::unescape_bytes(line("Path=")?, None).ok()?;
        let when = line("DeletionDate=").and_then(|when| {
            glib::DateTime::from_iso8601(when.trim(), Some(&glib::TimeZone::local())).ok().map(|date| date.to_unix())
        });
        Some(Item { kept, origin: top.join(OsStr::from_bytes(&place)), when: when.unwrap_or_default() })
    });
    items.collect()
}

fn wipe(path: &Path) -> io::Result<()> {
    if !path.symlink_metadata()?.is_dir() {
        return fs::remove_file(path);
    }
    unlock(path);
    for child in fs::read_dir(path)? {
        wipe(&child?.path())?;
    }
    fs::remove_dir(path)
}

pub fn unlock(path: &Path) {
    let Ok(meta) = path.symlink_metadata() else { return };
    if meta.is_dir() && meta.mode() & 0o700 != 0o700 {
        let _ = fs::set_permissions(path, Permissions::from_mode(meta.mode() | 0o700));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scratch::Scratch;
    use std::{fs, os::unix::fs::symlink};

    fn bin(scratch: &Scratch) -> Bin {
        Bin::at(scratch.at("data/Trash"), vec![], 1000)
    }

    #[test]
    fn trashing_moves_the_file_and_notes_where_it_was() {
        let scratch = Scratch::new();
        scratch.write("home/bản nháp 100%.txt", "hi");
        let path = scratch.at("home/bản nháp 100%.txt");
        let kept = bin(&scratch).put(&path).unwrap();
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(&kept.file).unwrap(), "hi");
        let info = fs::read_to_string(&kept.info).unwrap();
        assert!(info.starts_with("[Trash Info]\nPath=/"), "{info}");
        assert!(info.contains("b%E1%BA%A3n%20nh%C3%A1p%20100%25.txt\n"), "{info}");
        let items = bin(&scratch).items();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].origin, path);
        assert!((glib::DateTime::now_local().unwrap().to_unix() - items[0].when).abs() < 5);
    }

    #[test]
    fn two_files_with_one_name_do_not_overwrite_each_other() {
        let scratch = Scratch::new();
        let bin = bin(&scratch);
        for text in ["one", "two", "three"] {
            scratch.write("home/a.txt", text);
            bin.put(&scratch.at("home/a.txt")).unwrap();
        }
        let mut texts: Vec<String> =
            bin.items().iter().map(|item| fs::read_to_string(&item.kept.file).unwrap()).collect();
        texts.sort();
        assert_eq!(texts, ["one", "three", "two"]);
    }

    #[test]
    fn restoring_brings_it_back_and_makes_missing_folders() {
        let scratch = Scratch::new();
        let bin = bin(&scratch);
        scratch.write("home/deep/down/a.txt", "hi");
        let path = scratch.at("home/deep/down/a.txt");
        let kept = bin.put(&path).unwrap();
        fs::remove_dir_all(scratch.at("home/deep")).unwrap();
        bin.restore(&kept, &path).unwrap();
        assert_eq!(scratch.read("home/deep/down/a.txt"), "hi");
        assert!(bin.items().is_empty());
        assert!(!kept.info.exists());
    }

    #[test]
    fn restoring_never_overwrites() {
        let scratch = Scratch::new();
        let bin = bin(&scratch);
        scratch.write("home/a.txt", "old");
        let kept = bin.put(&scratch.at("home/a.txt")).unwrap();
        scratch.write("home/a.txt", "new");
        let error = bin.restore(&kept, &scratch.at("home/a.txt")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(scratch.read("home/a.txt"), "new");
        assert_eq!(bin.items().len(), 1);
    }

    #[test]
    fn a_link_is_trashed_itself_not_what_it_points_to() {
        let scratch = Scratch::new();
        scratch.write("home/real.txt", "hi");
        symlink(scratch.at("home/real.txt"), scratch.at("home/link")).unwrap();
        bin(&scratch).put(&scratch.at("home/link")).unwrap();
        assert!(scratch.has("home/real.txt") && !scratch.has("home/link"));
    }

    #[test]
    fn the_bin_and_its_parents_cannot_go_into_the_bin() {
        let scratch = Scratch::new();
        scratch.write("data/Trash/files/a", "x");
        assert!(bin(&scratch).put(&scratch.at("data")).is_err());
        assert!(bin(&scratch).put(&scratch.at("data/Trash")).is_err());
        assert!(scratch.has("data/Trash/files/a"));
    }

    #[test]
    fn a_drive_keeps_its_own_bin_with_relative_paths() {
        let scratch = Scratch::new();
        scratch.write("usb/.Trash-1000/files/song.mp3", "la");
        scratch.write(
            "usb/.Trash-1000/info/song.mp3.trashinfo",
            "[Trash Info]\nPath=music/song.mp3\nDeletionDate=2026-12-29T10:00:00\n",
        );
        let bin = Bin::at(scratch.at("data/Trash"), vec![scratch.at("usb")], 1000);
        let items = bin.items();
        assert_eq!(items[0].origin, scratch.at("usb/music/song.mp3"));
        assert_eq!(bin.folders(), [scratch.at("data/Trash/files"), scratch.at("usb/.Trash-1000/files")]);
    }
    fn binned(scratch: &Scratch, name: &str, date: &str) {
        scratch.write(&format!("data/Trash/files/{name}/deep/a.txt"), "x");
        let info = format!("[Trash Info]\nPath=/home/{name}\n{date}\n");
        scratch.write(&format!("data/Trash/info/{name}.trashinfo"), &info);
    }

    #[test]
    fn tidying_only_removes_what_is_old_enough() {
        let scratch = Scratch::new();
        for (name, date) in
            [("old", "DeletionDate=2026-11-01T10:00:00"), ("new", "DeletionDate=2026-12-29T10:00:00"), ("odd", "")]
        {
            binned(&scratch, name, date);
        }
        let until = glib::DateTime::from_local(2026, 12, 1, 0, 0, 0.0).unwrap().to_unix();
        assert_eq!(bin(&scratch).tidy(Some(until)), 1);
        assert_eq!(scratch.names("data/Trash/files"), ["new", "odd"]);
        assert_eq!(scratch.names("data/Trash/info"), ["new.trashinfo", "odd.trashinfo"]);
        assert_eq!(bin(&scratch).tidy(None), 2);
        assert!(scratch.names("data/Trash/files").is_empty() && scratch.names("data/Trash/info").is_empty());
    }

    #[test]
    fn tidying_never_follows_a_link_and_opens_locked_folders() {
        let scratch = Scratch::new();
        scratch.write("home/keep/me.txt", "hi");
        binned(&scratch, "old", "DeletionDate=2026-11-01T10:00:00");
        symlink(scratch.at("home/keep"), scratch.at("data/Trash/files/old/link")).unwrap();
        fs::set_permissions(scratch.at("data/Trash/files/old/deep"), Permissions::from_mode(0o500)).unwrap();
        assert_eq!(bin(&scratch).tidy(None), 1);
        assert_eq!(scratch.read("home/keep/me.txt"), "hi");
        assert!(!scratch.has("data/Trash/files/old"));
    }
}
