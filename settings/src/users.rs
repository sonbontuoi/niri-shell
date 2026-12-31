use crate::{
    columns, fade,
    live::{Items, Line, Live},
    rows,
    store::Store,
};
use adw::prelude::*;
use gtk::{gdk, gdk_pixbuf, gio, glib};
use niri_shell::{
    login::setup,
    system::{
        self,
        users::{self, User},
    },
};
use niri_shell_tongue::say;
use std::{cell::RefCell, path::Path, rc::Rc};

const PORTRAIT: i32 = 512;
const BIG: i32 = 96;
const SMALL: i32 = 36;
const DETAILS: i32 = 276;
const INVITE: i32 = 410;

type People = Live<Vec<User>>;

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let live = Live::new(store, users::read);
    let me: Rc<RefCell<Option<User>>> = Rc::default();
    let (portrait, face, clear) = portrait(&live, &me);
    let name = adw::EntryRow::builder().title(say!("Name")).show_apply_button(true).build();
    let (naming, person) = (live.clone(), me.clone());
    name.connect_apply(move |row| {
        if let Some(user) = &*person.borrow() {
            naming.order(users::set_name(&user.path, row.text().trim()));
        }
    });
    let password = adw::ActionRow::builder().title(say!("Password")).activatable(true).build();
    password.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    let changing = store.clone();
    password.connect_activated(move |row| {
        glib::spawn_future_local(new_password(changing.clone(), row.clone()));
    });
    let automatic = choice(&live, &me, say!("Log in automatically"), users::set_automatic);
    let admin = choice(&live, &me, say!("Administrator"), users::set_admin);
    admin.set_subtitle(say!("Can change the system and other people"));

    let rows = [name.clone().upcast(), password.upcast(), automatic.clone().upcast(), admin.clone().upcast()];
    let account = rows::group("", &rows);
    account.add_css_class("joined");
    let acting = live.clone();
    let others = Items::new(|user: &User| user.path.clone(), move |user| line(&acting, user));
    let list = rows::group(say!("Other People"), &[columns::framed(&others.stage.stack)]);
    let add = rows::small_button("list-add-symbolic", say!("Add a person"));
    list.set_header_suffix(Some(&add));
    let adding = live.clone();
    add.connect_clicked(move |button| invite(&adding, button));

    let page = columns::page(&[rows::group("", &[portrait]).upcast(), account.upcast()], &[list.upcast()]);
    live.start(&page, move |people| {
        let people = people.map(Vec::as_slice).unwrap_or_default();
        let (own, rest): (Vec<User>, Vec<User>) = people.iter().cloned().partition(|user| user.own);
        others.show(&rest, say!("Nobody else uses this computer"));
        let Some(user) = own.into_iter().next() else { return };
        let ours = setup::is_on();
        wear(&face, &user);
        fade::reveal(&clear, user.face.is_some());
        let editing = name.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN);
        if !editing && name.text() != user.shown() {
            name.set_show_apply_button(false);
            name.set_text(user.shown());
            name.set_show_apply_button(true);
        }
        automatic.set_active(user.automatic && !ours);
        automatic.set_sensitive(!ours);
        automatic.set_subtitle(if ours {
            say!("Not available with the niri-shell login screen")
        } else {
            say!("Whoever turns on this computer gets straight in")
        });
        admin.set_active(user.admin);
        admin.set_sensitive(!user.admin || rest.iter().any(|other| other.admin));
        me.replace(Some(user));
    });
    page
}

fn wear(face: &adw::Avatar, user: &User) {
    face.set_text(Some(user.shown()));
    let picture = user.face.as_ref().and_then(|file| gdk::Texture::from_filename(file).ok());
    face.set_custom_image(picture.as_ref());
}

fn portrait(live: &Rc<People>, me: &Rc<RefCell<Option<User>>>) -> (gtk::Widget, adw::Avatar, gtk::Button) {
    let face = adw::Avatar::builder().size(BIG).show_initials(true).build();
    let corner = |icon: &str, tip: &str, side: gtk::Align, end: gtk::Align| {
        let look = gtk::Button::builder().icon_name(icon).tooltip_text(tip).css_classes(["circular", "opaque"]);
        look.halign(side).valign(end).build()
    };
    let edit = corner("document-edit-symbolic", say!("Change the picture"), gtk::Align::End, gtk::Align::End);
    let clear = corner("user-trash-symbolic", say!("Remove the picture"), gtk::Align::End, gtk::Align::Start);
    fade::hide(&clear);
    let whole = gtk::Overlay::builder().child(&face).halign(gtk::Align::Center).build();
    whole.add_overlay(&edit);
    whole.add_overlay(&clear);
    let (changing, person) = (live.clone(), me.clone());
    edit.connect_clicked(move |button| {
        let Some(path) = person.borrow().as_ref().map(|user| user.path.clone()) else { return };
        let window = button.root().and_downcast::<gtk::Window>();
        glib::spawn_future_local(new_portrait(changing.clone(), path, window));
    });
    let (removing, person) = (live.clone(), me.clone());
    clear.connect_clicked(move |_| {
        if let Some(user) = &*person.borrow() {
            removing.order(users::set_face(&user.path, ""));
        }
    });
    (whole.upcast(), face, clear)
}

async fn new_portrait(live: Rc<People>, path: String, window: Option<gtk::Window>) {
    let images = gtk::FileFilter::new();
    images.set_name(Some(say!("Pictures")));
    images.add_pixbuf_formats();
    let dialog = gtk::FileDialog::builder().title(say!("Choose a Picture")).default_filter(&images).build();
    let picked = dialog.open_future(window.as_ref()).await;
    if let Some(file) = picked.ok().and_then(|file| file.path()) {
        live.run(move || give_portrait(&path, &file)).await;
    }
}

fn squared(whole: &gdk_pixbuf::Pixbuf) -> Option<gdk_pixbuf::Pixbuf> {
    let side = whole.width().min(whole.height());
    let square = whole.new_subpixbuf((whole.width() - side) / 2, (whole.height() - side) / 2, side, side);
    square.scale_simple(side.min(PORTRAIT), side.min(PORTRAIT), gdk_pixbuf::InterpType::Hyper)
}

fn give_portrait(path: &str, picked: &Path) -> Result<(), String> {
    let plain = |error: glib::Error| error.message().to_owned();
    let whole = gdk_pixbuf::Pixbuf::from_file(picked).map_err(plain)?;
    let square =
        squared(&whole.apply_embedded_orientation().unwrap_or(whole)).ok_or(say!("The picture is too large"))?;
    let dir = glib::user_cache_dir().join("niri-shell");
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let kept = dir.join("portrait.png");
    square.savev(&kept, "png", &[]).map_err(plain)?;
    system::tell(&users::set_face(path, &kept.to_string_lossy()))
}

fn choice(
    live: &Rc<People>,
    me: &Rc<RefCell<Option<User>>>,
    title: &str,
    order: fn(&str, bool) -> system::Words,
) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder().title(title).build();
    let (live, me) = (live.clone(), me.clone());
    row.connect_active_notify(move |row| {
        if let Some(user) = me.borrow().as_ref().filter(|_| live.by_hand()) {
            live.order(order(&user.path, row.is_active()));
        }
    });
    row
}

async fn new_password(store: Rc<Store>, over: adw::ActionRow) {
    let fields = [say!("Current password"), say!("New password"), say!("New password again")];
    let asked = ask_password(&over, say!("Change Password"), &fields);
    let Some(typed) = asked.await else { return };
    let done = gio::spawn_blocking(move || users::change_password(&typed[0], &typed[1])).await;
    match done.unwrap_or_else(|_| Err(say!("The job was cut short").into())) {
        Ok(()) => store.say(say!("Password changed")),
        Err(reason) => store.say(&reason),
    }
}

async fn ask_password(over: &impl IsA<gtk::Widget>, title: &str, fields: &[&str]) -> Option<Vec<String>> {
    let secret = |title: &&str| adw::PasswordEntryRow::builder().title(*title).activates_default(true).build();
    let fields: Vec<_> = fields.iter().map(secret).collect();
    let rows: Vec<gtk::Widget> = fields.iter().map(|row| row.clone().upcast()).collect();
    let dialog = adw::AlertDialog::new(Some(title), None);
    dialog.set_extra_child(Some(&rows::group("", &rows)));
    dialog.add_responses(&[("no", say!("Cancel")), ("yes", say!("Change"))]);
    dialog.set_response_appearance("yes", adw::ResponseAppearance::Suggested);
    dialog.set_response_enabled("yes", false);
    dialog.set_default_response(Some("yes"));
    dialog.set_close_response("no");
    dialog.set_focus(fields.first());
    let typed = |fields: &[adw::PasswordEntryRow]| fields.iter().map(|row| row.text().to_string()).collect::<Vec<_>>();
    for field in &fields {
        let (dialog, all) = (dialog.clone(), fields.clone());
        field.connect_changed(move |_| {
            let texts = typed(&all);
            let [.., new, again] = &texts[..] else { return };
            let last = all.last().expect("there are always two");
            if !again.is_empty() && new != again {
                last.add_css_class("error")
            } else {
                last.remove_css_class("error")
            }
            dialog.set_response_enabled("yes", texts.iter().all(|text| !text.is_empty()) && new == again);
        });
    }
    (dialog.choose_future(Some(over)).await == "yes").then(|| typed(&fields))
}

fn line(live: &Rc<People>, user: &User) -> Line<User> {
    let row = adw::ActionRow::builder().use_markup(false).activatable(true).build();
    let face = adw::Avatar::builder().size(SMALL).show_initials(true).build();
    row.add_prefix(&face);
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    let (live, kept) = (live.clone(), Rc::new(RefCell::new(user.clone())));
    let shown = kept.clone();
    row.connect_activated(move |row| details(&live, &shown.borrow(), row));
    let update = move |user: &User| {
        row.set_title(user.shown());
        row.set_subtitle(if user.admin { say!("Administrator") } else { say!("Standard") });
        wear(&face, user);
        kept.replace(user.clone());
        row.clone()
    };
    let row = update(user);
    (row.upcast(), Box::new(move |user| drop(update(user))))
}

fn details(live: &Rc<People>, user: &User, over: &adw::ActionRow) {
    let admin = adw::SwitchRow::builder().title(say!("Administrator")).active(user.admin).build();
    admin.set_subtitle(say!("Can change the system and other people"));
    let again = adw::ButtonRow::builder().title(say!("Set a New Password…")).build();
    let remove = adw::ButtonRow::builder().title(say!("Remove This Person…")).build();
    let groups = [
        rows::group("", &[admin.clone().upcast(), again.clone().upcast()]),
        rows::group("", &[remove.clone().upcast()]),
    ];
    let dialog = rows::card(user.shown(), &groups);
    dialog.set_content_height(DETAILS);
    remove.add_css_class("destructive-action");
    let (acting, path) = (live.clone(), user.path.clone());
    admin.connect_active_notify(move |row| acting.order(users::set_admin(&path, row.is_active())));
    let (acting, path) = (live.clone(), user.path.clone());
    again.connect_activated(move |row| {
        let (live, path, row) = (acting.clone(), path.clone(), row.clone());
        glib::spawn_future_local(async move {
            let fields = [say!("New password"), say!("New password again")];
            let asked = ask_password(&row, say!("Set a New Password"), &fields);
            let Some(typed) = asked.await else { return };
            if live.run(move || users::give_password(&path, &typed[0])).await {
                live.store.say(say!("Password changed"));
            }
        });
    });
    let (acting, user, shown) = (live.clone(), user.clone(), dialog.downgrade());
    remove.connect_activated(move |row| {
        let (live, user, shown, row) = (acting.clone(), user.clone(), shown.clone(), row.clone());
        glib::spawn_future_local(async move {
            let Some(files) = farewell(&row, &user).await else { return };
            if let Some(dialog) = shown.upgrade() {
                dialog.close();
            }
            live.order(users::remove(user.uid, files));
        });
    });
    dialog.present(Some(over));
}

async fn farewell(over: &adw::ButtonRow, user: &User) -> Option<bool> {
    let files = gtk::CheckButton::with_label(say!("Also delete all their files"));
    files.set_halign(gtk::Align::Center);
    let detail = say!("They can no longer log in. Their files stay on this computer unless you tick the box.");
    let dialog = adw::AlertDialog::new(Some(&say!("Remove {}?", user.shown())), Some(detail));
    dialog.set_heading_use_markup(false);
    dialog.set_extra_child(Some(&files));
    dialog.add_responses(&[("no", say!("Cancel")), ("yes", say!("Remove"))]);
    dialog.set_response_appearance("yes", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("no"));
    dialog.set_close_response("no");
    (dialog.choose_future(Some(over)).await == "yes").then(|| files.is_active())
}

fn invite(live: &Rc<People>, over: &gtk::Button) {
    let name = adw::EntryRow::builder().title(say!("Full name")).build();
    let login = adw::EntryRow::builder().title(say!("Login name")).build();
    let admin = adw::SwitchRow::builder().title(say!("Administrator")).build();
    admin.set_subtitle(say!("Can change the system and other people"));
    let password = adw::PasswordEntryRow::builder().title(say!("First password")).build();
    let rows = [name.clone().upcast(), login.clone().upcast(), password.clone().upcast(), admin.clone().upcast()];
    let who = rows::group("", &rows);
    who.set_description(Some(say!("They can change the password after logging in")));
    let add = adw::ButtonRow::builder().title(say!("Add")).sensitive(false).build();
    let dialog = rows::card(say!("Add a Person"), &[who, rows::group("", &[add.clone().upcast()])]);
    dialog.set_content_height(INVITE);
    add.add_css_class("suggested-action");
    let filled = login.clone();
    let own = Rc::new(RefCell::new(String::new()));
    let ours = own.clone();
    name.connect_changed(move |name| {
        if filled.text() == *ours.borrow() {
            ours.replace(users::login_for(&name.text()));
            filled.set_text(&ours.borrow());
        }
    });
    let (button, secret) = (add.clone(), password.clone());
    login.connect_changed(move |login| {
        let good = users::is_login(&login.text());
        let wrong = !good && !login.text().is_empty();
        if wrong {
            login.add_css_class("error")
        } else {
            login.remove_css_class("error")
        }
        button.set_sensitive(good && !secret.text().is_empty());
    });
    let (button, chosen) = (add.clone(), login.clone());
    password.connect_changed(move |password| {
        button.set_sensitive(users::is_login(&chosen.text()) && !password.text().is_empty());
    });
    let (live, shown) = (live.clone(), dialog.downgrade());
    add.connect_activated(move |_| {
        let (login, name, admin) = (login.text().to_string(), name.text().trim().to_owned(), admin.is_active());
        let password = password.text().to_string();
        glib::spawn_future_local(live.run(move || users::create(&login, &name, admin, &password)));
        if let Some(dialog) = shown.upgrade() {
            dialog.close();
        }
    });
    dialog.present(Some(over));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_portrait_is_the_middle_square_and_never_too_large() {
        let whole = gdk_pixbuf::Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, false, 8, 1600, 900).unwrap();
        whole.fill(0xff00_00ff);
        whole.new_subpixbuf(350, 0, 900, 900).fill(0x0000_ffff);
        let square = squared(&whole).unwrap();
        assert_eq!((square.width(), square.height()), (PORTRAIT, PORTRAIT));
        let bytes = square.read_pixel_bytes();
        assert_eq!((bytes[0], bytes[2]), (0, 255));
        let small = squared(&whole.new_subpixbuf(0, 0, 40, 60)).unwrap();
        assert_eq!((small.width(), small.height()), (40, 40));
    }
}
