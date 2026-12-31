use crate::{
    ear::Ear,
    fade::{Stage, fade_in, fade_out},
    rows,
    store::Store,
};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell::system::{self, Words};
use niri_shell_tongue::say;
use std::{
    cell::{Cell, RefCell},
    future::Future,
    rc::Rc,
    time::{Duration, Instant},
};

const LOOK_EVERY: Duration = Duration::from_secs(2);
const STALE: Duration = Duration::from_secs(10);

type News = (Words, fn(&str) -> bool);
const SLOW: Duration = Duration::from_millis(500);

type Show<T> = Box<dyn Fn(Option<&T>)>;
type Tell = Box<dyn Fn(bool)>;
type Update<T> = Box<dyn Fn(&T)>;
type Build<T> = Box<dyn Fn(&T) -> Line<T>>;
pub type Line<T> = (gtk::Widget, Update<T>);

pub struct Live<T> {
    pub store: Rc<Store>,
    read: fn() -> Option<T>,
    every: Option<Duration>,
    news: RefCell<Option<News>>,
    ear: RefCell<Option<Ear>>,
    again: Cell<bool>,
    looked: Cell<Option<Instant>>,
    waiting: RefCell<Option<Tell>>,
    show: RefCell<Option<Show<T>>>,
    last: RefCell<Option<Option<T>>>,
    showing: Cell<bool>,
    reading: Cell<bool>,
    acting: Cell<u32>,
    round: Cell<u32>,
    visit: Cell<u32>,
}

impl<T: PartialEq + Send + 'static> Live<T> {
    pub fn new(store: &Rc<Store>, read: fn() -> Option<T>) -> Rc<Self> {
        Self::make(store, read, Some(LOOK_EVERY))
    }

    pub fn once(store: &Rc<Store>, read: fn() -> Option<T>) -> Rc<Self> {
        Self::make(store, read, None)
    }

    pub fn seldom(store: &Rc<Store>, read: fn() -> Option<T>) -> Rc<Self> {
        Self::make(store, read, Some(STALE))
    }

    pub fn every_second(store: &Rc<Store>, read: fn() -> Option<T>) -> Rc<Self> {
        Self::make(store, read, Some(Duration::from_secs(1)))
    }

    fn make(store: &Rc<Store>, read: fn() -> Option<T>, every: Option<Duration>) -> Rc<Self> {
        Rc::new(Self {
            store: store.clone(),
            read,
            every,
            news: RefCell::default(),
            ear: RefCell::default(),
            again: Cell::default(),
            looked: Cell::default(),
            waiting: RefCell::default(),
            show: RefCell::default(),
            last: RefCell::default(),
            showing: Cell::default(),
            reading: Cell::default(),
            acting: Cell::default(),
            round: Cell::default(),
            visit: Cell::default(),
        })
    }

    pub fn start(self: &Rc<Self>, page: &impl IsA<gtk::Widget>, show: impl Fn(Option<&T>) + 'static) {
        self.show.replace(Some(Box::new(show)));
        let live = self.clone();
        page.connect_unmap(move |_| drop(live.ear.take()));
        let live = self.clone();
        page.connect_map(move |page| {
            live.look();
            live.listen();
            let visit = live.visit.get() + 1;
            live.visit.set(visit);
            match live.every {
                Some(every) => live.look_again(every, visit, page.upcast_ref()),
                None => live.look_when_back(visit, page.upcast_ref()),
            }
        });
    }

    fn look_again(self: &Rc<Self>, every: Duration, visit: u32, page: &gtk::Widget) {
        let (live, page) = (self.clone(), page.downgrade());
        glib::timeout_add_local(every, move || {
            if live.visit.get() != visit || !page.upgrade().is_some_and(|page| page.is_mapped()) {
                return glib::ControlFlow::Break;
            }
            live.look();
            glib::ControlFlow::Continue
        });
    }

    fn look_when_back(self: &Rc<Self>, visit: u32, page: &gtk::Widget) {
        let Some(window) = page.root().and_downcast::<gtk::Window>() else { return };
        let (live, page) = (self.clone(), page.downgrade());
        window.connect_is_active_notify(move |window| {
            let here = live.visit.get() == visit && page.upgrade().is_some_and(|page| page.is_mapped());
            let stale = live.looked.get().is_some_and(|at| at.elapsed() > STALE);
            if window.is_active() && here && stale {
                live.look();
            }
        });
    }

    pub fn hear(&self, words: Words, is_news: fn(&str) -> bool) {
        self.news.replace(Some((words, is_news)));
    }

    fn listen(self: &Rc<Self>) {
        self.ear.take();
        let Some((words, is_news)) = self.news.borrow().clone() else { return };
        let Some((ear, sound)) = Ear::open(&words) else { return };
        self.ear.replace(Some(ear));
        let (live, lines) = (Rc::downgrade(self), gio::DataInputStream::new(&sound));
        glib::spawn_future_local(async move {
            while let Ok(Some(line)) = lines.read_line_utf8_future(glib::Priority::DEFAULT).await {
                let Some(live) = live.upgrade() else { break };
                if is_news(&line) {
                    live.again.set(live.reading.get());
                    live.look();
                }
            }
        });
    }

    pub fn on_wait(&self, tell: impl Fn(bool) + 'static) {
        self.waiting.replace(Some(Box::new(tell)));
    }

    pub fn wait(&self, on: bool) {
        if let Some(tell) = self.waiting.borrow().as_ref() {
            tell(on);
        }
    }

    pub fn by_hand(&self) -> bool {
        !self.showing.get()
    }

    pub fn quietly(&self, show: impl FnOnce()) {
        let before = self.showing.replace(true);
        show();
        self.showing.set(before);
    }

    pub fn order(self: &Rc<Self>, words: Words) {
        glib::spawn_future_local(self.run(move || system::tell(&words)));
    }

    pub fn run(
        self: &Rc<Self>,
        job: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) -> impl Future<Output = bool> + 'static {
        let live = self.clone();
        async move {
            live.acting.set(live.acting.get() + 1);
            live.round.set(live.round.get() + 1);
            let done = gio::spawn_blocking(job).await.unwrap_or_else(|_| Err(say!("The job was cut short").into()));
            live.acting.set(live.acting.get() - 1);
            live.round.set(live.round.get() + 1);
            if let Err(error) = &done {
                live.store.say(error);
                live.last.take();
            }
            if live.every.is_some() || done.is_err() {
                live.look();
            }
            done.is_ok()
        }
    }

    fn look(self: &Rc<Self>) {
        if self.acting.get() > 0 || self.reading.replace(true) {
            return;
        }
        let live = self.clone();
        let done = Rc::new(Cell::new(false));
        let (slow, still) = (self.clone(), done.clone());
        glib::timeout_add_local_once(SLOW, move || {
            if !still.get() {
                slow.wait(true);
            }
        });
        glib::spawn_future_local(async move {
            while live.acting.get() == 0 {
                let round = live.round.get();
                let now = gio::spawn_blocking(live.read).await.ok().flatten();
                if live.round.get() == round {
                    live.accept(now);
                    break;
                }
            }
            live.reading.set(false);
            live.looked.set(Some(Instant::now()));
            done.set(true);
            if live.acting.get() == 0 {
                live.wait(false);
            }
            if live.again.take() {
                live.look();
            }
        });
    }

    pub fn learn(&self, learn: impl FnOnce(&T) -> T) {
        if self.acting.get() > 0 {
            return;
        }
        let now = self.last.borrow().as_ref().and_then(Option::as_ref).map(learn);
        if now.is_some() {
            self.round.set(self.round.get() + 1);
            self.accept(now);
        }
    }

    fn accept(&self, now: Option<T>) {
        if self.last.borrow().as_ref() == Some(&now) {
            return;
        }
        self.quietly(|| {
            if let Some(show) = self.show.borrow().as_ref() {
                show(now.as_ref());
            }
        });
        self.last.replace(Some(now));
    }
}

struct Kept<T> {
    key: String,
    row: gtk::Widget,
    update: Update<T>,
}

pub struct Items<T> {
    pub stage: Stage,
    list: RefCell<Option<gtk::ListBox>>,
    kept: RefCell<Vec<Kept<T>>>,
    order: Rc<RefCell<Vec<gtk::Widget>>>,
    empty: RefCell<String>,
    key: fn(&T) -> String,
    build: Build<T>,
}

impl<T> Items<T> {
    pub fn new(key: fn(&T) -> String, build: impl Fn(&T) -> Line<T> + 'static) -> Rc<Self> {
        let stage = Stage::replacing();
        stage.stack.add_css_class("roomy");
        let waiting = rows::list();
        waiting.add_css_class("later");
        waiting.append(&gtk::ListBoxRow::builder().child(&rows::waiting()).activatable(false).build());
        stage.show(&waiting);
        Rc::new(Self {
            stage,
            list: RefCell::default(),
            kept: RefCell::default(),
            order: Rc::default(),
            empty: RefCell::default(),
            key,
            build: Box::new(build),
        })
    }

    pub fn show(&self, items: &[T], empty: &str) {
        if items.is_empty() {
            if *self.empty.borrow() != empty {
                self.list.take();
                self.kept.take();
                self.empty.replace(empty.to_owned());
                self.stage.show(&message(empty));
            }
            return;
        }
        self.empty.take();
        let current = self.list.borrow().clone();
        let list = current.clone().unwrap_or_else(|| self.new_list());
        let mut old = self.kept.take();
        let mut fresh = Vec::new();
        let mut kept = Vec::new();
        for item in items {
            let key = (self.key)(item);
            let line = match old.iter().position(|line| line.key == key) {
                Some(at) => old.swap_remove(at),
                None => {
                    let (row, update) = (self.build)(item);
                    fresh.push(row.clone());
                    Kept { key, row, update }
                }
            };
            (line.update)(item);
            kept.push(line);
        }
        self.order.replace(kept.iter().map(|line| line.row.clone()).collect());
        self.kept.replace(kept);
        for row in fresh {
            list.append(&row);
            fade_in(&row);
        }
        for Kept { row, .. } in old {
            let (list, leaving) = (list.clone(), row.clone());
            fade_out(&row, move || list.remove(&leaving));
        }
        list.invalidate_sort();
        if current.is_none() {
            self.stage.show(&list);
        }
    }

    fn new_list(&self) -> gtk::ListBox {
        let (list, order) = (rows::list(), self.order.clone());
        list.set_sort_func(move |a, b| {
            let order = order.borrow();
            let place = |row: &gtk::ListBoxRow| order.iter().position(|kept| kept == row.upcast_ref::<gtk::Widget>());
            place(a).cmp(&place(b)).into()
        });
        self.list.replace(Some(list.clone()));
        list
    }
}

fn message(text: &str) -> gtk::ListBox {
    let busy = text.strip_suffix('…');
    let row = adw::ActionRow::builder().title(busy.unwrap_or(text)).css_classes(["dim-label"]).build();
    if busy.is_some() {
        row.add_suffix(&rows::dots());
    }
    let list = rows::list();
    list.append(&row);
    list
}
