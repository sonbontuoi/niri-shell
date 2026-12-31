use super::{desk::desk, entry::Entry, fade::reveal, jobs, menus, view::View};
use crate::{
    core::{
        archive, kind_of,
        names::{self, Verdict},
    },
    work::Task,
};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell_tongue::say;
use std::rc::Rc;

fn exists(folder: &gio::File) -> impl Fn(&str) -> bool + Clone + 'static {
    let folder = folder.clone();
    move |name| kind_of(&folder.child(name)).is_some()
}

fn guard(
    entry: &(impl IsA<gtk::Editable> + IsA<gtk::Widget>),
    hint: &gtk::Label,
    button: &gtk::Button,
    judge: impl Fn(&str) -> Verdict + 'static,
) {
    let (hint, button) = (hint.clone(), button.clone());
    crate::ui::fade::hide(&hint);
    let check = move |entry: &gtk::Editable| {
        let verdict = judge(&entry.text());
        let (good, words) = match verdict {
            Verdict::Fine => (true, None),
            Verdict::Empty => (false, None),
            Verdict::Hint(words) => (true, Some(words)),
            Verdict::Bad(words) => (false, Some(words)),
        };
        if let Some(words) = words {
            hint.set_text(words);
        }
        button.set_sensitive(good);
        reveal(&hint, words.is_some());
    };
    let editable = entry.upcast_ref::<gtk::Editable>();
    check(editable);
    editable.connect_changed(check);
}

fn hint() -> gtk::Label {
    gtk::Label::builder().wrap(true).xalign(0.0).css_classes(["caption", "hint"]).build()
}

struct Form {
    dialog: adw::Dialog,
    page: gtk::Box,
    yes: gtk::Button,
}

fn form(title: &str, yes: &str) -> Form {
    let yes = gtk::Button::builder().label(yes).css_classes(["suggested-action"]).build();
    let no = gtk::Button::with_label(say!("Cancel"));
    let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
    header.pack_start(&no);
    header.pack_end(&yes);
    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(18).css_classes(["form"]).build();
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&page));
    let dialog = adw::Dialog::builder().title(title).content_width(480).child(&view).default_widget(&yes).build();
    let closing = dialog.clone();
    no.connect_clicked(move |_| {
        closing.close();
    });
    Form { dialog, page, yes }
}

fn boxed(rows: &[gtk::Widget]) -> gtk::ListBox {
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    rows.iter().for_each(|row| list.append(row));
    list
}

pub fn new_folder(view: &View, folder: &gio::File) {
    let form = form(say!("New Folder"), say!("Create"));
    let name = adw::EntryRow::builder().title(say!("Folder Name")).activates_default(true).build();
    let words = hint();
    form.page.append(&boxed(&[name.clone().upcast()]));
    form.page.append(&words);
    let taken = exists(folder);
    guard(&name, &words, &form.yes, move |text| names::judge(text, "", true, &taken));
    let (dialog, into, entry) = (form.dialog.clone(), folder.clone(), name.clone());
    form.yes.connect_clicked(move |_| {
        jobs::start(Task::Make { into: into.clone(), name: entry.text().trim().into(), from: None });
        dialog.close();
    });
    form.dialog.set_focus(Some(&name));
    form.dialog.present(Some(view));
}

pub fn compress(view: &View, folder: &gio::File, files: Vec<gio::File>) {
    let form = form(say!("Compress Files and Folders"), say!("Compress"));
    let name = adw::EntryRow::builder().title(say!("Archive Name")).activates_default(true).build();
    let first = match &files[..] {
        [one] => {
            let title = crate::work::title(one);
            names::split(&title, kind_of(one) == Some(gio::FileType::Directory)).0.to_owned()
        }
        _ => say!("Archive").into(),
    };
    name.set_text(&first);
    let labels: Vec<String> = archive::KINDS.iter().map(|(end, title)| format!("{title} ({end})")).collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let kind = adw::ComboRow::builder().title(say!("Compression Method")).model(&gtk::StringList::new(&labels)).build();
    let words = hint();
    form.page.append(&boxed(&[name.clone().upcast()]));
    form.page.append(&words);
    form.page.append(&boxed(&[kind.clone().upcast()]));
    let taken = exists(folder);
    let end = move |kind: &adw::ComboRow| archive::KINDS[kind.selected() as usize % archive::KINDS.len()].0;
    let chosen = kind.clone();
    guard(&name, &words, &form.yes, move |text| {
        if text.trim().is_empty() {
            Verdict::Empty
        } else {
            names::judge(&format!("{}{}", text.trim(), end(&chosen)), "", false, &taken)
        }
    });
    let retry = name.clone();
    kind.connect_selected_notify(move |_| retry.emit_by_name::<()>("changed", &[]));
    let (dialog, into, entry) = (form.dialog.clone(), folder.clone(), name.clone());
    form.yes.connect_clicked(move |_| {
        let target = into.child(format!("{}{}", entry.text().trim(), end(&kind)));
        jobs::start(Task::Pack { files: files.clone(), target });
        dialog.close();
    });
    form.dialog.set_focus(Some(&name));
    form.dialog.present(Some(view));
}

pub fn pattern(view: &View) {
    let form = form(say!("Select Items Matching"), say!("Select"));
    let name = adw::EntryRow::builder().title(say!("Pattern")).activates_default(true).build();
    let words = hint();
    words.set_text(say!("Examples: *.png, file??.txt, pict*.*"));
    form.page.append(&boxed(&[name.clone().upcast()]));
    form.page.append(&words);
    let (dialog, entry, view_) = (form.dialog.clone(), name.clone(), view.downgrade());
    form.yes.connect_clicked(move |_| {
        if let Some(view) = view_.upgrade() {
            view.select_like(entry.text().trim());
        }
        dialog.close();
    });
    form.dialog.set_focus(Some(&name));
    form.dialog.present(Some(view));
}

pub fn rename(view: &View, entry: &Entry) {
    let (file, name, folder) = {
        let facts = entry.facts();
        (facts.file.clone(), facts.name.clone(), facts.folder)
    };
    let Some(parent) = file.parent() else { return };
    let done = {
        let file = file.clone();
        move |name: String| jobs::start(Task::Rename(vec![(file.clone(), name)]))
    };
    let taken = exists(&parent);
    popover(
        view,
        view.bounds_of(entry),
        (if folder { say!("Rename Folder") } else { say!("Rename File") }, say!("Rename")),
        (&name, folder),
        taken,
        done,
    );
}

pub fn rename_mark(over: &gtk::Widget, area: gtk::gdk::Rectangle, file: &gio::File, title: &str) {
    let file = file.clone();
    let done = move |name: String| {
        let mut marks = desk().marks();
        marks.iter_mut().filter(|mark| mark.file.equal(&file)).for_each(|mark| mark.label = Some(name.clone()));
        desk().set_marks(&marks);
    };
    popover(over, area, (say!("Rename Bookmark"), say!("Rename")), (title, true), |_| false, done);
}

fn popover(
    over: &impl IsA<gtk::Widget>,
    area: gtk::gdk::Rectangle,
    (title, yes): (&str, &str),
    (name, folder): (&str, bool),
    taken: impl Fn(&str) -> bool + 'static,
    done: impl Fn(String) + 'static,
) {
    let head = gtk::Label::builder().label(title).css_classes(["title-2"]).build();
    let field = gtk::Entry::builder().text(name).activates_default(true).width_chars(28).build();
    let button = gtk::Button::builder().label(yes).halign(gtk::Align::End).css_classes(["suggested-action"]).build();
    let words = hint();
    words.set_max_width_chars(28);
    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).css_classes(["form"]).build();
    page.append(&head);
    page.append(&field);
    page.append(&words);
    page.append(&button);
    let popover = gtk::Popover::builder().child(&page).pointing_to(&area).position(gtk::PositionType::Bottom).build();
    popover.set_parent(over);
    menus::give_back(&popover, over.upcast_ref());
    popover.set_default_widget(Some(&button));
    let old = name.to_owned();
    guard(&field, &words, &button, move |text| names::judge(text, &old, folder, &taken));
    let (old, field_, popover_, done) = (name.to_owned(), field.clone(), popover.clone(), Rc::new(done));
    button.connect_clicked(move |_| {
        let new = field_.text().trim().to_owned();
        popover_.popdown();
        if new != old {
            done(new);
        }
    });
    popover.connect_closed(|popover| {
        let popover = popover.clone();
        glib::idle_add_local_once(move || popover.unparent());
    });
    popover.popup();
    field.grab_focus();
    let stem = names::split(name, folder).0.chars().count();
    field.select_region(0, i32::try_from(stem).unwrap_or(-1));
}
