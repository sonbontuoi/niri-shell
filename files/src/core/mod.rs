pub mod archive;
pub mod clip;
pub mod columns;
pub mod facts;
pub mod format;
pub mod history;
pub mod marks;
pub mod names;
pub mod order;
pub mod place;
pub mod prefs;
pub mod read;
pub mod rename;
pub mod search;
pub mod stars;
pub mod thumbs;
pub mod trash;

use gtk::{gio, glib, prelude::*};
use std::path::Path;

pub fn save(path: &Path, text: &str) -> Result<(), glib::Error> {
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let file = gio::File::for_path(path);
    file.replace_contents(text.as_bytes(), None, false, gio::FileCreateFlags::NONE, gio::Cancellable::NONE)?;
    Ok(())
}

pub fn kind_of(file: &gio::File) -> Option<gio::FileType> {
    let info = file.query_info("standard::type", gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS, gio::Cancellable::NONE);
    info.ok().map(|info| info.file_type())
}

#[cfg(test)]
pub mod scratch {
    use gtk::{gio, prelude::*};
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::atomic::{AtomicU32, Ordering},
    };

    pub struct Scratch(pub PathBuf);

    impl Scratch {
        pub fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let name = format!("nsf-thu-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
            let path = std::env::temp_dir().join(name);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        pub fn at(&self, path: &str) -> PathBuf {
            self.0.join(path)
        }

        pub fn gio(&self, path: &str) -> gio::File {
            gio::File::for_path(self.at(path))
        }

        pub fn write(&self, path: &str, text: &str) -> gio::File {
            let place = self.at(path);
            fs::create_dir_all(place.parent().unwrap()).unwrap();
            fs::write(&place, text).unwrap();
            gio::File::for_path(place)
        }

        pub fn folder(&self, path: &str) -> gio::File {
            fs::create_dir_all(self.at(path)).unwrap();
            self.gio(path)
        }

        pub fn read(&self, path: &str) -> String {
            fs::read_to_string(self.at(path)).unwrap_or_else(|_| "<none>".into())
        }

        pub fn has(&self, path: &str) -> bool {
            self.at(path).symlink_metadata().is_ok()
        }

        pub fn names(&self, path: &str) -> Vec<String> {
            list(&self.at(path))
        }
    }

    pub fn list(path: &Path) -> Vec<String> {
        let items = fs::read_dir(path).map(|items| items.flatten().collect::<Vec<_>>()).unwrap_or_default();
        let mut names: Vec<String> = items.iter().map(|item| item.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    pub fn path(file: &gio::File) -> PathBuf {
        file.path().unwrap()
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
