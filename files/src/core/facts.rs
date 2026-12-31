use super::trash::Kept;
use gtk::{gio, glib, prelude::*};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Facts {
    pub file: gio::File,
    pub name: String,
    pub key: glib::FilenameCollationKey,
    pub folder: bool,
    pub size: u64,
    pub count: Option<u32>,
    pub modified: i64,
    pub accessed: i64,
    pub created: i64,
    pub owner: String,
    pub group: String,
    pub mode: Option<u32>,
    pub kind: String,
    pub icons: Vec<String>,
    pub hidden: bool,
    pub link: bool,
    pub place: String,
    pub stamp: i64,
    pub rank: i64,
    pub kept: Option<Kept>,
    pub origin: Option<PathBuf>,
}

pub const WANTED: &str = "standard::name,standard::display-name,standard::type,standard::size,standard::icon,\
standard::fast-content-type,standard::is-hidden,standard::is-backup,standard::is-symlink,standard::target-uri,\
time::modified,time::access,time::created,owner::user,owner::group,unix::mode";

const VAGUE: &str = "application/octet-stream";

impl Facts {
    pub fn read(file: gio::File, info: &gio::FileInfo) -> Self {
        let name = info.display_name().to_string();
        let folder = matches!(info.file_type(), gio::FileType::Directory | gio::FileType::Mountable);
        let file = match info.attribute_string("standard::target-uri") {
            Some(target) if !file.is_native() => gio::File::for_uri(&target),
            _ => file,
        };
        let time = |key| i64::try_from(info.attribute_uint64(key)).unwrap_or_default();
        let word = |key| info.attribute_string(key).map(|word| word.to_string()).unwrap_or_default();
        let icon = info.icon().and_downcast::<gio::ThemedIcon>();
        let kind = info.attribute_string("standard::fast-content-type").map(|kind| kind.to_string());
        Self {
            file,
            key: glib::FilenameCollationKey::from(&name),
            folder,
            size: if folder { 0 } else { u64::try_from(info.size()).unwrap_or_default() },
            count: None,
            modified: time("time::modified"),
            accessed: time("time::access"),
            created: time("time::created"),
            owner: word("owner::user"),
            group: word("owner::group"),
            mode: info.has_attribute("unix::mode").then(|| info.attribute_uint32("unix::mode")),
            kind: kind.unwrap_or_else(|| if folder { "inode/directory".into() } else { VAGUE.into() }),
            icons: icon.map(|icon| icon.names().iter().map(ToString::to_string).collect()).unwrap_or_default(),
            hidden: info.boolean("standard::is-hidden") || info.boolean("standard::is-backup"),
            link: info.boolean("standard::is-symlink"),
            place: String::new(),
            stamp: 0,
            rank: 0,
            kept: None,
            origin: None,
            name,
        }
    }

    pub fn ask(file: &gio::File) -> Option<Self> {
        let info = file.query_info(WANTED, gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE);
        let info = info
            .or_else(|_| file.query_info(WANTED, gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS, gio::Cancellable::NONE));
        info.ok().map(|info| Self::read(file.clone(), &info))
    }

    pub fn vague(&self) -> bool {
        !self.folder && self.size > 0 && self.kind == VAGUE
    }

    #[cfg(test)]
    pub fn sample(name: &str, folder: bool, size: u64, modified: i64, kind: &str) -> Self {
        Self {
            file: gio::File::for_path(format!("/khong-co/{name}")),
            name: name.into(),
            key: glib::FilenameCollationKey::from(name),
            folder,
            size: if folder { 0 } else { size },
            count: folder.then_some(size as u32),
            modified,
            accessed: 0,
            created: 0,
            owner: String::new(),
            group: String::new(),
            mode: None,
            kind: kind.into(),
            icons: vec![],
            hidden: name.starts_with('.'),
            link: false,
            place: String::new(),
            stamp: modified,
            rank: 0,
            kept: None,
            origin: None,
        }
    }
}
