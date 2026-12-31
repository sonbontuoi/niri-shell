use super::{
    chooser,
    desk::desk,
    entry::Entry,
    forms, jobs, many, properties, questions, settings,
    view::{self, View},
    window::{Win, first_folder},
};
use crate::{
    core::{
        archive,
        clip::{self, Clip},
        order::Order,
        place::Place,
        trash::Kept,
    },
    work::Task,
};
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use niri_shell_tongue::{say, word};
use std::{path::PathBuf, process::Command, rc::Rc};

type Run = fn(&Rc<Win>, &View);

pub type Keys = (&'static str, &'static [(&'static str, &'static str)]);

pub const KEYS: [Keys; 5] = [
    (
        word!("Actions"),
        &[
            (word!("Open"), "Return"),
            (word!("Open in New Tab"), "<Control>Return"),
            (word!("Open in New Window"), "<Shift>Return"),
            (word!("Open Item Location"), "<Control><Alt>o"),
            (word!("Cut"), "<Control>x"),
            (word!("Copy"), "<Control>c"),
            (word!("Paste"), "<Control>v"),
            (word!("Create Link to Copied Item"), "<Control>m"),
            (word!("New Folder"), "<Shift><Control>n"),
            (word!("Rename"), "F2"),
            (word!("Move to Trash"), "Delete"),
            (word!("Delete Permanently"), "<Shift>Delete"),
            (word!("Undo"), "<Control>z"),
            (word!("Redo"), "<Shift><Control>z"),
            (word!("Properties"), "<Alt>Return"),
            (word!("Open Current Folder in Terminal"), "<Control>period"),
            (word!("Open Current Folder Menu"), "F10"),
            (word!("Open Context Menu"), "<Shift>F10"),
        ],
    ),
    (
        word!("Select"),
        &[
            (word!("Select All"), "<Control>a"),
            (word!("Invert Selection"), "<Shift><Control>i"),
            (word!("Select Items Matching"), "<Control>s"),
        ],
    ),
    (
        word!("Navigation"),
        &[
            (word!("Go Back"), "<Alt>Left"),
            (word!("Go Forward"), "<Alt>Right"),
            (word!("Go Up"), "<Alt>Up"),
            (word!("Go Down"), "<Alt>Down"),
            (word!("Go to Home Folder"), "<Alt>Home"),
            (word!("Enter Location"), "<Control>l"),
            (word!("Search Current Folder"), "<Control>f"),
            (word!("Search Everywhere"), "<Shift><Control>f"),
            (word!("Bookmark Current Folder"), "<Control>d"),
        ],
    ),
    (
        word!("View"),
        &[
            (word!("List View"), "<Control>1"),
            (word!("Grid View"), "<Control>2"),
            (word!("Zoom In"), "<Control>plus"),
            (word!("Zoom Out"), "<Control>minus"),
            (word!("Reset Zoom"), "<Control>0"),
            (word!("Show Hidden Files"), "<Control>h"),
            (word!("Show Sidebar"), "F9"),
            (word!("Reload"), "F5"),
        ],
    ),
    (
        word!("Windows & Tabs"),
        &[
            (word!("New Window"), "<Control>n"),
            (word!("New Tab"), "<Control>t"),
            (word!("Close Tab"), "<Control>w"),
            (word!("Restore Tab"), "<Shift><Control>t"),
            (word!("Next Tab"), "<Control>Page_Down"),
            (word!("Previous Tab"), "<Control>Page_Up"),
            (word!("Show All Tabs"), "<Shift><Control>o"),
            (word!("Go to Tab"), "<Alt>1...9"),
            (word!("Preferences"), "<Control>comma"),
            (word!("Keyboard Shortcuts"), "<Control>question"),
        ],
    ),
];

const ACTS: &[(&str, &[&str], Run)] = &[
    ("new-tab", &["<Control>t"], |win, view| win.add_tab(view.place(), &[], true)),
    ("close-tab", &["<Control>w"], |win, view| win.tabs.close_page(&win.tabs.page(view))),
    ("restore-tab", &["<Shift><Control>t"], |win, _| {
        let place = desk().closed.borrow_mut().pop();
        place.into_iter().for_each(|place| win.add_tab(place, &[], true));
    }),
    ("next-tab", &["<Control>Page_Down"], |win, _| {
        win.tabs.select_next_page();
    }),
    ("previous-tab", &["<Control>Page_Up"], |win, _| {
        win.tabs.select_previous_page();
    }),
    ("overview", &["<Shift><Control>o"], |win, _| win.overview.set_open(true)),
    ("back", &["<Alt>Left"], |_, view| view.walk(true)),
    ("forward", &["<Alt>Right"], |_, view| view.walk(false)),
    ("up", &["<Alt>Up"], |_, view| view.up()),
    ("home", &["<Alt>Home"], |win, _| win.go(Place::home())),
    ("reload", &["F5", "<Control>r"], |_, view| view.reload()),
    ("search", &["<Control>f"], |win, _| win.find(false)),
    ("search-everywhere", &["<Shift><Control>f"], |win, _| win.find(true)),
    ("location", &["<Control>l"], |win, _| win.type_address(None)),
    ("list", &["<Control>1"], |_, _| desk().change(|prefs| prefs.grid = false)),
    ("grid", &["<Control>2"], |_, _| desk().change(|prefs| prefs.grid = true)),
    ("toggle-look", &[], |_, _| desk().change(|prefs| prefs.grid = !prefs.grid)),
    ("zoom-in", &["<Control>plus", "<Control>equal", "<Control>KP_Add"], |_, _| view::zoom(1)),
    ("zoom-out", &["<Control>minus", "<Control>KP_Subtract"], |_, _| view::zoom(-1)),
    ("zoom-reset", &["<Control>0"], |_, _| view::zoom(0)),
    ("sidebar", &["F9"], |win, _| win.split.set_show_sidebar(!win.split.shows_sidebar())),
    ("menu", &["F10"], |win, _| win.open_menu()),
    ("undo", &[], |_, _| jobs::undo(true)),
    ("redo", &[], |_, _| jobs::undo(false)),
    ("bookmark", &["<Control>d"], |_, view| {
        if let Some(folder) = view.folder() {
            desk().mark(&folder, !desk().marked(&folder));
        }
    }),
    ("preferences", &["<Control>comma"], |win, _| settings::show(&win.window)),
    ("columns", &[], |win, _| settings::columns(&win.window)),
    ("shortcuts", &["<Control>question"], |win, _| settings::shortcuts(&win.window)),
    ("about", &[], |win, _| settings::about(&win.window)),
    ("copy-location", &[], |win, view| properties::copy_text(&win.window, &view.place().address())),
    ("empty-trash", &[], |_, _| empty_trash()),
    ("folder-properties", &[], |win, view| {
        if let Some(entry) = own_entry(view) {
            properties::show(&win.window, &[entry]);
        }
    }),
    ("open-folder-with", &[], |win, view| {
        if let Some(entry) = own_entry(view) {
            chooser::open(&win.window, &[entry]);
        }
    }),
];

const VIEW_ACTS: &[(&str, &[&str], Run)] = &[
    ("new-folder", &["<Shift><Control>n"], |_, view| {
        if let Some(folder) = view.folder() {
            forms::new_folder(view, &folder);
        }
    }),
    ("open", &["Return", "KP_Enter", "<Control>o", "<Alt>Down"], |win, view| open(win, view, &view.selected())),
    ("open-tab", &["<Control>Return"], |win, view| {
        folders(view).into_iter().for_each(|folder| win.add_tab(Place::Folder(folder), &[], false));
    }),
    ("open-window", &["<Shift>Return"], |_, view| folders(view).iter().for_each(|folder| Win::open(folder, &[]))),
    ("open-with", &[], |win, view| chooser::open(&win.window, &view.selected())),
    ("open-location", &["<Control><Alt>o"], |win, view| {
        let Some(file) = view.selected().first().map(Entry::file) else { return };
        if let Some(parent) = file.parent() {
            win.go(Place::Folder(parent));
            win.view().iter().for_each(|view| view.choose(std::slice::from_ref(&file)));
        }
    }),
    ("cut", &["<Control>x"], |win, view| copy(win, view, true)),
    ("copy", &["<Control>c"], |win, view| copy(win, view, false)),
    ("paste", &["<Control>v"], |win, view| {
        if let Some(folder) = view.folder() {
            paste(win, folder, false);
        }
    }),
    ("paste-into", &[], |win, view| {
        if let Some(folder) = first_folder(&view.selected()) {
            paste(win, folder, false);
        }
    }),
    ("link", &["<Control>m"], |win, view| {
        let Some(folder) = view.folder() else { return };
        match view.selected() {
            chosen if chosen.is_empty() => paste(win, folder, true),
            chosen => jobs::start(Task::Link { files: chosen.iter().map(Entry::file).collect(), into: folder }),
        }
    }),
    ("move-to", &[], |win, view| {
        elsewhere(win, view, say!("Select Move Destination"), |files, into| Task::Move { files, into })
    }),
    ("copy-to", &[], |win, view| {
        elsewhere(win, view, say!("Select Copy Destination"), |files, into| Task::Copy { files, into })
    }),
    ("rename", &["F2"], |win, view| match &view.selected()[..] {
        [] => {}
        [one] => forms::rename(view, one),
        several => many::show(&win.window, several),
    }),
    ("compress", &[], |_, view| {
        let files: Vec<gio::File> = view.selected().iter().map(Entry::file).collect();
        if let Some(folder) = view.folder().or_else(|| files.first()?.parent()) {
            forms::compress(view, &folder, files);
        }
    }),
    ("email", &[], |_, view| {
        let Some(tool) = mailer() else { return };
        let mut command = Command::new(tool);
        let files =
            view.selected().into_iter().filter(|entry| !entry.facts().folder).filter_map(|entry| entry.file().path());
        for path in files {
            command.arg("--attach").arg(path);
        }
        if let Err(error) = command.spawn() {
            questions::fail(say!("Could Not Write an Email"), &error.to_string());
        }
    }),
    ("extract", &[], |_, view| extract(&view.selected())),
    ("extract-to", &[], |win, view| {
        elsewhere(win, view, say!("Select Extract Destination"), |files, into| Task::Unpack { files, into })
    }),
    ("trash", &["Delete", "KP_Delete"], |win, view| {
        if view.trash() {
            return delete(win, view);
        }
        jobs::start(Task::Trash(view.selected().iter().map(Entry::file).collect()));
    }),
    ("delete", &["<Shift>Delete", "<Shift>KP_Delete"], delete),
    ("restore", &[], |_, view| jobs::start(Task::Restore(kept(&view.selected())))),
    ("star", &[], |_, view| desk().star(&view.selected(), true)),
    ("unstar", &[], |_, view| desk().star(&view.selected(), false)),
    ("properties", &["<Alt>Return"], |win, view| match view.selected() {
        chosen if chosen.is_empty() => {
            own_entry(view).iter().for_each(|entry| properties::show(&win.window, std::slice::from_ref(entry)))
        }
        chosen => properties::show(&win.window, &chosen),
    }),
    ("terminal", &["<Control>period"], |_, view| {
        let folder = first_folder(&view.selected()).filter(|_| view.selected().len() == 1).or_else(|| view.folder());
        let path = folder.and_then(|folder| folder.path());
        if let Some((path, (_, tool))) = path.zip(terminal())
            && let Err(error) = Command::new(tool).current_dir(path).spawn()
        {
            questions::fail(say!("Could Not Open the Terminal"), &error.to_string());
        }
    }),
    ("select-all", &["<Control>a"], |_, view| view.select_all()),
    ("invert", &["<Shift><Control>i"], |_, view| view.invert()),
    ("pattern", &["<Control>s"], |_, view| forms::pattern(view)),
    ("undo-here", &["<Control>z"], |_, _| jobs::undo(true)),
    ("redo-here", &["<Shift><Control>z"], |_, _| jobs::undo(false)),
    ("context-menu", &["<Shift>F10", "Menu"], |_, view| super::menus::pop_up(view, view.spot())),
];

const NEEDS_CHOICE: [&str; 18] = [
    "open",
    "open-tab",
    "open-window",
    "open-with",
    "open-location",
    "cut",
    "copy",
    "move-to",
    "copy-to",
    "rename",
    "compress",
    "email",
    "extract",
    "extract-to",
    "trash",
    "delete",
    "star",
    "unstar",
];
const NOT_IN_TRASH: [&str; 10] =
    ["open-tab", "open-window", "cut", "move-to", "rename", "compress", "extract", "star", "unstar", "open-location"];

pub fn install(win: &Rc<Win>) {
    for (name, _, run) in ACTS.iter().chain(VIEW_ACTS) {
        let action = gio::SimpleAction::new(name, None);
        let own = Rc::downgrade(win);
        action.connect_activate(move |_, _| {
            if let Some((win, view)) = own.upgrade().and_then(|win| Some((win.clone(), win.view()?))) {
                run(&win, &view);
            }
        });
        win.window.add_action(&action);
    }
    let hidden = gio::SimpleAction::new_stateful("hidden", None, &desk().prefs().hidden.to_variant());
    hidden.connect_activate(|_, _| desk().change(|prefs| prefs.hidden = !prefs.hidden));
    win.window.add_action(&hidden);
    let sort = gio::SimpleAction::new_stateful("sort", Some(glib::VariantTy::STRING), &"name".to_variant());
    let own = Rc::downgrade(win);
    sort.connect_activate(move |_, word| {
        let parsed = word.and_then(|word| word.str()).and_then(Order::parse);
        if let (Some((by, back)), Some(view)) = (parsed, own.upgrade().and_then(|win| win.view())) {
            view.set_order(Order { by, back, ..view.order() }, true);
        }
    });
    win.window.add_action(&sort);
    let document = gio::SimpleAction::new("new-document", Some(glib::VariantTy::STRING));
    let own = Rc::downgrade(win);
    document.connect_activate(move |_, uri| {
        let folder = own.upgrade().and_then(|win| win.view()).and_then(|view| view.folder());
        if let (Some(uri), Some(into)) = (uri.and_then(|uri| uri.str()), folder) {
            let from = gio::File::for_uri(uri);
            let title = crate::work::title(&from);
            let name =
                crate::core::names::spare(&title, false, |name| crate::core::kind_of(&into.child(name)).is_some());
            jobs::start(Task::Make { into, name, from: Some(from) });
        }
    });
    win.window.add_action(&document);
    let tab = gio::SimpleAction::new("tab", Some(glib::VariantTy::INT32));
    let own = Rc::downgrade(win);
    tab.connect_activate(move |_, at| {
        let at = at.and_then(|at| at.get::<i32>()).unwrap_or_default();
        if let Some(win) = own.upgrade().filter(|win| at < win.tabs.n_pages()) {
            win.tabs.set_selected_page(&win.tabs.nth_page(at));
        }
    });
    win.window.add_action(&tab);
    let keys = gtk::ShortcutController::new();
    for (name, triggers, _) in VIEW_ACTS {
        for trigger in *triggers {
            let action = gtk::NamedAction::new(&format!("win.{name}"));
            keys.add_shortcut(gtk::Shortcut::new(gtk::ShortcutTrigger::parse_string(trigger), Some(action)));
        }
    }
    win.tabs.add_controller(keys);
}

pub fn set_keys(app: &adw::Application) {
    for (name, triggers, _) in ACTS {
        app.set_accels_for_action(&format!("win.{name}"), triggers);
    }
    app.set_accels_for_action("win.hidden", &["<Control>h"]);
    app.set_accels_for_action("app.new-window", &["<Control>n"]);
    for at in 0..9 {
        app.set_accels_for_action(&format!("win.tab({at})"), &[&format!("<Alt>{}", at + 1)]);
    }
}

pub fn refresh(win: &Win) {
    let Some(view) = win.view() else { return };
    let set = |name: &str, on: bool| {
        if let Some(action) = win.window.lookup_action(name).and_downcast::<gio::SimpleAction>() {
            action.set_enabled(on);
        }
    };
    let chosen = view.has_choice();
    let trash = view.trash();
    set("columns", !desk().prefs().grid);
    NEEDS_CHOICE.iter().for_each(|name| set(name, chosen && !(trash && NOT_IN_TRASH.contains(name))));
    let (back, forward) = view.ways();
    set("back", back);
    set("forward", forward);
    set("up", view.place().parent().is_some());
    let folder = view.folder().is_some();
    set("new-folder", folder);
    set("restore", chosen && trash);
    set("empty-trash", trash && view.has_items());
    let formats = win.window.clipboard().formats();
    let files = formats.contains_type(gdk::FileList::static_type())
        || [clip::GNOME, clip::URIS].iter().any(|kind| formats.contain_mime_type(kind));
    set("paste", folder && files);
    set("paste-into", files && chosen && !trash);
    let (undo, redo) = {
        let history = desk().history.borrow().clone();
        let (undo, redo) = history.labels();
        (undo.is_some(), redo.is_some())
    };
    ["undo", "undo-here"].iter().for_each(|name| set(name, undo));
    ["redo", "redo-here"].iter().for_each(|name| set(name, redo));
    let state = |name: &str, value: glib::Variant| {
        if let Some(action) = win.window.lookup_action(name).and_downcast::<gio::SimpleAction>() {
            action.set_state(&value);
        }
    };
    state("hidden", desk().prefs().hidden.to_variant());
    state("sort", view.order().word().to_variant());
    win.show_banner();
}

fn folders(view: &View) -> Vec<gio::File> {
    view.selected().iter().filter(|entry| entry.facts().folder).map(Entry::file).collect()
}

fn own_entry(view: &View) -> Option<Entry> {
    crate::core::facts::Facts::ask(&view.folder()?).map(|mut facts| {
        facts.name = desk().title(&view.place());
        Entry::new(facts)
    })
}

fn kept(entries: &[Entry]) -> Vec<(Kept, PathBuf)> {
    entries.iter().filter_map(|entry| Some((entry.facts().kept.clone()?, entry.facts().origin.clone()?))).collect()
}

pub fn own(app: &gio::AppInfo) -> bool {
    let id = app.id().unwrap_or_default();
    ["org.gnome.Nautilus.desktop", "dev.NiriShell.Files.desktop"].contains(&id.as_str())
}

pub fn open(win: &Rc<Win>, view: &View, entries: &[Entry]) {
    let (inside, files): (Vec<&Entry>, Vec<&Entry>) = entries.iter().partition(|entry| entry.facts().folder);
    match &inside[..] {
        [] => {}
        [one] if files.is_empty() => win.go(Place::Folder(one.file())),
        several => several.iter().for_each(|entry| win.add_tab(Place::Folder(entry.file()), &[], false)),
    }
    let mut groups: Vec<(gio::AppInfo, Vec<gio::File>)> = Vec::new();
    let (mut packed, mut unknown) = (Vec::new(), Vec::new());
    for entry in files {
        let kind = entry.facts().kind.clone();
        let app = gio::AppInfo::default_for_type(&kind, false).filter(|app| !own(app));
        match app {
            Some(app) => match groups.iter_mut().find(|(known, _)| known.equal(&app)) {
                Some((_, files)) => files.push(entry.file()),
                None => groups.push((app, vec![entry.file()])),
            },
            None if archive::available() && archive::opens(&kind) && !view.trash() => packed.push(entry.clone()),
            None => unknown.push(entry.clone()),
        }
    }
    groups.iter().for_each(|(app, files)| chooser::launch(app, files, &win.window));
    if !packed.is_empty() {
        extract(&packed);
    }
    if !unknown.is_empty() {
        chooser::open(&win.window, &unknown);
    }
}

fn extract(entries: &[Entry]) {
    let files: Vec<gio::File> = entries.iter().map(Entry::file).collect();
    if let Some(into) = files.first().and_then(|file| file.parent()) {
        jobs::start(Task::Unpack { files, into });
    }
}

fn delete(_: &Rc<Win>, view: &View) {
    let entries = view.selected();
    let what = match &entries[..] {
        [] => return,
        [one] => format!("“{}”", one.facts().name),
        several => say!("{} Items", several.len()),
    };
    glib::spawn_future_local(async move {
        if questions::delete(&what).await {
            erase(entries.iter().map(|entry| (entry.file(), entry.facts().kept.clone())).collect()).await;
        }
    });
}

async fn erase(files: Vec<(gio::File, Option<Kept>)>) {
    jobs::run(Task::Delete(files.iter().map(|(file, _)| file.clone()).collect())).await;
    for (_, kept) in files {
        if let Some(kept) = kept.filter(|kept| kept.file.symlink_metadata().is_err()) {
            let _ = std::fs::remove_file(kept.info);
        }
    }
}

pub fn empty_trash() {
    glib::spawn_future_local(async {
        if questions::empty_trash().await {
            let items = desk().bin().items();
            erase(items.into_iter().map(|item| (gio::File::for_path(&item.kept.file), Some(item.kept))).collect())
                .await;
        }
    });
}

fn copy(win: &Rc<Win>, view: &View, cut: bool) {
    let clip = Clip { cut, files: view.selected().iter().map(Entry::file).collect() };
    let bytes =
        |kind: &str, text: String| gdk::ContentProvider::for_bytes(kind, &glib::Bytes::from_owned(text.into_bytes()));
    let all = gdk::ContentProvider::new_union(&[
        bytes(clip::GNOME, clip.gnome()),
        bytes(clip::URIS, clip.uris()),
        bytes("text/plain;charset=utf-8", clip.plain()),
        bytes("text/plain", clip.plain()),
    ]);
    if win.window.clipboard().set_content(Some(&all)).is_ok() {
        desk().set_cut(if cut { &clip.files } else { &[] });
    }
}

async fn read_clip(clipboard: &gdk::Clipboard) -> Option<Clip> {
    let (stream, _) = clipboard.read_future(&[clip::GNOME, clip::URIS], glib::Priority::DEFAULT).await.ok()?;
    let mut all = Vec::new();
    loop {
        let bytes = stream.read_bytes_future(1 << 16, glib::Priority::DEFAULT).await.ok()?;
        if bytes.is_empty() {
            break;
        }
        all.extend_from_slice(&bytes);
    }
    Clip::parse(&String::from_utf8_lossy(&all))
}

fn paste(win: &Rc<Win>, into: gio::File, link: bool) {
    let clipboard = win.window.clipboard();
    glib::spawn_future_local(async move {
        let Some(Clip { cut, files }) = read_clip(&clipboard).await else { return };
        let task = match (link, cut) {
            (true, _) => Task::Link { files, into },
            (_, true) => Task::Move { files, into },
            _ => Task::Copy { files, into },
        };
        if jobs::run(task).await && cut && !link {
            let _ = clipboard.set_content(None::<&gdk::ContentProvider>);
            desk().set_cut(&[]);
        }
    });
}

fn elsewhere(win: &Rc<Win>, view: &View, title: &str, task: fn(Vec<gio::File>, gio::File) -> Task) {
    let files: Vec<gio::File> = view.selected().iter().map(Entry::file).collect();
    let dialog = gtk::FileDialog::builder().title(title).accept_label(say!("Select")).modal(true).build();
    dialog.set_initial_folder(view.folder().as_ref());
    let window = win.window.clone();
    glib::spawn_future_local(async move {
        if let Ok(into) = dialog.select_folder_future(Some(&window)).await {
            jobs::start(task(files, into));
        }
    });
}

pub fn mailer() -> Option<PathBuf> {
    gio::AppInfo::default_for_uri_scheme("mailto")?;
    glib::find_program_in_path("xdg-email")
}

pub fn terminal() -> Option<(String, PathBuf)> {
    let own = std::env::var("TERMINAL").ok();
    let known =
        ["alacritty", "kitty", "ghostty", "foot", "wezterm", "ptyxis", "kgx", "konsole", "gnome-terminal", "xterm"];
    own.iter().map(String::as_str).chain(known).find_map(|name| {
        let path = glib::find_program_in_path(name)?;
        let short = path.file_stem()?.to_string_lossy().into_owned();
        let mut letters = short.chars();
        let title = letters.next()?.to_uppercase().chain(letters).collect();
        Some((title, path))
    })
}
