use super::save;
use gtk::{gio, prelude::*};
use std::path::PathBuf;

pub struct Stars {
    path: PathBuf,
    files: Vec<gio::File>,
}

impl Stars {
    pub fn load(path: PathBuf) -> Self {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        Self { files: text.lines().filter(|line| line.contains(":/")).map(gio::File::for_uri).collect(), path }
    }

    pub fn files(&self) -> &[gio::File] {
        &self.files
    }

    pub fn has(&self, file: &gio::File) -> bool {
        self.files.iter().any(|kept| kept.equal(file))
    }

    pub fn set(&mut self, files: &[gio::File], on: bool) {
        self.files.retain(|kept| !files.iter().any(|file| file.equal(kept)));
        if on {
            self.files.extend_from_slice(files);
        }
        self.write();
    }

    pub fn moved(&mut self, from: &gio::File, to: &gio::File) -> bool {
        let mut any = false;
        for kept in &mut self.files {
            let new = if kept.equal(from) {
                to.clone()
            } else if let Some(rest) = from.relative_path(kept) {
                to.resolve_relative_path(rest)
            } else {
                continue;
            };
            *kept = new;
            any = true;
        }
        if any {
            self.write();
        }
        any
    }

    fn write(&self) {
        let text: String = self.files.iter().map(|file| format!("{}\n", file.uri())).collect();
        if let Err(error) = save(&self.path, &text) {
            eprintln!("could not save the starred files: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scratch::Scratch;

    #[test]
    fn stars_survive_a_restart_and_follow_moves() {
        let scratch = Scratch::new();
        let path = scratch.at("data/starred");
        let mut stars = Stars::load(path.clone());
        assert!(stars.files().is_empty());
        stars.set(&[scratch.gio("a b"), scratch.gio("folder/deep")], true);
        stars.set(&[scratch.gio("a b")], true);
        assert_eq!(Stars::load(path.clone()).files().len(), 2);
        assert!(stars.moved(&scratch.gio("folder"), &scratch.gio("renamed")));
        assert!(!stars.moved(&scratch.gio("nothing"), &scratch.gio("x")));
        stars.set(&[scratch.gio("a b")], false);
        let again = Stars::load(path);
        assert!(again.has(&scratch.gio("renamed/deep")) && !again.has(&scratch.gio("a b")));
    }
}
