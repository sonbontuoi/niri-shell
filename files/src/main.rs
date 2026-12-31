mod core;
mod ui;
mod work;

use crate::core::{place::Place, trash::Bin};
use adw::prelude::*;
use gtk::{gio, glib};
use ui::{acts, desk::Desk, window::Win};

const ID: &str = "dev.NiriShell.Files";
const NAME: &str = "Files Nr";
const CSS: &str = include_str!("style.css");

const DAY: i64 = 24 * 60 * 60;

fn serve_the_bin(words: &[String]) -> Option<glib::ExitCode> {
    let bin = Bin::mine();
    let days = words.get(1).and_then(|days| days.parse::<i64>().ok()).filter(|days| *days >= 1);
    match (words.first()?.as_str(), days) {
        ("--trash", _) => println!("{}", bin.items().len()),
        ("--empty-trash", _) => {
            bin.tidy(None);
            let left = bin.items().len();
            if left > 0 {
                eprintln!("{left} items could not be deleted");
                return Some(glib::ExitCode::FAILURE);
            }
        }
        ("--tidy-trash", Some(days)) => {
            let now = glib::DateTime::now_local().map(|now| now.to_unix()).unwrap_or_default();
            bin.tidy(Some(now - days * DAY));
        }
        ("--tidy-trash", None) => {
            eprintln!("--tidy-trash needs a number of days");
            return Some(glib::ExitCode::FAILURE);
        }
        _ => return None,
    }
    Some(glib::ExitCode::SUCCESS)
}

fn main() -> glib::ExitCode {
    if let Some(done) = serve_the_bin(&std::env::args().skip(1).collect::<Vec<_>>()) {
        return done;
    }
    let settings = std::fs::read_to_string(glib::user_config_dir().join("niri-shell/config.toml"));
    niri_shell_tongue::follow(niri_shell_tongue::chosen(&settings.unwrap_or_default()));
    let flags = gio::ApplicationFlags::HANDLES_COMMAND_LINE;
    let app = niri_shell_look::app(ID, flags);
    app.connect_startup(start);
    app.connect_command_line(|_, line| {
        open(line);
        glib::ExitCode::SUCCESS
    });
    app.run()
}

fn start(app: &adw::Application) {
    niri_shell_look::dress(CSS);
    gtk::Window::set_default_icon_name("system-file-manager");
    Desk::open(app);
    acts::set_keys(app);
    let new = gio::SimpleAction::new("new-window", None);
    new.connect_activate(|_, _| {
        let place = ui::desk::desk().active().and_then(|win| win.view()).map_or_else(Place::home, |view| view.place());
        Win::open_place(place, &[]);
    });
    app.add_action(&new);
}

fn open(line: &gio::ApplicationCommandLine) {
    let words = line.arguments();
    let words: Vec<_> = words.iter().skip(1).filter(|word| !word.to_string_lossy().starts_with("--")).collect();
    if words.is_empty() {
        return Win::open_place(Place::home(), &[]);
    }
    for word in words {
        let file = line.create_file_for_arg(word);
        let place = Place::parse(&word.to_string_lossy(), &file, &glib::home_dir());
        if place.file().is_none() {
            Win::open_place(place, &[]);
            continue;
        }
        let kind = file.query_file_type(gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE);
        match file.parent().filter(|_| !matches!(kind, gio::FileType::Directory | gio::FileType::Unknown)) {
            Some(parent) => Win::open(&parent, &[file]),
            None => Win::open(&file, &[]),
        }
    }
}
