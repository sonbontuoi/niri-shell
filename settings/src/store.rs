use crate::preview::Preview;
use gtk::{gio, glib, prelude::*};
use niri_shell::{
    config::{self, Config, Output},
    displays::{self, Monitor},
    draft::Draft,
    kdl,
    system::look::Look,
};
use niri_shell_tongue::say;
use std::{
    cell::{Cell, Ref, RefCell},
    path::PathBuf,
    process::Command,
    rc::Rc,
};

type Follow = Box<dyn Fn(&Config) -> bool>;

pub struct Store {
    path: PathBuf,
    draft: RefCell<Draft>,
    preview: Preview,
    monitors: Vec<Monitor>,
    resets: RefCell<Vec<Box<dyn Fn()>>>,
    follows: RefCell<Vec<Follow>>,
    watching: RefCell<Option<(gio::FileMonitor, gio::Settings)>>,
    turn: Cell<u32>,
    hearing: Cell<bool>,
    again: Cell<bool>,
    frame: adw::ToolbarView,
    toasts: adw::ToastOverlay,
    pub busy: Cell<bool>,
}

const LOOK: &str = "org.gnome.desktop.interface";

fn ask_niri() -> Vec<Monitor> {
    let answer = Command::new("niri").args(["msg", "-j", "outputs"]).output();
    answer.map(|o| displays::parse(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
}

impl Store {
    pub fn open(frame: &adw::ToolbarView, toasts: &adw::ToastOverlay) -> Rc<Self> {
        let path = config::path();
        let config = Config { look: Look::read().unwrap_or_default(), ..Config::load(&path, Config::default) };
        let store = Rc::new(Self {
            preview: Preview::start(config.clone()),
            draft: RefCell::new(Draft::new(config)),
            path,
            monitors: ask_niri(),
            resets: RefCell::default(),
            follows: RefCell::default(),
            watching: RefCell::default(),
            turn: Cell::default(),
            hearing: Cell::default(),
            again: Cell::default(),
            frame: frame.clone(),
            toasts: toasts.clone(),
            busy: Cell::new(false),
        });
        store.watch();
        store
    }

    fn watch(self: &Rc<Self>) {
        let file = gio::File::for_path(&self.path);
        let Ok(file) = file.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) else { return };
        let look = gio::Settings::new(LOOK);
        let hearing = Rc::downgrade(self);
        let hear = move || {
            if let Some(store) = hearing.upgrade() {
                glib::spawn_future_local(async move { store.catch_up().await });
            }
        };
        let heard = hear.clone();
        file.connect_changed(move |_, _, _, _| heard());
        look.connect_changed(None, move |_, _| hear());
        self.watching.replace(Some((file, look)));
    }

    pub fn config(&self) -> Ref<'_, Config> {
        Ref::map(self.draft.borrow(), Draft::now)
    }

    pub fn monitors(&self) -> &[Monitor] {
        &self.monitors
    }

    pub fn outputs(&self) -> Vec<Output> {
        displays::merge(&self.config().outputs, &self.monitors)
    }

    pub fn saved_outputs(&self) -> Vec<Output> {
        displays::merge(&self.draft.borrow().saved().outputs, &self.monitors)
    }

    pub fn changed(&self) -> bool {
        self.draft.borrow().changed()
    }

    pub fn change(&self, change: impl FnOnce(&mut Config)) {
        self.draft.borrow_mut().edit(change);
        self.turn.set(self.turn.get().wrapping_add(1));
        self.follow();
    }

    pub fn arrange(&self, outputs: Vec<Output>) {
        self.draft.borrow_mut().arrange(outputs, &self.monitors);
        self.follow();
    }

    pub fn keep_up<W: IsA<glib::Object>>(&self, widget: &W, show: impl Fn(&W, &Config) + 'static) {
        let widget = widget.downgrade();
        let follow = move |config: &Config| widget.upgrade().map(|widget| show(&widget, config)).is_some();
        self.follows.borrow_mut().push(Box::new(follow));
    }

    pub fn on_reset(&self, show: impl Fn() + 'static) {
        self.resets.borrow_mut().push(Box::new(show));
    }

    pub fn undo(&self) {
        self.draft.borrow_mut().undo();
        self.reset();
    }

    pub fn undo_displays(&self) {
        self.arrange(self.saved_outputs());
        self.reset();
    }

    pub fn save(&self) -> bool {
        if !self.changed() {
            return true;
        }
        if let Err(error) = self.settle() {
            self.say(&error);
        }
        let saved = {
            let config = self.config();
            config.save_settings(&self.path, self.draft.borrow().saved()).and_then(|written| {
                kdl::apply(&written, &config::dir().join("niri"))?;
                Ok(written)
            })
        };
        let done = saved.is_ok();
        match saved {
            Ok(written) => self.draft.borrow_mut().accept(written),
            Err(error) => self.say(&say!("Could not save: {}", error)),
        }
        self.follow();
        done
    }

    pub fn say(&self, text: &str) {
        self.toasts.add_toast(adw::Toast::builder().title(text).use_markup(false).build());
    }

    fn reset(&self) {
        self.follow();
        for show in self.resets.borrow().iter() {
            show();
        }
    }

    pub async fn catch_up(&self) {
        self.again.set(true);
        if self.hearing.replace(true) {
            return;
        }
        while self.again.take() && !self.busy.get() {
            let (turn, rested, path) = (self.turn.get(), self.preview.rest(), self.path.clone());
            let read = move || {
                let _ = rested.recv();
                Some(Config { look: Look::read()?, ..Config::read(&path)? })
            };
            let seen = gio::spawn_blocking(read).await.ok().flatten();
            if self.turn.get() != turn {
                self.again.set(true);
            } else if let Some(seen) = seen.filter(|_| !self.busy.get()) {
                self.hear(seen);
            }
        }
        self.hearing.set(false);
    }

    fn hear(&self, seen: Config) {
        let before = self.config().clone();
        self.draft.borrow_mut().hear(seen);
        let now = self.config().clone();
        self.preview.already(self.draft.borrow().saved().seen_with(&now));
        self.follow();
        if now == before {
            return;
        }
        let mut follows = self.follows.take();
        follows.retain(|follow| follow(&now));
        self.follows.borrow_mut().extend(follows);
        if before.with_toggles_of(&now) != now {
            self.resets.borrow().iter().for_each(|show| show());
        }
    }

    pub fn settle(&self) -> Result<(), String> {
        self.preview.settle()
    }

    fn follow(&self) {
        self.frame.set_reveal_bottom_bars(self.changed());
        let draft = self.draft.borrow();
        self.preview.show(draft.saved(), draft.now());
    }
}
