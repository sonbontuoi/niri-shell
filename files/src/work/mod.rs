mod change;
mod transfer;

#[cfg(test)]
mod tests;

use crate::core::{
    facts::Facts,
    history::Step,
    kind_of,
    trash::{Bin, Kept},
};
use gtk::{gio, prelude::*};
use std::{path::PathBuf, sync::Mutex};
use transfer::Worker;
pub use transfer::title;

#[derive(Clone, Debug)]
pub enum Task {
    Copy { files: Vec<gio::File>, into: gio::File },
    Move { files: Vec<gio::File>, into: gio::File },
    Link { files: Vec<gio::File>, into: gio::File },
    Trash(Vec<gio::File>),
    Delete(Vec<gio::File>),
    Restore(Vec<(Kept, PathBuf)>),
    Make { into: gio::File, name: String, from: Option<gio::File> },
    Rename(Vec<(gio::File, String)>),
    Pack { files: Vec<gio::File>, target: gio::File },
    Unpack { files: Vec<gio::File>, into: gio::File },
    Revert(Vec<Step>),
}

#[derive(Clone, Debug)]
pub enum Question {
    Clash { from: Box<Facts>, to: Box<Facts>, many: bool },
    Trouble { name: String, reason: String, many: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Replace,
    KeepBoth,
    Skip,
    Stop,
}

#[derive(Clone, Copy, Debug)]
pub struct Reply {
    pub answer: Answer,
    pub all: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub bytes: u64,
    pub total_bytes: u64,
    pub files: u64,
    pub total_files: u64,
    pub name: String,
}

pub struct Ticket {
    pub cancel: gio::Cancellable,
    pub progress: Mutex<Progress>,
    pub bin: Bin,
    pub ask: Box<dyn Fn(Question) -> Reply + Send + Sync>,
}

#[derive(Debug, Default)]
pub struct Done {
    pub steps: Vec<Step>,
    pub stopped: bool,
    pub trouble: Option<String>,
    pub refused: Vec<gio::File>,
}

pub fn run(task: Task, ticket: &Ticket) -> Done {
    let mut worker = Worker::new(ticket);
    if worker.over() {
        return worker.finish();
    }
    match &task {
        Task::Copy { files, into } | Task::Move { files, into } => {
            let folder = |file: &gio::File| kind_of(file) == Some(gio::FileType::Directory);
            worker.many = files.len() > 1 || files.iter().any(folder);
            worker.bring(files, into, matches!(task, Task::Move { .. }));
        }
        Task::Link { files, into } => worker.link(files, into),
        Task::Trash(files) => worker.trash(files),
        Task::Delete(files) => {
            worker.many = true;
            worker.delete(files);
        }
        Task::Restore(items) => {
            worker.many = items.len() > 1;
            worker.restore(items);
        }
        Task::Make { into, name, from } => worker.make(into, name, from.as_ref()),
        Task::Rename(pairs) => {
            let named = pairs.iter().filter_map(|(from, name)| Some((from.clone(), from.parent()?.child(name))));
            worker.rename(&named.collect::<Vec<_>>());
        }
        Task::Pack { files, target } => worker.pack(files, target),
        Task::Unpack { files, into } => worker.unpack(files, into),
        Task::Revert(steps) => worker.revert(steps),
    }
    worker.finish()
}
