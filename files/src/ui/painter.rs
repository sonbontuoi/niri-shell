use super::entry::Entry;
use crate::core::thumbs::{self, Makers};
use futures_channel::oneshot;
use gtk::{gdk, gio, glib, prelude::*};
use std::{
    cell::RefCell,
    collections::{HashSet, VecDeque},
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

const HANDS: usize = 2;
const KEPT: usize = 600;
const HEAVY: u64 = 50 << 20;

pub struct Wish(Arc<AtomicBool>);

impl Drop for Wish {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

struct Job {
    file: gio::File,
    modified: i64,
    kind: String,
    pixels: i32,
    wanted: Arc<AtomicBool>,
    reply: oneshot::Sender<gdk::Texture>,
}

#[derive(Default)]
struct Desk {
    jobs: Mutex<VecDeque<Job>>,
    bell: Condvar,
    failed: Mutex<HashSet<(String, i64)>>,
}

pub struct Painter {
    desk: Arc<Desk>,
    makers: Arc<Makers>,
    kept: RefCell<VecDeque<glib::WeakRef<Entry>>>,
}

impl Painter {
    pub fn start() -> Self {
        let folders = std::iter::once(glib::user_data_dir()).chain(glib::system_data_dirs());
        let makers = Arc::new(Makers::load(&folders.map(|data| data.join("thumbnailers")).collect::<Vec<_>>()));
        let desk = Arc::new(Desk::default());
        let cache = glib::user_cache_dir().join("thumbnails");
        for _ in 0..HANDS {
            let (desk, makers, cache) = (desk.clone(), makers.clone(), cache.clone());
            std::thread::spawn(move || work(&desk, &makers, &cache));
        }
        Self { desk, makers, kept: RefCell::default() }
    }

    pub fn want(&self, entry: &Entry, pixels: i32) -> Option<Wish> {
        let job = {
            let facts = entry.facts();
            let light = !facts.kind.starts_with("image/") || facts.size <= HEAVY;
            if facts.folder || !light || entry.picture_size() >= pixels || !self.makers.can(&facts.kind) {
                return None;
            }
            facts.file.path()?;
            (facts.file.clone(), facts.modified, facts.kind.clone())
        };
        let (file, modified, kind) = job;
        if self.desk.failed.lock().ok()?.contains(&(file.uri().into(), modified)) {
            return None;
        }
        let wanted = Arc::new(AtomicBool::new(true));
        let (reply, answer) = oneshot::channel();
        let job = Job { file, modified, kind, pixels, wanted: wanted.clone(), reply };
        self.desk.jobs.lock().ok()?.push_back(job);
        self.desk.bell.notify_one();
        let entry = entry.downgrade();
        glib::spawn_future_local(async move {
            if let (Ok(texture), Some(entry)) = (answer.await, entry.upgrade()) {
                entry.set_picture(Some((texture, pixels)));
                super::desk::desk().painter.keep(&entry);
            }
        });
        Some(Wish(wanted))
    }

    fn keep(&self, entry: &Entry) {
        let mut kept = self.kept.borrow_mut();
        kept.push_back(entry.downgrade());
        for _ in 0..kept.len().saturating_sub(KEPT) {
            let Some(old) = kept.pop_front() else { return };
            match old.upgrade() {
                Some(entry) if entry.shown().get() > 0 => kept.push_back(old),
                Some(entry) => entry.forget_picture(),
                None => {}
            }
        }
    }
}

fn work(desk: &Desk, makers: &Makers, cache: &PathBuf) {
    loop {
        let job = {
            let Ok(jobs) = desk.jobs.lock() else { return };
            let Ok(mut jobs) = desk.bell.wait_while(jobs, |jobs| jobs.is_empty()) else { return };
            jobs.pop_back()
        };
        let Some(job) = job.filter(|job| job.wanted.load(Ordering::Relaxed)) else { continue };
        let uri = job.file.uri().to_string();
        let path = job.file.path();
        let own = path.is_some_and(|path| path.starts_with(cache)).then(|| job.file.path()).flatten();
        let ready = own.or_else(|| thumbs::find(cache, &uri, job.modified, job.pixels));
        let ready = ready.or_else(|| makers.make(cache, &job.file, job.modified, &job.kind, job.pixels));
        match ready.and_then(|path| gdk::Texture::from_filename(path).ok()) {
            Some(texture) => drop(job.reply.send(texture)),
            None => drop(desk.failed.lock().map(|mut failed| failed.insert((uri, job.modified)))),
        }
    }
}
