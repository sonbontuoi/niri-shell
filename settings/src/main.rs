mod about;
mod address;
mod apply;
mod bar;
mod bluetooth;
mod clock;
mod columns;
mod displays;
mod dock;
mod ear;
mod fade;
mod frame;
mod hotspot;
mod keyboard;
mod live;
mod login;
#[cfg(debug_assertions)]
mod map;
mod meter;
mod network;
mod night;
mod notices;
mod openers;
#[cfg(feature = "nhip")]
mod pace;
mod places;
mod pointer;
mod power;
mod preview;
mod privacy;
mod region;
mod rows;
mod search;
mod shortcuts;
mod sound;
mod startup;
mod store;
mod style;
mod tunnels;
mod users;
mod wallpaper;
mod windows;
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell::{
    config::{self, Config},
    kdl::SETTINGS_ID,
    system,
};
use std::{cell::RefCell, os::unix::process::CommandExt, path::Path, process::Command, rc::Rc};
use store::Store;

fn main() -> glib::ExitCode {
    let flags = gio::ApplicationFlags::HANDLES_COMMAND_LINE;
    let app = niri_shell_look::app(SETTINGS_ID, flags);
    let opened: RefCell<Option<Rc<Store>>> = RefCell::default();
    let renewal: Rc<RefCell<Option<Command>>> = Rc::default();
    Config::read(&config::path()).unwrap_or_default().language.speak();
    let again = gio::SimpleAction::new("reopen", None);
    let (renewing, over) = (renewal.clone(), app.downgrade());
    again.connect_activate(move |_, _| {
        if let Some(window) = over.upgrade().and_then(|app| app.active_window()) {
            let mut same = Command::new(system::beside("niri-shell-settings"));
            same.arg("vung");
            renewing.replace(Some(same));
            window.close();
        }
    });
    app.add_action(&again);
    let renewing = renewal.clone();
    app.connect_command_line(move |app, line| {
        let page = line.arguments().get(1).map(|word| word.to_string_lossy().into_owned()).unwrap_or_default();
        let idle = opened.borrow().as_ref().is_some_and(|store| !store.changed() && !store.busy.get());
        match app.active_window() {
            Some(window) => match newer_self().filter(|_| idle) {
                Some(mut newer) => {
                    newer.arg(page);
                    renewing.replace(Some(newer));
                    window.close();
                }
                None => {
                    app.activate_action(frame::PAGE, Some(&page.to_variant()));
                    window.present();
                }
            },
            None => drop(opened.replace(Some(frame::open(app, &page)))),
        }
        glib::ExitCode::SUCCESS
    });
    let code = app.run();
    if let Some(mut newer) = renewal.take() {
        eprintln!("{}", newer.exec());
    }
    code
}

fn newer_self() -> Option<Command> {
    let own = std::env::current_exe().ok()?;
    let path = own.to_str()?.strip_suffix(" (deleted)")?;
    Path::new(path).exists().then(|| Command::new(path))
}
