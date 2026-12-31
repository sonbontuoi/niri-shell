use super::{desk::desk, tiles};
use crate::{
    core::{facts::Facts, format},
    work::{Answer, Question, Reply},
};
use adw::prelude::*;
use gtk::glib;
use niri_shell_tongue::say;

const STOP: &str = "stop";

fn over() -> Option<gtk::Window> {
    desk().app.active_window()
}

fn all_box() -> gtk::CheckButton {
    gtk::CheckButton::builder()
        .label(say!("Apply this action to all files and folders"))
        .halign(gtk::Align::Center)
        .build()
}

fn side(title: &str, facts: Facts) -> gtk::Box {
    let entry = super::entry::Entry::new(facts);
    let picture = tiles::picture_of(&entry, 48);
    let words = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).build();
    let line = |text: &str, classes: &[&str]| {
        let label = gtk::Label::builder().label(text).xalign(0.0).css_classes(classes.to_vec());
        label.ellipsize(gtk::pango::EllipsizeMode::End).build()
    };
    let facts = entry.facts();
    words.append(&line(title, &["heading"]));
    words.append(&line(&say!("Size: {}", format::size(&facts)), &["caption"]));
    words.append(&line(&say!("Last modified: {}", format::exact(facts.modified)), &["caption"]));
    let row = gtk::Box::builder().spacing(12).build();
    row.append(&picture);
    row.append(&words);
    row
}

pub async fn ask(question: Question) -> Reply {
    match question {
        Question::Clash { from, to, many } => clash(*from, *to, many).await,
        Question::Trouble { name, reason, many } => trouble(&name, &reason, many).await,
    }
}

async fn clash(from: Facts, to: Facts, many: bool) -> Reply {
    let place = to.file.parent().map(|up| crate::work::title(&up)).unwrap_or_default();
    let merge = from.folder && to.folder;
    let alike = from.folder == to.folder;
    let age = match (from.modified.cmp(&to.modified), to.folder) {
        (std::cmp::Ordering::Greater, true) => {
            say!("An older folder with the same name already exists in “{}”.", place)
        }
        (std::cmp::Ordering::Greater, false) => say!("An older file with the same name already exists in “{}”.", place),
        (std::cmp::Ordering::Less, true) => say!("A newer folder with the same name already exists in “{}”.", place),
        (std::cmp::Ordering::Less, false) => say!("A newer file with the same name already exists in “{}”.", place),
        (std::cmp::Ordering::Equal, true) => say!("Another folder with the same name already exists in “{}”.", place),
        (std::cmp::Ordering::Equal, false) => say!("Another file with the same name already exists in “{}”.", place),
    };
    let title = match (merge, alike) {
        (true, _) => say!("Merge folder “{}”?", to.name),
        (_, true) => say!("Replace file “{}”?", to.name),
        _ => say!("“{}” is already taken", to.name),
    };
    let detail = match (merge, alike) {
        (true, _) => say!("Merging will ask before replacing any files that conflict with the files being copied."),
        (_, true) => say!("Replacing it will overwrite its content."),
        _ => say!("A file and a folder cannot replace each other."),
    };
    let detail = format!("{age} {detail}");
    let dialog = adw::AlertDialog::new(Some(&title), Some(&detail));
    let sides = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
    sides.append(&side(if to.folder { say!("Original Folder") } else { say!("Original File") }, to));
    sides.append(&side(if merge { say!("Merge With") } else { say!("Replace With") }, from));
    let all = all_box();
    if many {
        sides.append(&all);
    }
    dialog.set_extra_child(Some(&sides));
    dialog.add_responses(&[(STOP, say!("Cancel")), ("skip", say!("Skip")), ("both", say!("Keep Both"))]);
    if alike {
        dialog.add_response("replace", if merge { say!("Merge") } else { say!("Replace") });
        let look = if merge { adw::ResponseAppearance::Suggested } else { adw::ResponseAppearance::Destructive };
        dialog.set_response_appearance("replace", look);
    }
    dialog.set_default_response(Some("both"));
    dialog.set_close_response(STOP);
    let answer = match dialog.choose_future(over().as_ref()).await.as_str() {
        "replace" => Answer::Replace,
        "both" => Answer::KeepBoth,
        "skip" => Answer::Skip,
        _ => Answer::Stop,
    };
    Reply { answer, all: all.is_active() }
}

async fn trouble(name: &str, reason: &str, many: bool) -> Reply {
    let dialog = adw::AlertDialog::new(Some(&say!("There was a problem with “{}”", name)), Some(reason));
    let all = all_box();
    if many {
        dialog.set_extra_child(Some(&all));
        dialog.add_responses(&[(STOP, say!("Cancel")), ("skip", say!("Skip"))]);
        dialog.set_default_response(Some("skip"));
    } else {
        dialog.add_response(STOP, say!("Close"));
    }
    dialog.set_close_response(STOP);
    let skip = dialog.choose_future(over().as_ref()).await == "skip";
    Reply { answer: if skip { Answer::Skip } else { Answer::Stop }, all: all.is_active() }
}

async fn sure(title: &str, detail: &str, yes: &str) -> bool {
    let dialog = adw::AlertDialog::new(Some(title), Some(detail));
    dialog.add_responses(&[(STOP, say!("Cancel")), ("yes", yes)]);
    dialog.set_response_appearance("yes", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some(STOP));
    dialog.set_close_response(STOP);
    dialog.choose_future(over().as_ref()).await == "yes"
}

pub async fn delete(what: &str) -> bool {
    sure(&say!("Permanently Delete {}?", what), say!("Permanently deleted items can not be restored."), say!("Delete"))
        .await
}

pub async fn no_trash(what: &str) -> bool {
    let detail = say!("{} cannot be moved to the trash. Do you want to delete permanently instead?", what);
    sure(say!("Cannot Move to Trash"), &detail, say!("Delete")).await
}

pub async fn empty_trash() -> bool {
    sure(say!("Empty Trash?"), say!("All items in the trash will be permanently deleted."), say!("Empty Trash")).await
}

pub fn fail(title: &str, detail: &str) {
    let dialog = adw::AlertDialog::new(Some(title), Some(detail));
    dialog.add_response("ok", say!("Close"));
    dialog.present(over().as_ref());
}

pub fn fail_with(title: &str, error: &glib::Error) {
    if !error.matches(gtk::gio::IOErrorEnum::FailedHandled) && !error.matches(gtk::gio::IOErrorEnum::Cancelled) {
        fail(title, error.message());
    }
}
