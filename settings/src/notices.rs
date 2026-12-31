use crate::{
    columns,
    live::{Items, Line, Live},
    rows,
    store::Store,
};
use adw::prelude::*;
use niri_shell::{
    apps::{self, App, Apps},
    config::Notices,
    notify::talkers::{self, Talker},
};
use niri_shell_tongue::say;
use std::{path::PathBuf, rc::Rc};

const BELL: &str = "preferences-system-notifications-symbolic";

type Found = (Vec<App>, Vec<String>);

fn read() -> Option<Found> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    Some((Apps::scan(&apps::folders(&home)).list, talkers::known(&talkers::file())))
}

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let quieting = store.clone();
    let quiet = rows::switch(
        say!("Do Not Disturb"),
        say!("Nothing pops up. Notifications wait in the list next to the calendar, urgent ones still show"),
        store.config().notices.quiet,
        move |on| quieting.change(|c| c.notices.quiet = on),
    );
    store.keep_up(&quiet, |quiet, config| quiet.set_active(config.notices.quiet));
    let live = Live::once(store, read);
    let source = store.clone();
    let items = Items::new(|talker: &Talker| talker.id.clone(), move |talker| line(&source, talker));
    let list = rows::group(say!("Allow Notifications From"), &[columns::framed(&items.stage.stack)]);
    let page = columns::page(&[rows::group(say!("All Apps"), &[quiet.upcast()]).upcast()], &[list.upcast()]);
    let source = store.clone();
    live.start(&page, move |found| {
        let muted = source.config().notices.muted.clone();
        let list = found.map(|(apps, known)| talkers::talkers(apps, known, &muted)).unwrap_or_default();
        items.show(&list, say!("No app has told you anything yet"));
    });
    page
}

fn mute(notices: &mut Notices, id: &str, on: bool) {
    notices.muted.retain(|muted| muted != id);
    if !on {
        notices.muted.push(id.to_owned());
        notices.muted.sort();
    }
}

fn line(store: &Rc<Store>, talker: &Talker) -> Line<Talker> {
    let row = adw::SwitchRow::builder().use_markup(false).active(talker.on).build();
    row.set_title(&talker.name);
    row.add_prefix(&rows::picture(if talker.icon.is_empty() { BELL } else { &talker.icon }));
    let (store, id) = (store.clone(), talker.id.clone());
    row.connect_active_notify(move |row| store.change(|c| mute(&mut c.notices, &id, row.is_active())));
    (row.upcast(), Box::new(|_| ()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silencing_twice_and_back_leaves_no_trace() {
        let mut notices = Notices { muted: vec!["b".into()], ..Notices::default() };
        mute(&mut notices, "a", false);
        mute(&mut notices, "a", false);
        assert_eq!(notices.muted, ["a", "b"]);
        mute(&mut notices, "a", true);
        assert_eq!(notices.muted, ["b"]);
    }
}
