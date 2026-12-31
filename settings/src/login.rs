use crate::{columns, fade, live::Live, rows, store::Store};
use adw::prelude::*;
use gtk::{gdk, glib};
use niri_shell::{
    config::{self, Config},
    displays,
    login::setup::{self, State},
    system::{look::Look, users},
};
use niri_shell_tongue::say;
use std::{path::PathBuf, process::Command, rc::Rc};

const WIDE: i32 = 336;
const TALL: i32 = 189;
const FACE: i32 = 40;

#[derive(Clone, PartialEq)]
struct Facts {
    state: State,
    picture: Option<PathBuf>,
    stamp: Option<std::time::SystemTime>,
    me: Option<users::User>,
    clock: String,
}

fn config() -> Config {
    let saved = Config { look: Look::read().unwrap_or_default(), ..Config::load(&config::path(), Config::default) };
    let said = Command::new("niri").args(["msg", "-j", "outputs"]).output();
    let monitors = said.map(|o| displays::parse(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default();
    Config { outputs: displays::merge(&saved.outputs, &monitors), ..saved }
}

fn read() -> Option<Facts> {
    let config = config();
    let state = setup::read(&config);
    let now = glib::DateTime::now_local().ok()?;
    Some(Facts {
        state,
        picture: config.login.picture,
        stamp: std::fs::metadata(setup::picture()).and_then(|about| about.modified()).ok(),
        me: users::read().and_then(|people| people.into_iter().find(|user| user.own)),
        clock: now.format(if config.bar.twelve { "%-I:%M" } else { "%H:%M" }).ok()?.into(),
    })
}

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let live = Live::new(store, read);
    let look = Preview::new();
    let on = adw::SwitchRow::builder().title(say!("Use This Login Screen")).build();
    let turning = live.clone();
    on.connect_active_notify(move |row| {
        if turning.by_hand() {
            let on = row.is_active();
            glib::spawn_future_local(
                turning.run(move || if on { setup::turn_on(&config()) } else { setup::turn_off() }),
            );
        }
    });
    let picture = adw::ActionRow::builder().title(say!("Picture")).use_markup(false).build();
    picture.set_subtitle_lines(1);
    let back = rows::small_button("edit-undo-symbolic", say!("Use the desktop\u{2019}s wallpaper"));
    let choose = rows::small_button("document-open-symbolic", say!("Choose a picture"));
    picture.add_suffix(&back);
    picture.add_suffix(&choose);
    fade::hide(&back);
    let resetting = live.clone();
    back.connect_clicked(move |_| keep(&resetting, None));
    let choosing = live.clone();
    choose.connect_clicked(move |button| {
        let window = button.root().and_downcast::<gtk::Window>();
        glib::spawn_future_local(browse(choosing.clone(), window));
    });
    let copy = gtk::Button::builder().label(say!("Copy")).valign(gtk::Align::Center).build();
    let current = adw::ActionRow::builder().title(say!("Wallpaper, Displays and Clock")).build();
    current.add_suffix(&copy);
    let copying = live.clone();
    copy.connect_clicked(move |_| {
        glib::spawn_future_local(copying.run(|| setup::copy_look(&config())));
    });
    let rows = [on.clone().upcast(), picture.clone().upcast(), current.clone().upcast()];
    let page = columns::page(&[look.whole.clone().upcast()], &[rows::group("", &rows).upcast()]);
    live.start(&page, move |facts| {
        let Some(facts) = facts else { return };
        on.set_active(facts.state.on);
        on.set_subtitle(if facts.state.on {
            say!("If it ever fails to start, the previous one comes back by itself")
        } else {
            say!("Takes over from the current one at the next restart")
        });
        let name = facts.picture.as_ref().and_then(|path| path.file_name());
        picture.set_subtitle(&name.map_or(say!("Same as the desktop").into(), |name| name.to_string_lossy()));
        fade::reveal(&back, facts.picture.is_some());
        let stale = facts.state.on && !facts.state.current;
        copy.set_sensitive(stale);
        current.set_subtitle(match facts.state {
            State { on: false, .. } => say!("Copied when you turn this on"),
            State { current: true, .. } => say!("Up to date"),
            _ => say!("Changed since they were last copied"),
        });
        look.show(facts);
    });
    page
}

fn keep(live: &Rc<Live<Facts>>, picture: Option<PathBuf>) {
    glib::spawn_future_local(live.run(move || {
        let kept = Config::edit(&config::path(), |config| config.login.picture = picture);
        kept.map(drop).map_err(|error| error.to_string())
    }));
}

async fn browse(live: Rc<Live<Facts>>, window: Option<gtk::Window>) {
    let images = gtk::FileFilter::new();
    images.set_name(Some(say!("Pictures")));
    for kind in ["image/jpeg", "image/png", "image/webp"] {
        images.add_mime_type(kind);
    }
    let dialog = gtk::FileDialog::builder().title(say!("Choose a Picture")).default_filter(&images).build();
    let picked = dialog.open_future(window.as_ref()).await;
    if let Some(path) = picked.ok().and_then(|file| file.path()) {
        keep(&live, Some(path));
    }
}

struct Preview {
    whole: adw::Clamp,
    picture: gtk::Picture,
    clock: gtk::Label,
    face: adw::Avatar,
    name: gtk::Label,
}

impl Preview {
    fn new() -> Self {
        let picture = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).css_classes(["dimmed"]).build();
        let clock = gtk::Label::builder().css_classes(["login-clock"]).build();
        let face = adw::Avatar::builder().size(FACE).show_initials(true).halign(gtk::Align::Center).build();
        let name = gtk::Label::builder().css_classes(["login-name"]).build();
        let field = gtk::Box::builder().css_classes(["login-field"]).halign(gtk::Align::Center).build();
        let words = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
        words.set_valign(gtk::Align::Center);
        for part in [clock.upcast_ref::<gtk::Widget>(), face.upcast_ref(), name.upcast_ref(), field.upcast_ref()] {
            words.append(part);
        }
        let frame = gtk::Box::builder().overflow(gtk::Overflow::Hidden).css_classes(["login-preview"]).build();
        picture.set_hexpand(true);
        frame.append(&picture);
        let screen = gtk::Overlay::builder().child(&frame).build();
        screen.add_overlay(&words);
        let low =
            adw::Clamp::builder().orientation(gtk::Orientation::Vertical).maximum_size(TALL).child(&screen).build();
        let whole = adw::Clamp::builder().maximum_size(WIDE).tightening_threshold(WIDE).child(&low).build();
        Self { whole, picture, clock, face, name }
    }

    fn show(&self, facts: &Facts) {
        self.clock.set_text(&facts.clock);
        let small = gdk::Texture::from_filename(setup::picture()).ok();
        self.picture.set_paintable(small.as_ref());
        if let Some(me) = &facts.me {
            self.name.set_text(me.shown());
            self.face.set_text(Some(me.shown()));
            let own = me.face.as_ref().and_then(|file| gdk::Texture::from_filename(file).ok());
            self.face.set_custom_image(own.as_ref());
        }
    }
}
