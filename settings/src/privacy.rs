use crate::{
    columns, fade,
    live::{Items, Line, Live},
    rows,
    store::Store,
};
use adw::prelude::*;
use gtk::glib;
use niri_shell::{
    apps::{self, Apps},
    system::privacy::{self, Grant, Privacy},
};
use niri_shell_tongue::{fill, say, word};
use std::{path::PathBuf, rc::Rc, time::Duration};

const DAYS: [u32; 5] = [1, 7, 14, 30, 60];
const WRITTEN: Duration = Duration::from_millis(600);
const ASKING: &str =
    word!("Only apps that ask first are listed. Others can use the camera and microphone without asking");

type Job = fn() -> Result<(), String>;

fn many(count: usize, one: &str, some: &str) -> String {
    match count {
        0 => say!("None").to_owned(),
        1 => one.to_owned(),
        _ => fill(some, &[&count]),
    }
}

fn place(days: u32) -> usize {
    DAYS.iter().position(|known| *known >= days).unwrap_or(DAYS.len() - 1)
}

fn stored(row: &str, button: &str) -> (adw::ActionRow, gtk::Button) {
    let row = adw::ActionRow::builder().title(row).build();
    let button = gtk::Button::builder().label(button).valign(gtk::Align::Center).css_classes(["pill-small"]).build();
    row.add_suffix(&button);
    (row, button)
}

fn after_asking(live: &Rc<Live<Privacy>>, button: &gtk::Button, asked: [&'static str; 3], job: Job) {
    let live = live.clone();
    button.connect_clicked(move |button| {
        let (live, button) = (live.clone(), button.clone());
        glib::spawn_future_local(async move {
            if rows::sure(&button, asked[0], asked[1], asked[2]).await {
                button.set_sensitive(false);
                live.run(job).await;
            }
        });
    });
}

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let live = Live::seldom(store, privacy::read);

    let turning = live.clone();
    let remember = rows::switch(
        say!("Remember recent files"),
        say!("Shown under Recent in Files and when you open a file"),
        true,
        move |on| {
            if turning.by_hand() {
                turning.order(privacy::remember(on));
            }
        },
    );
    let (recent, clear) = stored(say!("Recent files"), say!("Clear…"));
    let clearing = live.clone();
    clear.connect_clicked(move |button| {
        let (live, button) = (clearing.clone(), button.clone());
        glib::spawn_future_local(async move {
            let detail = say!("Only the list goes away. The files stay where they are.");
            if rows::sure(&button, say!("Clear the list of recent files?"), detail, say!("Clear")).await {
                button.set_sensitive(false);
                if let Err(error) = gtk::RecentManager::default().purge_items() {
                    live.store.say(error.message());
                }
                glib::timeout_future(WRITTEN).await;
                live.run(|| Ok(())).await;
            }
        });
    });

    let (trash, empty) = stored(say!("Trash"), say!("Empty…"));
    let asked = [
        say!("Empty the trash?"),
        say!("Everything in it is deleted for good, also on drives plugged in now."),
        say!("Empty"),
    ];
    after_asking(&live, &empty, asked, privacy::empty_trash);
    let turning = live.clone();
    let tidy =
        rows::switch(say!("Delete old items by itself"), say!("Gone for good, a few times a day"), false, move |on| {
            if turning.by_hand() {
                turning.order(privacy::tidy(on));
            }
        });
    let names = DAYS.map(|days| if days == 1 { "1 day".to_owned() } else { format!("{days} days") });
    let picking = live.clone();
    let after = rows::choice(say!("After"), &names, place(30), move |at| {
        if let Some(days) = DAYS.get(at).filter(|_| picking.by_hand()) {
            picking.order(privacy::age(*days));
        }
    });
    fade::hide(&after);

    let (screens, forget) = stored(say!("Remembered permissions"), say!("Forget…"));
    let asked = [
        say!("Forget who may record the screen?"),
        say!("Apps you allowed before have to ask again the next time they record or share the screen."),
        say!("Forget"),
    ];
    after_asking(&live, &forget, asked, privacy::forget_screens);

    let source = live.clone();
    let grants =
        Items::new(|grant: &Grant| format!("{} {}", grant.device, grant.app), move |grant| line(&source, grant));
    let devices = rows::group(say!("Camera and Microphone"), &[grants.stage.stack.clone().upcast()]);
    devices.set_description(Some(say(ASKING)));

    let recents = rows::group(say!("Recent Files"), &[remember.clone().upcast(), recent.clone().upcast()]);
    let bin = rows::group(say!("Trash"), &[trash.clone().upcast(), tidy.clone().upcast(), after.clone()]);
    let recording = rows::group(say!("Screen Recording"), &[screens.clone().upcast()]);
    let page = columns::page(&[recents.upcast(), bin.upcast()], &[recording.upcast(), devices.upcast()]);
    live.start(&page, move |now| {
        let Some(now) = now else { return };
        remember.set_active(now.remember);
        tidy.set_active(now.tidy);
        fade::reveal(&after, now.tidy);
        if let Some(after) = after.downcast_ref::<adw::ComboRow>() {
            after.set_selected(place(now.days) as u32);
        }
        for (row, button, count, one, some) in [
            (&recent, &clear, now.recent, say!("1 file"), say!("{} files")),
            (&trash, &empty, now.trash, say!("1 item"), say!("{} items")),
            (&screens, &forget, now.screens, say!("You allowed an app once"), say!("You allowed an app {} times")),
        ] {
            row.set_subtitle(&many(count, one, some));
            button.set_sensitive(count > 0);
        }
        grants.show(&now.grants, say!("No app has asked yet"));
    });
    page
}

fn line(live: &Rc<Live<Privacy>>, grant: &Grant) -> Line<Grant> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let app = Apps::scan(&apps::folders(&home)).list.into_iter().find(|app| app.id == grant.app);
    let (name, icon) = app.map_or_else(|| (grant.app.clone(), String::new()), |app| (app.name, app.icon));
    let row = adw::SwitchRow::builder().use_markup(false).active(grant.on).build();
    row.set_title(&name);
    let mut device = grant.device.clone();
    device[..1].make_ascii_uppercase();
    row.set_subtitle(&device);
    row.add_prefix(&rows::picture(&icon));
    let (live, asked) = (live.clone(), grant.clone());
    row.connect_active_notify(move |row| {
        if live.by_hand() {
            live.order(privacy::allow(&Grant { on: row.is_active(), ..asked.clone() }));
        }
    });
    let shown = row.clone();
    (row.upcast(), Box::new(move |now: &Grant| shown.set_active(now.on)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_age_from_elsewhere_lands_on_the_next_choice() {
        assert_eq!([1, 7, 10, 30, 365].map(place), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn counts_read_like_words() {
        assert_eq!([0, 1, 2].map(|count| many(count, "1 item", "{} items")), ["None", "1 item", "2 items"]);
    }
}
