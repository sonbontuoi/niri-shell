use super::{Answer, Done, Question, Ticket};
use crate::core::{facts::Facts, history::Step, kind_of, names};
use gtk::{gio, glib, prelude::*};
use niri_shell_tongue::say;
use std::{collections::HashMap, path::Path};

const AS_IS: gio::FileQueryInfoFlags = gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS;
const LINKS: gio::FileCopyFlags = gio::FileCopyFlags::NOFOLLOW_SYMLINKS;

pub struct Worker<'a> {
    pub ticket: &'a Ticket,
    pub done: Done,
    pub many: bool,
    always: HashMap<&'static str, Answer>,
}

pub fn title(file: &gio::File) -> String {
    file.basename().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| file.uri().into())
}

pub fn children(folder: &gio::File) -> Result<Vec<gio::File>, glib::Error> {
    let items = folder.enumerate_children("standard::name", AS_IS, gio::Cancellable::NONE)?;
    items.map(|info| info.map(|info| folder.child(info.name()))).collect()
}

fn real(file: &gio::File) -> gio::File {
    file.path().and_then(|path| path.canonicalize().ok()).map_or_else(|| file.clone(), gio::File::for_path)
}

fn real_parent(file: &gio::File) -> Option<gio::File> {
    file.parent().map(|parent| real(&parent))
}

fn own_place(file: &gio::File) -> gio::File {
    real_parent(file).zip(file.basename()).map_or_else(|| file.clone(), |(up, name)| up.child(name))
}

pub fn is_precious(file: &gio::File, home: &Path) -> bool {
    let home = home.canonicalize().unwrap_or_else(|_| home.into());
    file.parent().is_none() || own_place(file).path().is_some_and(|path| home.starts_with(path))
}

impl<'a> Worker<'a> {
    pub fn new(ticket: &'a Ticket) -> Self {
        Self { ticket, done: Done::default(), many: false, always: HashMap::new() }
    }

    pub fn over(&mut self) -> bool {
        self.done.stopped |= self.ticket.cancel.is_cancelled();
        self.done.stopped
    }

    pub fn note(&self, change: impl FnOnce(&mut super::Progress)) {
        if let Ok(mut progress) = self.ticket.progress.lock() {
            change(&mut progress);
        }
    }

    pub fn measure(&self, file: &gio::File) {
        let Ok(info) = file.query_info("standard::type,standard::size", AS_IS, gio::Cancellable::NONE) else { return };
        let folder = info.file_type() == gio::FileType::Directory;
        let size = if folder { 0 } else { u64::try_from(info.size()).unwrap_or_default() };
        self.note(|progress| {
            progress.total_files += 1;
            progress.total_bytes += size;
        });
        if folder && !self.ticket.cancel.is_cancelled() {
            children(file).unwrap_or_default().iter().for_each(|child| self.measure(child));
        }
    }

    pub fn trouble(&mut self, file: &gio::File, reason: &str) -> bool {
        if self.over() {
            return false;
        }
        let question = Question::Trouble { name: title(file), reason: reason.to_owned(), many: self.many };
        if self.ask("trouble", question) == Answer::Stop {
            self.done.stopped = true;
        }
        false
    }

    fn ask(&mut self, about: &'static str, question: Question) -> Answer {
        if let Some(answer) = self.always.get(about) {
            return *answer;
        }
        let reply = (self.ticket.ask)(question);
        if reply.all && reply.answer != Answer::Stop {
            self.always.insert(about, reply.answer);
        }
        reply.answer
    }

    fn clash(&mut self, from: &gio::File, to: &gio::File) -> Answer {
        let (Some(from), Some(to)) = (Facts::ask(from), Facts::ask(to)) else { return Answer::KeepBoth };
        self.ask("clash", Question::Clash { from: Box::new(from), to: Box::new(to), many: self.many })
    }

    pub fn bring(&mut self, files: &[gio::File], into: &gio::File, moving: bool) {
        if !moving {
            files.iter().for_each(|file| self.measure(file));
        }
        let there = real(into);
        for file in files {
            if self.over() {
                return;
            }
            if moving && is_precious(file, &glib::home_dir()) {
                self.done.trouble.get_or_insert(say!("“{}” is too important to move.", title(file)));
                continue;
            }
            let own = own_place(file);
            if there.equal(&own) || there.has_prefix(&own) {
                self.trouble(
                    file,
                    match moving {
                        true => say!("A folder cannot be moved into itself."),
                        false => say!("A folder cannot be copied into itself."),
                    },
                );
                continue;
            }
            let name = title(file);
            let to = match real_parent(file) {
                Some(up) if up.equal(&there) && moving => continue,
                Some(up) if up.equal(&there) => {
                    let folder = kind_of(file) == Some(gio::FileType::Directory);
                    into.child(names::copy_of(&name, folder, |name| kind_of(&into.child(name)).is_some()))
                }
                _ => file.basename().map_or_else(|| into.child(&name), |name| into.child(name)),
            };
            self.place(file, to, moving);
        }
    }

    fn place(&mut self, from: &gio::File, mut to: gio::File, moving: bool) -> bool {
        if self.over() {
            return false;
        }
        let mut replace = false;
        if let Some(there) = kind_of(&to) {
            let folder = kind_of(from) == Some(gio::FileType::Directory);
            let alike = folder == (there == gio::FileType::Directory);
            match self.clash(from, &to) {
                Answer::Replace if alike && folder => return self.merge(from, &to, moving),
                Answer::Replace if alike => replace = true,
                Answer::Replace | Answer::KeepBoth => {
                    let Some(up) = to.parent() else { return false };
                    to = up.child(names::spare(&title(&to), folder, |name| kind_of(&up.child(name)).is_some()));
                }
                Answer::Skip => return false,
                Answer::Stop => {
                    self.done.stopped = true;
                    return false;
                }
            }
        }
        let whole = self.carry(from, &to, moving, replace);
        if kind_of(&to).is_some() && (whole || !replace) {
            let step = if moving { Step::Moved { from: from.clone(), to } } else { Step::Present(to) };
            if moving || !replace {
                self.done.steps.push(step);
            }
        }
        whole
    }

    fn merge(&mut self, from: &gio::File, to: &gio::File, moving: bool) -> bool {
        let inside = match children(from) {
            Ok(inside) => inside,
            Err(error) => return self.trouble(from, error.message()),
        };
        let mut whole = true;
        for child in inside {
            let Some(name) = child.basename() else { continue };
            whole &= self.place(&child, to.child(name), moving);
            if self.over() {
                return false;
            }
        }
        if moving && whole {
            whole = from.delete(gio::Cancellable::NONE).is_ok();
        }
        whole
    }

    pub fn carry(&mut self, from: &gio::File, to: &gio::File, moving: bool, replace: bool) -> bool {
        self.note(|progress| progress.name = title(from));
        if moving {
            let over = if replace { gio::FileCopyFlags::OVERWRITE } else { gio::FileCopyFlags::NONE };
            let flags = LINKS | gio::FileCopyFlags::NO_FALLBACK_FOR_MOVE | over;
            match from.move_(to, flags, Some(&self.ticket.cancel), None) {
                Ok(()) => return true,
                Err(error) if error.matches(gio::IOErrorEnum::NotSupported) => self.measure(from),
                Err(error) if error.matches(gio::IOErrorEnum::WouldRecurse) => self.measure(from),
                Err(error) => return self.trouble(from, error.message()),
            }
        }
        self.copy(from, to, moving, replace)
    }

    fn copy(&mut self, from: &gio::File, to: &gio::File, moving: bool, replace: bool) -> bool {
        if self.over() {
            return false;
        }
        let info = match from.query_info("standard::type,standard::size", AS_IS, gio::Cancellable::NONE) {
            Ok(info) => info,
            Err(error) => return self.trouble(from, error.message()),
        };
        let whole = match info.file_type() {
            gio::FileType::Directory => self.copy_folder(from, to, moving),
            gio::FileType::Special => self.trouble(from, say!("Special files cannot be copied.")),
            _ => self.copy_file(from, to, replace, u64::try_from(info.size()).unwrap_or_default()),
        };
        if whole
            && moving
            && let Err(error) = from.delete(gio::Cancellable::NONE)
        {
            return self.trouble(from, error.message());
        }
        whole
    }

    fn copy_folder(&mut self, from: &gio::File, to: &gio::File, moving: bool) -> bool {
        if let Err(error) = to.make_directory(gio::Cancellable::NONE) {
            return self.trouble(from, error.message());
        }
        let inside = match children(from) {
            Ok(inside) => inside,
            Err(error) => return self.trouble(from, error.message()),
        };
        let mut whole = true;
        for child in inside {
            let Some(name) = child.basename() else { continue };
            whole &= self.copy(&child, &to.child(name), moving, false);
            if self.over() {
                return false;
            }
        }
        let _ = from.copy_attributes(to, LINKS, gio::Cancellable::NONE);
        self.note(|progress| progress.files += 1);
        whole
    }

    fn copy_file(&mut self, from: &gio::File, to: &gio::File, replace: bool, size: u64) -> bool {
        let ticket = self.ticket;
        let before = ticket.progress.lock().map(|progress| progress.bytes).unwrap_or_default();
        self.note(|progress| progress.name = title(from));
        let mut tell = |now: i64, _: i64| {
            if let Ok(mut progress) = ticket.progress.lock() {
                progress.bytes = before + u64::try_from(now).unwrap_or_default();
            }
        };
        let part = match (replace, to.parent()) {
            (true, Some(up)) => up.child(format!(".{}.part", glib::uuid_string_random())),
            _ => to.clone(),
        };
        let copied = from.copy(&part, LINKS, Some(&ticket.cancel), Some(&mut tell));
        let copied = copied.and_then(|()| {
            if replace {
                part.move_(to, LINKS | gio::FileCopyFlags::OVERWRITE, gio::Cancellable::NONE, None)
            } else {
                Ok(())
            }
        });
        self.note(|progress| {
            progress.bytes = before + size;
            progress.files += 1;
        });
        match copied {
            Ok(()) => true,
            Err(error) => {
                if !error.matches(gio::IOErrorEnum::Exists) {
                    let _ = part.delete(gio::Cancellable::NONE);
                }
                self.trouble(from, error.message())
            }
        }
    }
}
