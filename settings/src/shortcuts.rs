use crate::{
    columns,
    fade::{self, Stage},
    rows,
    store::Store,
};
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use niri_shell::{
    config,
    niri::Socket,
    shortcuts::{self, Group, Moved, Shortcut},
};
use niri_shell_tongue::say;
use std::{cell::RefCell, path::PathBuf, process::Command, rc::Rc};

const HELD: [(gdk::ModifierType, &str); 4] = [
    (gdk::ModifierType::SUPER_MASK, "Mod"),
    (gdk::ModifierType::CONTROL_MASK, "Ctrl"),
    (gdk::ModifierType::ALT_MASK, "Alt"),
    (gdk::ModifierType::SHIFT_MASK, "Shift"),
];

fn main_file() -> PathBuf {
    config::dir().join("niri/config.kdl")
}

fn main_text() -> String {
    std::fs::read_to_string(main_file()).unwrap_or_default()
}

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let search = gtk::SearchEntry::builder().placeholder_text(say!("Search shortcuts")).build();
    let (blocks, reset) = fill(store, &search);
    let board = columns::framed(&blocks);
    board.add_css_class("joined");
    columns::page(&[search.upcast(), board, reset], &[])
}

struct Line {
    row: adw::ActionRow,
    title: String,
    keys: RefCell<String>,
    caps: Stage,
    undo: gtk::Button,
}

impl Line {
    fn fits(&self, wanted: &str) -> bool {
        let name = format!("{} {}", self.title, shortcuts::caps(&self.keys.borrow()).join(" ")).to_lowercase();
        wanted.split_whitespace().all(|word| name.contains(word))
    }
}

struct Board {
    store: Rc<Store>,
    lines: RefCell<Vec<Rc<Line>>>,
    moved: RefCell<Moved>,
    reset: adw::PreferencesGroup,
}

impl Board {
    fn follow(&self) {
        let moved = self.moved.borrow();
        for line in self.lines.borrow().iter() {
            let first = moved.first(&line.keys.borrow()).map(str::to_owned);
            if let Some(first) = &first {
                line.undo.set_tooltip_text(Some(&say!("Back to {}", shortcuts::caps(first).join(" "))));
            }
            line.undo.set_sensitive(first.is_some());
            fade::reveal(&line.undo, first.is_some());
        }
        fade::reveal(&self.reset, !moved.is_empty());
    }

    fn wear(&self, line: &Line, keys: &str) {
        if *line.keys.borrow() != keys {
            line.caps.show(&keys_shown(keys));
            line.keys.replace(keys.to_owned());
        }
    }

    async fn write(&self, job: impl FnOnce() -> Result<Moved, String> + Send + 'static) -> bool {
        match gio::spawn_blocking(job).await {
            Ok(Ok(moved)) => {
                self.moved.replace(moved);
                return true;
            }
            Ok(Err(error)) => self.store.say(&error),
            Err(_) => self.store.say(say!("The job was cut short")),
        }
        false
    }

    async fn change(&self, line: &Line) {
        let old = line.keys.borrow().clone();
        let Some(new) = ask(&line.row, &line.title, &old).await else { return };
        let (mut moved, wanted) = (self.moved.borrow().clone(), new.clone());
        let job = move || {
            let text =
                shortcuts::rebind(&main_text(), &old, &wanted).map_err(|taken| say!("Already used: {}", taken))?;
            moved.note(&old, &wanted);
            put(&text, moved)
        };
        if self.write(job).await {
            self.wear(line, &new);
            self.follow();
        }
    }

    async fn back(&self, only: Option<&Line>) {
        let before = self.moved.borrow().clone();
        let (mut moved, one) = (before.clone(), only.map(|line| line.keys.borrow().clone()));
        let job = move || {
            let text = moved.undo(&main_text(), one.as_deref()).map_err(|taken| say!("Already used: {}", taken))?;
            moved.forget(one.as_deref());
            put(&text, moved)
        };
        if self.write(job).await {
            let lines = self.lines.borrow().clone();
            for line in lines.iter().filter(|line| only.is_none_or(|only| std::ptr::eq(only, line.as_ref()))) {
                let keys = line.keys.borrow().clone();
                self.wear(line, before.first(&keys).unwrap_or(&keys));
            }
            self.follow();
        }
    }
}

fn put(text: &str, moved: Moved) -> Result<Moved, String> {
    shortcuts::save(&main_file(), text, |draft| {
        let answer = Command::new("niri").args(["validate", "-c"]).arg(draft).output();
        answer.is_ok_and(|answer| answer.status.success())
    })?;
    moved.save(&Moved::file())?;
    if let Ok(niri) = Socket::from_env() {
        niri.act("LoadConfigFile", serde_json::json!({}));
    }
    Ok(moved)
}

fn fill(store: &Rc<Store>, search: &gtk::SearchEntry) -> (gtk::Box, gtk::Widget) {
    let all = shortcuts::parse(&main_text());
    let reset = adw::ButtonRow::builder().title(say!("Reset All Shortcuts…")).build();
    reset.add_css_class("destructive-action");
    let board = Rc::new(Board {
        store: store.clone(),
        lines: RefCell::default(),
        moved: RefCell::new(Moved::load(&Moved::file())),
        reset: rows::group("", &[reset.clone().upcast()]),
    });
    let mut blocks = Vec::new();
    for (kind, title) in Group::ALL {
        let ours = all.iter().filter(|shortcut| shortcut.group == kind);
        let lines: Vec<Rc<Line>> = ours.map(|shortcut| line(&board, shortcut)).collect();
        if !lines.is_empty() {
            let rows: Vec<gtk::Widget> = lines.iter().map(|line| line.row.clone().upcast()).collect();
            let block = rows::group(say(title), &rows);
            blocks.push((block, lines));
        }
    }
    let mut left = 0;
    let (mut sum, half) = (0, all.len().div_ceil(2));
    for (_, lines) in &blocks {
        if sum < half {
            left += 1;
        }
        sum += lines.len();
    }
    let groups: Vec<gtk::Widget> = blocks.iter().map(|(block, _)| block.clone().upcast()).collect();
    let (first, second) = groups.split_at(left);
    let whole = columns::pair(first, second);
    fade::hide(&board.reset);
    board.follow();
    let asked = board.clone();
    reset.connect_activated(move |row| {
        let (board, row) = (asked.clone(), row.clone());
        glib::spawn_future_local(async move {
            let detail = say!("Every shortcut you changed here goes back to its first keys.");
            if rows::sure(&row, say!("Reset all shortcuts?"), detail, say!("Reset")).await {
                board.back(None).await;
            }
        });
    });
    search.connect_search_changed(move |search| {
        let wanted = search.text().to_lowercase();
        for (block, lines) in &blocks {
            lines.iter().for_each(|line| fade::reveal(&line.row, line.fits(&wanted)));
            fade::reveal(block, lines.iter().any(|line| line.fits(&wanted)));
        }
    });
    (whole, board.reset.clone().upcast())
}

fn keys_shown(keys: &str) -> gtk::Box {
    let shelf = gtk::Box::builder().spacing(6).halign(gtk::Align::End).valign(gtk::Align::Center).build();
    for cap in shortcuts::caps(keys) {
        shelf.append(&gtk::Label::builder().label(cap).css_classes(["keycap"]).build());
    }
    shelf
}

fn line(board: &Rc<Board>, shortcut: &Shortcut) -> Rc<Line> {
    let row = adw::ActionRow::builder().use_markup(false).activatable(true).build();
    row.set_title(&shortcut.title);
    let caps = Stage::replacing();
    caps.stack.set_hhomogeneous(false);
    caps.show(&keys_shown(&shortcut.keys));
    let undo = rows::small_button("edit-undo-symbolic", "");
    fade::hide(&undo);
    row.add_suffix(&undo);
    row.add_suffix(&caps.stack);
    let (keys, title) = (RefCell::new(shortcut.keys.clone()), shortcut.title.clone());
    let line = Rc::new(Line { row: row.clone(), title, keys, caps, undo: undo.clone() });
    board.lines.borrow_mut().push(line.clone());
    let (ours, one) = (board.clone(), line.clone());
    row.connect_activated(move |_| {
        let (board, line) = (ours.clone(), one.clone());
        glib::spawn_future_local(async move { board.change(&line).await });
    });
    let (board, one) = (board.clone(), line.clone());
    undo.connect_clicked(move |button| {
        button.set_sensitive(false);
        let (board, line) = (board.clone(), one.clone());
        glib::spawn_future_local(async move {
            board.back(Some(&line)).await;
            board.follow();
        });
    });
    line
}

fn pressed(key: gdk::Key, code: u32, state: gdk::ModifierType) -> Option<String> {
    let held: Vec<&'static str> =
        HELD.iter().filter(|(mask, _)| state.contains(*mask)).map(|(_, name)| *name).collect();
    let plain = gdk::Display::default().and_then(|display| display.map_keycode(code));
    let plain = plain.and_then(|keys| keys.into_iter().find(|(place, _)| place.group() == 0 && place.level() == 0));
    let key = plain.map_or(key, |(_, key)| key);
    shortcuts::combine(&held, &key.name()?)
}

async fn ask(row: &adw::ActionRow, title: &str, old: &str) -> Option<String> {
    let dialog = adw::AlertDialog::new(Some(title), Some(say!("Press the new keys")));
    dialog.add_responses(&[("no", say!("Cancel")), ("yes", say!("Set"))]);
    dialog.set_response_appearance("yes", adw::ResponseAppearance::Suggested);
    dialog.set_response_enabled("yes", false);
    dialog.set_default_response(Some("yes"));
    dialog.set_close_response("no");
    let (caps, note) = (Stage::replacing(), Stage::replacing());
    let show = move |caps: &Stage, keys: &str| {
        let shelf = keys_shown(keys);
        shelf.set_halign(gtk::Align::Center);
        caps.show(&shelf);
    };
    show(&caps, old);
    note.show(&gtk::Label::new(Some(" ")));
    let inside = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
    inside.append(&caps.stack);
    inside.append(&note.stack);
    dialog.set_extra_child(Some(&inside));

    let (text, before, chosen) = (main_text(), old.to_owned(), Rc::new(RefCell::new(None)));
    let keys = gtk::EventControllerKey::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
    let (picked, asking) = (chosen.clone(), dialog.downgrade());
    keys.connect_key_pressed(move |_, key, code, state| {
        let alone = !HELD.iter().any(|(mask, _)| state.contains(*mask));
        if alone && matches!(key, gdk::Key::Escape | gdk::Key::Tab) {
            return glib::Propagation::Proceed;
        }
        if alone && matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) {
            if let Some(dialog) = asking.upgrade().filter(|_| picked.borrow().is_some()) {
                dialog.set_close_response("yes");
                dialog.close();
            }
            return glib::Propagation::Stop;
        }
        if let (Some(new), Some(dialog)) = (pressed(key, code, state), asking.upgrade()) {
            let taken = shortcuts::rebind(&text, &before, &new).err();
            show(&caps, &new);
            let told = taken.as_ref().map_or_else(|| " ".to_owned(), |taken| say!("Already used: {}", taken));
            note.show(&gtk::Label::builder().label(told).css_classes(["error"]).wrap(true).build());
            dialog.set_response_enabled("yes", taken.is_none() && new != before);
            picked.replace((taken.is_none() && new != before).then_some(new));
        }
        glib::Propagation::Stop
    });
    dialog.add_controller(keys);

    let window = row.root().and_downcast::<gtk::Window>();
    let surface = window.and_then(|window| window.surface()).and_downcast::<gdk::Toplevel>();
    if let Some(surface) = &surface {
        surface.inhibit_system_shortcuts(None::<&gdk::Event>);
    }
    let answer = dialog.choose_future(Some(row)).await;
    if let Some(surface) = &surface {
        surface.restore_system_shortcuts();
    }
    chosen.take().filter(|_| answer == "yes")
}
