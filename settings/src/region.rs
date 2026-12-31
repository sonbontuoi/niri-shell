use crate::{columns, fade, live::Live, rows, store::Store};
use adw::prelude::*;
use gtk::glib;
use niri_shell::{
    config::Language,
    system::{
        self,
        region::{self, Region},
    },
};
use niri_shell_tongue::say;
use std::{cell::RefCell, rc::Rc};

type Seen = Rc<RefCell<Region>>;

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let live = Live::seldom(store, region::read);
    let seen = Seen::default();
    let language = picker(say!("Language"), &live, &seen, |now, code| region::set(code, &now.formats));
    let formats = picker(say!("Formats"), &live, &seen, |now, code| region::set(&now.language, code));

    let later = adw::ActionRow::builder().title(say!("Log out and back in to use the new choice")).build();
    later.add_prefix(&gtk::Image::from_icon_name("system-log-out-symbolic"));
    fade::hide(&later);

    let whole = rows::group(
        say!("Whole System"),
        &[language.clone().upcast(), formats.clone().upcast(), later.clone().upcast()],
    );
    let page = columns::page(&[whole.upcast()], &[rows::group(say!("This Desktop"), &[ours(store)]).upcast()]);
    live.start(&page, move |now| {
        let Some(now) = now else { return };
        let before = seen.replace(now.clone());
        if before.known != now.known {
            let names: Vec<&str> = now.known.iter().map(|(_, name)| name.as_str()).collect();
            for row in [&language, &formats] {
                row.set_model(Some(&gtk::StringList::new(&names)));
            }
        }
        for (row, code) in [(&language, &now.language), (&formats, &now.formats)] {
            let at = now.known.iter().position(|(known, _)| region::same(known, code));
            row.set_selected(at.map_or(gtk::INVALID_LIST_POSITION, |at| at as u32));
        }
        formats.set_subtitle(&now.sample);
        let waits = |key: &str, code: &str| std::env::var(key).is_ok_and(|used| !region::same(&used, code));
        fade::reveal(&later, waits("LANG", &now.language) || waits("LC_TIME", &now.formats));
    });
    page
}

fn ours(store: &Rc<Store>) -> gtk::Widget {
    const ALL: [Language; 3] = [Language::System, Language::English, Language::Vietnamese];
    let names = [say!("Same as above"), "English", "Tiếng Việt"].map(str::to_owned);
    let place = |store: &Store| ALL.iter().position(|one| *one == store.config().language).unwrap_or(0);
    let changing = store.clone();
    let row = rows::choice(say!("Language"), &names, place(store), move |at| {
        changing.change(|c| c.language = ALL[at]);
    });
    if let Some(row) = row.downcast_ref::<adw::ComboRow>() {
        row.set_subtitle(say!("Bar, panels, Settings and Files"));
        let (row, source) = (row.clone(), Rc::downgrade(store));
        store.on_reset(move || {
            if let Some(store) = source.upgrade() {
                row.set_selected(place(&store) as u32);
            }
        });
    }
    row
}

fn picker(
    title: &str,
    live: &Rc<Live<Region>>,
    seen: &Seen,
    order: fn(&Region, &str) -> system::Words,
) -> adw::ComboRow {
    let row = adw::ComboRow::builder().title(title).subtitle(" ").enable_search(true).build();
    let text = gtk::PropertyExpression::new(gtk::StringObject::static_type(), gtk::Expression::NONE, "string");
    row.set_expression(Some(&text));
    row.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
    let (live, seen) = (live.clone(), seen.clone());
    row.connect_selected_notify(move |row| {
        let now = seen.borrow().clone();
        if let Some((code, _)) = now.known.get(row.selected() as usize).filter(|_| live.by_hand()) {
            let words = order(&now, code);
            glib::spawn_future_local(live.run(move || system::tell(&words)));
        }
    });
    row
}
