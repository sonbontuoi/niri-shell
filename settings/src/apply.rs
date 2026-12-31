use crate::store::Store;
use adw::prelude::*;
use gtk::{gio, glib, pango};
use niri_shell::{config::Output, displays};
use niri_shell_tongue::say;
use std::{cell::Cell, process::Command, rc::Rc, time::Duration};

const SECONDS_TO_KEEP: u32 = 12;

pub const REOPEN: &str = "app.reopen";

pub fn bar(store: &Rc<Store>) -> gtk::Box {
    let note = gtk::Label::builder()
        .label(say!("Changes not applied yet"))
        .css_classes(["dim-label"])
        .ellipsize(pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .margin_start(8)
        .build();
    let undo = gtk::Button::with_label(say!("Cancel"));
    let undoing = store.clone();
    undo.connect_clicked(move |_| {
        if !undoing.busy.get() {
            undoing.undo();
        }
    });
    let apply = gtk::Button::builder().label(say!("Apply")).css_classes(["suggested-action"]).build();
    let applying = store.clone();
    apply.connect_clicked(move |button| {
        let (store, over) = (applying.clone(), button.clone());
        glib::spawn_future_local(async move {
            let before = niri_shell_tongue::vietnamese();
            if apply_all(&store, &over).await {
                store.config().language.speak();
                if before != niri_shell_tongue::vietnamese() {
                    let _ = over.activate_action(REOPEN, None);
                }
            }
        });
    });

    let bar = gtk::Box::builder().css_classes(["toolbar"]).build();
    bar.append(&note);
    bar.append(&undo);
    bar.append(&apply);
    bar
}

async fn apply_all(store: &Store, over: &impl IsA<gtk::Widget>) -> bool {
    if store.busy.replace(true) {
        return false;
    }
    let (old, new) = (store.saved_outputs(), store.outputs());
    let kept = !displays::needs_confirm(&old, &new) || try_displays(store, over, old, new).await;
    if !kept {
        store.undo_displays();
    }
    let saved = store.save();
    store.busy.set(false);
    kept && saved
}

pub async fn may_close(store: &Store, window: &adw::ApplicationWindow) -> bool {
    if store.busy.replace(true) {
        return false;
    }
    let dialog = adw::AlertDialog::new(Some(say!("Apply changes?")), Some(say!("Some changes are not applied yet.")));
    dialog.add_responses(&[("stay", say!("Stay")), ("drop", say!("Discard")), ("apply", say!("Apply"))]);
    dialog.set_response_appearance("drop", adw::ResponseAppearance::Destructive);
    dialog.set_response_appearance("apply", adw::ResponseAppearance::Suggested);
    dialog.set_close_response("stay");
    dialog.set_default_response(Some("apply"));
    let answer = dialog.choose_future(Some(window)).await;
    store.busy.set(false);
    match answer.as_str() {
        "drop" => {
            store.undo();
            true
        }
        "apply" => apply_all(store, window).await,
        _ => false,
    }
}

async fn try_displays(store: &Store, over: &impl IsA<gtk::Widget>, old: Vec<Output>, new: Vec<Output>) -> bool {
    let (there, back) = (displays::commands(&old, &new), displays::commands(&new, &old));
    let kept = match gio::spawn_blocking(move || tell_niri(there)).await {
        Ok(Ok(())) => ask_to_keep(over).await,
        Ok(Err(error)) => {
            store.say(&say!("niri refused: {}", error));
            false
        }
        Err(_) => false,
    };
    if !kept {
        let _ = gio::spawn_blocking(move || tell_niri(back)).await;
    }
    kept
}

fn tell_niri(commands: Vec<Vec<String>>) -> Result<(), String> {
    for words in commands {
        let answer = Command::new("niri").args(["msg", "output"]).args(&words).output().map_err(|e| e.to_string())?;
        if !answer.status.success() {
            return Err(String::from_utf8_lossy(&answer.stderr).trim().to_owned());
        }
    }
    Ok(())
}

async fn ask_to_keep(over: &impl IsA<gtk::Widget>) -> bool {
    let body = |left: u32| say!("The displays go back to how they were in {} seconds.", left);
    let dialog = adw::AlertDialog::new(Some(say!("Keep these display settings?")), Some(&body(SECONDS_TO_KEEP)));
    dialog.add_responses(&[("back", say!("Revert")), ("keep", say!("Keep"))]);
    dialog.set_response_appearance("keep", adw::ResponseAppearance::Suggested);
    dialog.set_close_response("back");
    dialog.set_default_response(Some("back"));
    let left = Cell::new(SECONDS_TO_KEEP);
    let waiting = dialog.downgrade();
    let timer = glib::timeout_add_local(Duration::from_secs(1), move || {
        left.set(left.get().saturating_sub(1));
        if let Some(dialog) = waiting.upgrade() {
            dialog.set_body(&body(left.get()));
            if left.get() == 0 {
                dialog.force_close();
            }
        }
        glib::ControlFlow::Continue
    });
    let answer = dialog.choose_future(Some(over)).await;
    timer.remove();
    answer == "keep"
}
