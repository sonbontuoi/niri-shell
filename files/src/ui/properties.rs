use super::{
    chooser,
    desk::desk,
    drawn::{AWAY, drawn},
    entry::Entry,
    questions, tiles,
};
use crate::core::{format, kind_of};
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use niri_shell_tongue::{say, word};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

const WANTED: &str = "standard::*,time::*,unix::mode,owner::user,owner::group,access::can-write";
const LEVELS: [(&str, u32); 4] =
    [(word!("None"), 0), (word!("Read-Only"), 4), (word!("Read and Write"), 6), (word!("Write-Only"), 2)];
const FOLDERS: [(&str, u32); 4] = [
    (word!("None"), 0),
    (word!("Access Files"), 5),
    (word!("Create and Delete Files"), 7),
    (word!("List Files Only"), 4),
];
const WHO: [(&str, u32); 3] = [(word!("Owner"), 6), (word!("Group"), 3), (word!("Others"), 0)];

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let label = gtk::Label::builder().label(text).justify(gtk::Justification::Center).wrap(true);
    label.wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(classes.to_vec()).build()
}

fn fact(title: &str, value: &str) -> gtk::Widget {
    let row = adw::ActionRow::builder().title(title).css_classes(["property"]).subtitle_selectable(true);
    row.subtitle(glib::markup_escape_text(value)).build().upcast()
}

fn group(rows: &[gtk::Widget]) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    rows.iter().for_each(|row| group.add(row));
    group
}

#[derive(Default)]
struct Sum {
    files: AtomicU64,
    bytes: AtomicU64,
    ended: AtomicU64,
}

fn weigh(files: Vec<gio::File>, sum: &Sum, cancel: &gio::Cancellable) {
    let mut waiting = files;
    while let Some(file) = waiting.pop() {
        if cancel.is_cancelled() {
            return;
        }
        let Ok(items) = file.enumerate_children(
            "standard::name,standard::type,standard::size",
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            Some(cancel),
        ) else {
            continue;
        };
        for info in items.map_while(Result::ok) {
            sum.files.fetch_add(1, Ordering::Relaxed);
            if info.file_type() == gio::FileType::Directory {
                waiting.push(file.child(info.name()));
            } else {
                sum.bytes.fetch_add(u64::try_from(info.size()).unwrap_or_default(), Ordering::Relaxed);
            }
        }
    }
    sum.ended.store(1, Ordering::Relaxed);
}

fn count(entries: &[Entry], words: &gtk::Label) {
    let own: u64 = entries.iter().map(|entry| entry.facts().size).sum();
    let folders: Vec<gio::File> = entries.iter().filter(|entry| entry.facts().folder).map(Entry::file).collect();
    if folders.is_empty() {
        return words.set_text(&glib::format_size(own));
    }
    let (sum, cancel) = (Arc::new(Sum::default()), gio::Cancellable::new());
    let (adding, stop) = (sum.clone(), cancel.clone());
    std::thread::spawn(move || weigh(folders, &adding, &stop));
    words.connect_unrealize(move |_| cancel.cancel());
    let weak = words.downgrade();
    glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
        let Some(words) = weak.upgrade() else { return glib::ControlFlow::Break };
        let ended = sum.ended.load(Ordering::Relaxed) > 0;
        let (files, bytes) = (sum.files.load(Ordering::Relaxed), sum.bytes.load(Ordering::Relaxed) + own);
        words.set_text(&match files {
            0 if ended => say!("Empty folder").into(),
            _ => format!("{}, {}", format::items(u32::try_from(files).unwrap_or(u32::MAX)), glib::format_size(bytes)),
        });
        if ended { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
    });
}

pub fn show(over: &impl IsA<gtk::Widget>, entries: &[Entry]) {
    let Some(first) = entries.first() else { return };
    let single = entries.len() == 1;
    let (file, facts) = (first.file(), first.facts().clone());
    let info = file.query_info(WANTED, gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE).ok();

    let head = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
    head.append(&tiles::picture_of(first, 96));
    let title = if single { facts.name.clone() } else { say!("{} Items", entries.len()) };
    let name = label(&title, &["title-2"]);
    name.set_selectable(true);
    name.set_margin_top(6);
    head.append(&name);
    if single && !facts.folder {
        head.append(&label(&gio::content_type_get_description(&facts.kind), &[]));
    }
    let size = label("", &["numeric"]);
    count(entries, &size);
    head.append(&size);
    if single && facts.folder {
        let free = file.query_filesystem_info("filesystem::free", gio::Cancellable::NONE);
        if let Ok(free) = free {
            head.append(&label(
                &say!("{} Free", glib::format_size(free.attribute_uint64("filesystem::free"))),
                &["caption"],
            ));
        }
    }
    let page = adw::PreferencesPage::new();
    let top = adw::PreferencesGroup::new();
    top.add(&head);
    page.add(&top);

    let mut places = Vec::new();
    if let Some(parent) = file.parent().filter(|_| facts.kept.is_none()) {
        let row = adw::ActionRow::builder().title(say!("Parent Folder")).css_classes(["property"]).build();
        row.set_subtitle(&glib::markup_escape_text(&parent.parse_name()));
        let go =
            gtk::Button::builder().icon_name("folder-open-symbolic").tooltip_text(say!("Open Parent Folder")).build();
        go.set_css_classes(&["flat"]);
        go.set_valign(gtk::Align::Center);
        let target = file.clone();
        go.connect_clicked(move |_| super::window::Win::open(&parent, std::slice::from_ref(&target)));
        row.add_suffix(&go);
        places.push(row.upcast());
    }
    if let Some(origin) = &facts.origin {
        places.push(fact(say!("Original Folder"), &origin.parent().unwrap_or(origin).to_string_lossy()));
        places.push(fact(say!("Trashed On"), &format::exact(facts.stamp)));
    }
    if let Some(target) = info
        .as_ref()
        .filter(|info| info.has_attribute("standard::symlink-target"))
        .and_then(gio::FileInfo::symlink_target)
    {
        places.push(fact(say!("Link Target"), &target.to_string_lossy()));
    }
    if single && !places.is_empty() {
        page.add(&group(&places));
    }
    let views = adw::NavigationView::new();
    if let Some(info) = info.filter(|_| single) {
        let time = |key: &str| i64::try_from(info.attribute_uint64(key)).ok().filter(|time| *time > 0);
        let times = [
            (say!("Accessed"), "time::access"),
            (say!("Modified"), "time::modified"),
            (say!("Created"), "time::created"),
        ];
        let times = times.into_iter().filter(|(title, _)| !facts.folder || *title != say!("Accessed"));
        let rows: Vec<gtk::Widget> =
            times.filter_map(|(title, key)| Some(fact(title, &format::exact(time(key)?)))).collect();
        page.add(&group(&rows));
        if info.has_attribute("unix::mode") && facts.kept.is_none() {
            page.add(&rights(&views, &file, &info, facts.folder));
        }
    }

    let header = adw::HeaderBar::builder().show_title(false).build();
    if single && facts.kept.is_none() {
        let star = gtk::Button::new();
        let entry = first.clone();
        let look = |star: &gtk::Button, on: bool| {
            star.set_icon_name(if on { "starred-symbolic" } else { "non-starred-symbolic" });
            star.set_tooltip_text(Some(if on { say!("Unstar") } else { say!("Star") }));
        };
        look(&star, desk().stars.borrow().has(&file));
        star.connect_clicked(move |star| {
            let on = !desk().stars.borrow().has(&entry.file());
            desk().star(std::slice::from_ref(&entry), on);
            look(star, on);
        });
        header.pack_start(&star);
        let open = gtk::Button::builder().child(&drawn(AWAY)).tooltip_text(say!("Open")).build();
        let (target, anchor) = (first.clone(), over.as_ref().clone());
        open.connect_clicked(move |_| {
            if target.facts().folder {
                super::window::Win::open(&target.file(), &[]);
            } else if let Some(app) = gio::AppInfo::default_for_type(&target.facts().kind, false) {
                chooser::launch(&app, &[target.file()], &anchor);
            }
        });
        header.pack_end(&open);
    }
    let body = adw::ToolbarView::new();
    body.add_top_bar(&header);
    body.set_content(Some(&page));
    views.add(&adw::NavigationPage::new(&body, say!("Properties")));
    let dialog =
        adw::Dialog::builder().title(say!("Properties")).content_width(480).content_height(560).child(&views).build();
    dialog.present(Some(over));
}

fn change(file: &gio::File, mode: &Cell<u32>, new: u32) -> bool {
    let kept = file.set_attribute_uint32("unix::mode", new, gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE);
    match kept {
        Ok(()) => mode.set(new),
        Err(error) => questions::fail_with(say!("Could Not Change Permissions"), &error),
    }
    mode.get() == new
}

fn rights(views: &adw::NavigationView, file: &gio::File, info: &gio::FileInfo, folder: bool) -> adw::PreferencesGroup {
    let mode = Rc::new(Cell::new(info.attribute_uint32("unix::mode")));
    let mine = info.attribute_string("owner::user").is_some_and(|user| *user == *glib::user_name().to_string_lossy());
    let levels = if folder { FOLDERS } else { LEVELS };
    let mask = if folder { 7 } else { 6 };
    let word = move |mode: u32, shift: u32| {
        let own = (mode >> shift) & mask;
        levels.iter().find(|(_, bits)| *bits == own).map_or(say!("Custom"), |(word, _)| say(word))
    };
    let row = adw::ActionRow::builder().title(say!("Permissions")).activatable(true).build();
    let now = gtk::Label::builder().label(word(mode.get(), 6)).css_classes(["dim-label"]).build();
    row.add_suffix(&now);
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));

    let page = adw::PreferencesPage::new();
    if !mine {
        page.add(
            &adw::PreferencesGroup::builder()
                .description(say!("You are not the owner, so you cannot change these permissions."))
                .build(),
        );
    }
    let names = [info.attribute_string("owner::user"), info.attribute_string("owner::group"), None];
    for ((who, shift), name) in WHO.into_iter().zip(names) {
        let group = adw::PreferencesGroup::new();
        if let Some(name) = name {
            group.add(&fact(say(who), &name));
        } else {
            group.set_title(say(who));
        }
        let start = levels.iter().position(|(_, bits)| *bits == (mode.get() >> shift) & mask);
        let mut words: Vec<&str> = levels.iter().map(|(word, _)| say(word)).collect();
        if start.is_none() {
            words.push(say!("Custom"));
        }
        let access =
            adw::ComboRow::builder().title(say!("Access")).model(&gtk::StringList::new(&words)).sensitive(mine).build();
        access.set_selected(start.unwrap_or(levels.len()) as u32);
        let (file, mode, now) = (file.clone(), mode.clone(), now.clone());
        access.connect_selected_notify(move |access| {
            let Some((_, bits)) = levels.get(access.selected() as usize) else { return };
            let new = (mode.get() & !(mask << shift)) | (bits << shift);
            if new != mode.get() {
                change(&file, &mode, new);
                now.set_text(word(mode.get(), 6));
            }
        });
        group.add(&access);
        page.add(&group);
    }
    let body = adw::ToolbarView::new();
    body.add_top_bar(&adw::HeaderBar::new());
    body.set_content(Some(&page));
    let next = adw::NavigationPage::new(&body, say!("Permissions"));
    let views = views.clone();
    row.connect_activated(move |_| views.push(&next));

    let group = adw::PreferencesGroup::new();
    group.add(&row);
    if !folder && kind_of(file) == Some(gio::FileType::Regular) {
        let run = adw::SwitchRow::builder()
            .title(say!("Executable as Program"))
            .active(mode.get() & 0o111 != 0)
            .sensitive(mine)
            .build();
        let file = file.clone();
        run.connect_active_notify(move |run| {
            let now = mode.get();
            let new = if run.is_active() { now | ((now & 0o444) >> 2) } else { now & !0o111 };
            if new != now && !change(&file, &mode, new) {
                run.set_active(mode.get() & 0o111 != 0);
            }
        });
        group.add(&run);
    }
    group
}

pub fn copy_text(over: &impl IsA<gtk::Widget>, text: &str) {
    over.as_ref().clipboard().set_content(Some(&gdk::ContentProvider::for_value(&text.to_value()))).ok();
}
