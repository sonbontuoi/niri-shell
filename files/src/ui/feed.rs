use super::entry::Entry;
use crate::core::{
    facts::Facts,
    order::Order,
    read::{self, Detail, News, Source},
};
use futures_channel::{mpsc, oneshot};
use gtk::{gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
};

const FEW: usize = 60;
const CALM: u64 = 150;

pub enum State {
    Some,
    Ready,
    Failed(glib::Error),
    Gone,
    Detailed,
    Leaving(Vec<Entry>),
}

type Tell = Box<dyn Fn(&Rc<Feed>, State)>;

pub struct Feed {
    pub store: gio::ListStore,
    source: Source,
    hidden: bool,
    known: RefCell<HashMap<String, Entry>>,
    cancel: gio::Cancellable,
    watches: RefCell<Vec<gio::FileMonitor>>,
    changed: RefCell<HashSet<String>>,
    renamed: RefCell<Vec<(String, String)>>,
    waiting: Cell<bool>,
    pub ready: Cell<bool>,
    tell: Tell,
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.cancel.cancel();
        for watch in self.watches.borrow().iter() {
            watch.cancel();
        }
    }
}

async fn away<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (reply, answer) = oneshot::channel();
    std::thread::spawn(move || drop(reply.send(job())));
    answer.await.ok()
}

impl Feed {
    pub fn load(source: Source, hidden: bool, order: Order, tell: impl Fn(&Rc<Self>, State) + 'static) -> Rc<Self> {
        let feed = Rc::new(Self {
            store: gio::ListStore::new::<Entry>(),
            source,
            hidden,
            known: RefCell::default(),
            cancel: gio::Cancellable::new(),
            watches: RefCell::default(),
            changed: RefCell::default(),
            renamed: RefCell::default(),
            waiting: Cell::default(),
            ready: Cell::default(),
            tell: Box::new(tell),
        });
        feed.watch();
        let (send, mut news) = mpsc::unbounded();
        let (source, cancel) = (feed.source.clone(), feed.cancel.clone());
        std::thread::spawn(move || {
            read::read(&source, (hidden, order), &cancel, &mut |news| drop(send.unbounded_send(news)));
        });
        let weak = Rc::downgrade(&feed);
        glib::spawn_future_local(async move {
            while let Ok(news) = news.recv().await {
                let Some(feed) = weak.upgrade() else { return };
                match news {
                    News::Found(some) => feed.add(some, false),
                    News::Detail(some) => feed.detail(some),
                    News::End(error) => {
                        feed.ready.set(true);
                        (feed.tell)(&feed, error.map_or(State::Ready, State::Failed));
                    }
                }
            }
        });
        feed
    }

    pub fn sort(&self, order: Order) {
        let mut entries: Vec<Entry> = self.store.iter::<Entry>().map_while(Result::ok).collect();
        entries.sort_by(|a, b| order.compare(&a.facts(), &b.facts()));
        self.store.splice(0, self.store.n_items(), &entries);
    }

    pub fn find(&self, uri: &str) -> Option<Entry> {
        self.known.borrow().get(uri).cloned()
    }

    pub fn each_shown(&self, run: impl Fn(&Entry)) {
        let shown: Vec<Entry> = self.known.borrow().values().filter(|entry| entry.shown().get() > 0).cloned().collect();
        shown.iter().for_each(run);
    }

    fn add(self: &Rc<Self>, some: Vec<Facts>, fresh: bool) {
        let mut entries = Vec::with_capacity(some.len());
        for facts in some {
            let entry = Entry::new(facts);
            entry.fresh().set(fresh);
            if self.known.borrow_mut().insert(entry.uri(), entry.clone()).is_none() {
                entries.push(entry);
            }
        }
        self.store.splice(self.store.n_items(), 0, &entries);
        (self.tell)(self, State::Some);
    }

    fn detail(self: &Rc<Self>, some: Vec<Detail>) {
        for detail in some {
            let Some(entry) = self.find(&detail.uri) else { continue };
            entry.change(|facts| {
                facts.count = detail.count.or(facts.count);
                if let Some((kind, icons)) = detail.kind {
                    (facts.kind, facts.icons) = (kind, icons);
                }
            });
        }
        (self.tell)(self, State::Detailed);
    }

    fn watch(self: &Rc<Self>) {
        let folders = match &self.source {
            Source::Folder(folder) => vec![folder.clone()],
            Source::Trash(bin) => bin.folders().into_iter().map(gio::File::for_path).collect(),
            Source::Files(_) | Source::Search { .. } => vec![],
        };
        for folder in folders {
            let Ok(watch) = folder.monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) else {
                continue;
            };
            let feed = Rc::downgrade(self);
            watch.connect_changed(move |_, file, other, event| {
                if let Some(feed) = feed.upgrade() {
                    feed.hear(&folder, file, other, event);
                }
            });
            self.watches.borrow_mut().push(watch);
        }
    }

    fn hear(
        self: &Rc<Self>,
        folder: &gio::File,
        file: &gio::File,
        other: Option<&gio::File>,
        event: gio::FileMonitorEvent,
    ) {
        let lost = matches!(event, gio::FileMonitorEvent::Deleted | gio::FileMonitorEvent::Unmounted);
        if file.equal(folder) {
            if lost && matches!(self.source, Source::Folder(_)) {
                (self.tell)(self, State::Gone);
            }
            return;
        }
        if let (gio::FileMonitorEvent::Renamed, Some(other)) = (event, other) {
            self.renamed.borrow_mut().push((file.uri().into(), other.uri().into()));
        }
        let files = [Some(file), other].into_iter().flatten();
        let own = files.filter(|file| file.has_parent(Some(folder)));
        self.changed.borrow_mut().extend(own.map(|file| file.uri().to_string()));
        self.soon();
    }

    fn soon(self: &Rc<Self>) {
        if self.waiting.replace(true) {
            return;
        }
        let feed = Rc::downgrade(self);
        super::fade::after(CALM, move || {
            let Some(feed) = feed.upgrade() else { return };
            glib::spawn_future_local(async move {
                feed.flush().await;
                feed.waiting.set(false);
                if !feed.changed.borrow().is_empty() {
                    feed.soon();
                }
            });
        });
    }

    async fn flush(self: &Rc<Self>) {
        let changed: Vec<String> = self.changed.take().into_iter().collect();
        for (old, new) in self.renamed.take() {
            let mut known = self.known.borrow_mut();
            if !known.contains_key(&new)
                && let Some(entry) = known.remove(&old)
            {
                known.insert(new, entry);
            }
        }
        if let Source::Trash(bin) = &self.source {
            let bin = bin.clone();
            if let Some(all) = away(move || read::trashed(&bin)).await {
                self.replace(all);
            }
            return;
        }
        let hidden = self.hidden;
        let look = move || {
            let looks = changed.into_iter().map(|uri| {
                let facts = Facts::ask(&gio::File::for_uri(&uri));
                let detail = facts.as_ref().filter(|facts| facts.folder || facts.vague());
                let detail = detail.and_then(|facts| read::look_closer(facts, hidden));
                (uri, facts, detail)
            });
            looks.collect::<Vec<_>>()
        };
        let Some(looks) = away(look).await else { return };
        let (mut updates, mut details) = (Vec::new(), Vec::new());
        for (uri, facts, detail) in looks {
            updates.push((uri, facts));
            details.extend(detail);
        }
        self.apply(updates);
        self.detail(details);
    }

    pub fn replace(self: &Rc<Self>, all: Vec<Facts>) {
        let mut updates: Vec<(String, Option<Facts>)> =
            all.into_iter().map(|facts| (facts.file.uri().into(), Some(facts))).collect();
        let kept: HashSet<String> = updates.iter().map(|(uri, _)| uri.clone()).collect();
        let lost: Vec<String> = self.known.borrow().keys().filter(|uri| !kept.contains(*uri)).cloned().collect();
        updates.extend(lost.into_iter().map(|uri| (uri, None)));
        self.apply(updates);
    }

    fn apply(self: &Rc<Self>, updates: Vec<(String, Option<Facts>)>) {
        let (mut fresh, mut moved, mut lost) = (Vec::new(), HashSet::new(), Vec::new());
        for (uri, facts) in updates {
            match (self.find(&uri), facts) {
                (Some(entry), Some(new)) => {
                    let resort = {
                        let old = entry.facts();
                        old.name != new.name || old.size != new.size || old.modified != new.modified
                    };
                    if resort {
                        entry.forget_picture();
                        moved.insert(uri);
                    }
                    entry.change(|facts| *facts = Facts { count: new.count.or(facts.count), rank: facts.rank, ..new });
                }
                (None, Some(new)) => fresh.push(new),
                (Some(entry), None) => {
                    self.known.borrow_mut().remove(&uri);
                    lost.push(entry);
                }
                (None, None) => {}
            }
        }
        for at in 0..if moved.is_empty() { 0 } else { self.store.n_items() } {
            let entry = self.store.item(at).and_downcast::<Entry>();
            if entry.is_some_and(|entry| moved.contains(&entry.uri())) {
                self.store.items_changed(at, 1, 1);
            }
        }
        if !lost.is_empty() {
            self.remove(lost);
        }
        let few = fresh.len() <= FEW;
        self.add(fresh, few);
    }

    fn remove(self: &Rc<Self>, lost: Vec<Entry>) {
        (self.tell)(self, State::Leaving(lost.clone()));
        let few = lost.len() <= FEW;
        for entry in &lost {
            entry.leaving().set(true);
            if few {
                entry.touch();
            }
        }
        let feed = self.clone();
        let sweep = move || {
            let mut end = feed.store.n_items();
            while end > 0 {
                let gone =
                    |at: u32| feed.store.item(at).and_downcast::<Entry>().is_some_and(|entry| entry.leaving().get());
                let mut start = end;
                while start > 0 && gone(start - 1) {
                    start -= 1;
                }
                if start < end {
                    feed.store.splice(start, end - start, &[] as &[Entry]);
                }
                end = start.saturating_sub(1);
            }
            (feed.tell)(&feed, State::Some);
        };
        if few {
            super::fade::after(u64::from(super::fade::OUT) + 20, sweep);
        } else {
            sweep();
        }
    }
}
