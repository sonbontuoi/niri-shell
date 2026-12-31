use super::{
    Done,
    transfer::{Worker, children, is_precious, title},
};
use crate::core::{archive, history::Step, kind_of, names, rename, trash};
use gtk::{gio, glib, prelude::*};
use niri_shell_tongue::{say, word};
use std::path::PathBuf;

const HERE: &str = word!("Something with that name is already there");

fn id(file: &gio::File) -> Option<glib::GString> {
    let info = file.query_info("id::file", gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS, gio::Cancellable::NONE);
    info.ok()?.attribute_string("id::file")
}

impl Worker<'_> {
    pub fn fail(&mut self, reason: impl Into<String>) {
        self.done.trouble.get_or_insert(reason.into());
    }

    pub fn trash(&mut self, files: &[gio::File]) {
        self.note(|progress| progress.total_files = files.len() as u64);
        for file in files {
            if self.over() {
                return;
            }
            self.note(|progress| {
                progress.name = title(file);
                progress.files += 1;
            });
            match file.path().map(|path| self.ticket.bin.put(&path)) {
                Some(Ok(kept)) => self.done.steps.push(Step::Absent { file: file.clone(), kept }),
                _ => self.done.refused.push(file.clone()),
            }
        }
    }

    pub fn delete(&mut self, files: &[gio::File]) {
        files.iter().for_each(|file| self.measure(file));
        for file in files {
            if is_precious(file, &glib::home_dir()) {
                self.fail(say!("“{}” is too important to delete.", title(file)));
            } else {
                self.erase(file);
            }
        }
    }

    fn erase(&mut self, file: &gio::File) -> bool {
        if self.over() {
            return false;
        }
        self.note(|progress| progress.name = title(file));
        if kind_of(file) == Some(gio::FileType::Directory) {
            if let Some(path) = file.path() {
                trash::unlock(&path);
            }
            let inside = match children(file) {
                Ok(inside) => inside,
                Err(error) => return self.trouble(file, error.message()),
            };
            for child in inside {
                self.erase(&child);
                if self.over() {
                    return false;
                }
            }
        }
        self.note(|progress| progress.files += 1);
        match file.delete(gio::Cancellable::NONE) {
            Ok(()) => true,
            Err(error) if error.matches(gio::IOErrorEnum::NotEmpty) => false,
            Err(error) => self.trouble(file, error.message()),
        }
    }

    pub fn restore(&mut self, items: &[(trash::Kept, PathBuf)]) {
        for (kept, origin) in items {
            if self.over() {
                return;
            }
            let origin = gio::File::for_path(origin);
            let Some(up) = origin.parent() else { continue };
            let name = names::spare(&title(&origin), kept.file.is_dir(), |name| kind_of(&up.child(name)).is_some());
            let to = up.child(name);
            match to.path().map(|path| self.ticket.bin.restore(kept, &path)) {
                Some(Ok(())) => self.done.steps.push(Step::Present(to)),
                Some(Err(error)) => drop(self.trouble(&origin, &error.to_string())),
                None => {}
            }
        }
    }

    pub fn make(&mut self, into: &gio::File, name: &str, from: Option<&gio::File>) {
        let to = into.child(name);
        let made = match from {
            None => to.make_directory(gio::Cancellable::NONE),
            Some(from) => from.load_contents(gio::Cancellable::NONE).and_then(|(text, _)| {
                let stream = to.create(gio::FileCreateFlags::NONE, gio::Cancellable::NONE)?;
                stream.write_all(&text, gio::Cancellable::NONE)?;
                stream.close(gio::Cancellable::NONE)
            }),
        };
        match made {
            Ok(()) => self.done.steps.push(Step::Present(to)),
            Err(error) => self.fail(error.message()),
        }
    }

    pub fn link(&mut self, files: &[gio::File], into: &gio::File) {
        for file in files {
            let Some(path) = file.path() else { continue };
            let name = say!("Link to {}", title(file));
            let to = into.child(names::spare(&name, path.is_dir(), |name| kind_of(&into.child(name)).is_some()));
            match to.make_symbolic_link(path, gio::Cancellable::NONE) {
                Ok(()) => self.done.steps.push(Step::Present(to)),
                Err(error) => self.fail(error.message()),
            }
        }
    }

    pub fn rename(&mut self, pairs: &[(gio::File, gio::File)]) {
        let leaving: Vec<String> = pairs.iter().map(|(from, _)| from.uri().into()).collect();
        for (from, to) in pairs {
            let taken = kind_of(to).is_some() && !leaving.contains(&to.uri().into());
            if taken && id(from) != id(to) {
                return self.fail(format!("“{}”: {}.", title(to), say(HERE)));
            }
        }
        let words: Vec<(String, String)> =
            pairs.iter().map(|(from, to)| (from.uri().into(), to.uri().into())).collect();
        let aside = |n: usize| {
            let up = pairs[n.min(pairs.len() - 1)].0.parent();
            up.map(|up| up.child(format!(".{}.part", glib::uuid_string_random())).uri().into()).unwrap_or_default()
        };
        let mut made = Vec::new();
        for (from, to) in rename::plan(&words, aside) {
            let (from, to) = (gio::File::for_uri(&from), gio::File::for_uri(&to));
            if let Some(up) = to.parent().filter(|up| kind_of(up).is_none()) {
                let _ = up.make_directory_with_parents(gio::Cancellable::NONE);
            }
            if self.over() || !self.carry(&from, &to, true, false) {
                for (from, to) in made.iter().rev() {
                    self.carry(to, from, true, false);
                }
                return self.fail(say!("“{}” could not be renamed.", title(&from)));
            }
            made.push((from, to));
        }
        let moved = pairs.iter().filter(|(from, to)| !from.equal(to));
        self.done.steps.extend(moved.map(|(from, to)| Step::Moved { from: from.clone(), to: to.clone() }));
    }

    pub fn revert(&mut self, steps: &[Step]) {
        let mut moves = Vec::new();
        for step in steps.iter().rev() {
            if self.over() {
                return;
            }
            if let Step::Moved { from, to } = step {
                moves.push((to.clone(), from.clone()));
                continue;
            }
            self.flush(&mut moves);
            match step {
                Step::Present(file) if kind_of(file).is_some() => {
                    self.trash(std::slice::from_ref(file));
                    if !self.done.refused.is_empty() {
                        return self.fail(say!("“{}” could not be moved to the trash.", title(file)));
                    }
                }
                Step::Absent { file, kept } => match file.path().map(|path| self.ticket.bin.restore(kept, &path)) {
                    Some(Ok(())) => self.done.steps.push(Step::Present(file.clone())),
                    Some(Err(error)) => self.fail(format!("“{}”: {error}.", title(file))),
                    None => {}
                },
                _ => {}
            }
        }
        self.flush(&mut moves);
    }

    fn flush(&mut self, moves: &mut Vec<(gio::File, gio::File)>) {
        if !moves.is_empty() {
            self.rename(&std::mem::take(moves));
        }
    }

    pub fn pack(&mut self, files: &[gio::File], target: &gio::File) {
        let paths: Vec<PathBuf> = files.iter().filter_map(|file| file.path()).collect();
        self.note(|progress| progress.name = title(target));
        let Some(path) = target.path() else { return self.fail(say!("The archive cannot be made there.")) };
        match archive::pack(&paths, &path, &self.ticket.cancel) {
            Ok(()) => self.done.steps.push(Step::Present(target.clone())),
            Err(reason) => self.unless_stopped(reason),
        }
    }

    pub fn unpack(&mut self, files: &[gio::File], into: &gio::File) {
        for file in files {
            if self.over() {
                return;
            }
            self.note(|progress| progress.name = title(file));
            let (Some(path), Some(folder)) = (file.path(), into.path()) else { continue };
            match archive::unpack(&path, &folder, &self.ticket.cancel) {
                Ok(made) => self.done.steps.push(Step::Present(gio::File::for_path(made))),
                Err(reason) => self.unless_stopped(format!("“{}”: {reason}", title(file))),
            }
        }
    }

    fn unless_stopped(&mut self, reason: String) {
        if !self.over() {
            self.fail(reason);
        }
    }

    pub fn finish(mut self) -> Done {
        self.over();
        self.done
    }
}
