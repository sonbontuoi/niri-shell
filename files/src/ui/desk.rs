use super::{entry::Entry, jobs::Job, painter::Painter, window::Win};
use crate::core::{
    history::History,
    marks::{self, Mark},
    place::Place,
    prefs::Prefs,
    save,
    stars::Stars,
    trash::Bin,
};
use gtk::{gio, glib, prelude::*};
use std::{
    cell::{Cell, OnceCell, Ref, RefCell},
    path::PathBuf,
    rc::Rc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    Prefs,
    Stars,
    Marks,
    Cut,
    Jobs,
    History,
}

type Ear = Rc<dyn Fn(News) -> bool>;

pub struct Desk {
    pub app: adw::Application,
    pub stars: RefCell<Stars>,
    pub history: RefCell<History>,
    pub cut: RefCell<Vec<String>>,
    pub closed: RefCell<Vec<Place>>,
    pub jobs: RefCell<Vec<Rc<Job>>>,
    pub windows: RefCell<Vec<Rc<Win>>>,
    pub painter: Painter,
    pub volumes: gio::VolumeMonitor,
    prefs: RefCell<Prefs>,
    ears: RefCell<Vec<Ear>>,
    saving: Cell<bool>,
    watch: RefCell<Option<gio::FileMonitor>>,
}

thread_local! {
    static DESK: OnceCell<Rc<Desk>> = const { OnceCell::new() };
}

pub fn desk() -> Rc<Desk> {
    DESK.with(|desk| desk.get().cloned()).expect("the desk exists before any window")
}

fn prefs_path() -> PathBuf {
    glib::user_config_dir().join("niri-shell/files.ini")
}

fn marks_path() -> PathBuf {
    glib::user_config_dir().join("gtk-3.0/bookmarks")
}

impl Desk {
    pub fn open(app: &adw::Application) {
        let desk = Rc::new(Self {
            app: app.clone(),
            stars: RefCell::new(Stars::load(glib::user_data_dir().join("niri-shell/starred"))),
            history: RefCell::default(),
            cut: RefCell::default(),
            closed: RefCell::default(),
            jobs: RefCell::default(),
            windows: RefCell::default(),
            painter: Painter::start(),
            volumes: gio::VolumeMonitor::get(),
            prefs: RefCell::new(Prefs::load(&prefs_path())),
            ears: RefCell::default(),
            saving: Cell::default(),
            watch: RefCell::default(),
        });
        let file = gio::File::for_path(marks_path());
        if let Ok(watch) = file.monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE) {
            watch.connect_changed(|_, _, _, event| {
                if event == gio::FileMonitorEvent::ChangesDoneHint || event == gio::FileMonitorEvent::Deleted {
                    self::desk().tell(News::Marks);
                }
            });
            desk.watch.replace(Some(watch));
        }
        DESK.with(|own| own.set(desk)).ok();
    }

    pub fn tell(&self, news: News) {
        let ears = self.ears.borrow().clone();
        let deaf: Vec<Ear> = ears.into_iter().filter(|ear| !ear(news)).collect();
        self.ears.borrow_mut().retain(|ear| !deaf.iter().any(|gone| Rc::ptr_eq(gone, ear)));
    }

    pub fn hear(&self, ear: impl Fn(News) -> bool + 'static) {
        self.ears.borrow_mut().push(Rc::new(ear));
    }

    pub fn prefs(&self) -> Ref<'_, Prefs> {
        self.prefs.borrow()
    }

    pub fn change(&self, change: impl FnOnce(&mut Prefs)) {
        let before = self.prefs.borrow().clone();
        change(&mut self.prefs.borrow_mut());
        if *self.prefs.borrow() == before {
            return;
        }
        self.tell(News::Prefs);
        if !self.saving.replace(true) {
            super::fade::after(300, || self::desk().save_prefs());
        }
    }

    pub fn save_prefs(&self) {
        self.saving.set(false);
        if let Err(error) = self.prefs.borrow().save(&prefs_path()) {
            eprintln!("could not save the settings: {error}");
        }
    }

    pub fn marks(&self) -> Vec<Mark> {
        if let Ok(text) = std::fs::read_to_string(marks_path()) {
            return marks::parse(&text);
        }
        use glib::UserDirectory::{Documents, Downloads, Music, Pictures, Videos};
        let usual = [Documents, Downloads, Music, Pictures, Videos].into_iter().filter_map(glib::user_special_dir);
        let usual = usual.filter(|path| *path != glib::home_dir() && path.is_dir());
        usual.map(|path| Mark { file: gio::File::for_path(path), label: None }).collect()
    }

    pub fn set_marks(&self, marks: &[Mark]) {
        if let Err(error) = save(&marks_path(), &marks::write(marks)) {
            eprintln!("could not save the bookmarks: {error}");
        }
        self.tell(News::Marks);
    }

    pub fn marked(&self, file: &gio::File) -> bool {
        self.marks().iter().any(|mark| mark.file.equal(file))
    }

    pub fn mark(&self, file: &gio::File, on: bool) {
        let mut marks = self.marks();
        marks.retain(|mark| !mark.file.equal(file));
        if on {
            marks.push(Mark { file: file.clone(), label: None });
        }
        self.set_marks(&marks);
    }

    pub fn star(&self, entries: &[Entry], on: bool) {
        let files: Vec<gio::File> = entries.iter().map(Entry::file).collect();
        self.stars.borrow_mut().set(&files, on);
        entries.iter().for_each(Entry::touch);
        self.tell(News::Stars);
    }

    pub fn set_cut(&self, files: &[gio::File]) {
        self.cut.replace(files.iter().map(|file| file.uri().into()).collect());
        self.tell(News::Cut);
    }

    pub fn is_cut(&self, uri: &str) -> bool {
        self.cut.borrow().iter().any(|cut| cut == uri)
    }

    pub fn mounts(&self) -> Vec<(gio::File, String)> {
        let mounts = self.volumes.mounts().into_iter().filter(|mount| !mount.is_shadowed());
        mounts.map(|mount| (mount.default_location(), mount.name().to_string())).collect()
    }

    pub fn title(&self, place: &Place) -> String {
        place.title(&glib::home_dir(), &self.mounts())
    }

    pub fn find(&self, window: &adw::ApplicationWindow) -> Option<Rc<Win>> {
        self.windows.borrow().iter().find(|win| win.window == *window).cloned()
    }

    pub fn active(&self) -> Option<Rc<Win>> {
        let active = self.app.active_window().and_downcast::<adw::ApplicationWindow>();
        active.and_then(|window| self.find(&window)).or_else(|| self.windows.borrow().last().cloned())
    }

    pub fn bin(&self) -> Bin {
        Bin::mine()
    }
}
