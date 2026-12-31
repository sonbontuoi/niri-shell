use super::desk::desk;
use crate::core::{columns, prefs::Prefs};
use adw::prelude::*;
use niri_shell_tongue::say;

type Read = fn(&Prefs) -> bool;
type Write = fn(&mut Prefs, bool);

fn switch(title: &str, subtitle: &str, read: Read, write: Write) -> gtk::Widget {
    let row = adw::SwitchRow::builder().title(title).subtitle(subtitle).active(read(&desk().prefs())).build();
    row.connect_active_notify(move |row| desk().change(|prefs| write(prefs, row.is_active())));
    row.upcast()
}

fn group(title: &str, detail: &str, rows: &[gtk::Widget]) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title(title).description(detail).build();
    rows.iter().for_each(|row| group.add(row));
    group
}

fn click() -> gtk::Widget {
    let choice = adw::ToggleGroup::builder().valign(gtk::Align::Center).build();
    for (name, label) in [("one", say!("Single-Click")), ("two", say!("Double-Click"))] {
        choice.add(adw::Toggle::builder().name(name).label(label).build());
    }
    choice.set_active_name(Some(if desk().prefs().single_click { "one" } else { "two" }));
    choice.connect_active_name_notify(|choice| {
        let one = choice.active_name().as_deref() == Some("one");
        desk().change(|prefs| prefs.single_click = one);
    });
    let row = adw::ActionRow::builder().title(say!("Action to Open Items")).build();
    row.add_suffix(&choice);
    row.upcast()
}

pub fn show(over: &impl IsA<gtk::Widget>) {
    let page = adw::PreferencesPage::new();
    page.add(&group(
        say!("General"),
        "",
        &[switch(say!("Sort Folders Before Files"), "", |p| p.folders_first, |p, on| p.folders_first = on), click()],
    ));
    page.add(&group(
        say!("Optional Context Menu Actions"),
        say!("Show more actions in the menus. Keyboard shortcuts can be used even if the actions are not shown."),
        &[
            switch(say!("Create Link"), "", |p| p.link, |p, on| p.link = on),
            switch(say!("Delete Permanently"), "", |p| p.delete, |p, on| p.delete = on),
        ],
    ));
    page.add(&group(
        say!("Performance"),
        say!("These features may cause slowdowns in very large folders."),
        &[
            switch(say!("Search in Subfolders"), "", |p| p.deep_search, |p, on| p.deep_search = on),
            switch(say!("Show Thumbnails"), "", |p| p.thumbnails, |p, on| p.thumbnails = on),
        ],
    ));
    let dialog = adw::PreferencesDialog::builder().search_enabled(true).build();
    dialog.add(&page);
    dialog.present(Some(over));
}

pub fn columns(over: &impl IsA<gtk::Widget>) {
    let rows = columns::ALL.map(|(column, _, title, _)| {
        let shown = desk().prefs().columns.contains(&column);
        let row = adw::SwitchRow::builder().title(say(title)).active(shown).build();
        row.connect_active_notify(move |row| {
            let on = row.is_active();
            desk().change(|prefs| {
                prefs.columns.retain(|own| *own != column);
                prefs.columns.extend(on.then_some(column));
                prefs.columns.sort_by_key(|own| *own as usize);
            });
        });
        (column, row)
    });
    let list = adw::PreferencesGroup::builder().description(say!("Choose what the list view tells about each file."));
    let list = list.build();
    rows.iter().for_each(|(_, row)| list.add(row));
    let usual = adw::ButtonRow::builder().title(say!("Use Default")).build();
    usual.connect_activated(move |_| {
        rows.iter().for_each(|(column, row)| row.set_active(columns::USUAL.contains(column)));
    });
    let page = adw::PreferencesPage::new();
    page.add(&list);
    page.add(&group("", "", &[usual.upcast()]));
    let dialog = adw::PreferencesDialog::builder().title(say!("Visible Columns")).content_width(400).build();
    dialog.add(&page);
    dialog.present(Some(over));
}

pub fn about(over: &impl IsA<gtk::Widget>) {
    let about = adw::AboutDialog::builder().application_name(crate::NAME).application_icon("system-file-manager");
    let about = about.version(env!("CARGO_PKG_VERSION")).comments(say!("Files for niri-shell")).build();
    about.present(Some(over));
}

pub fn shortcuts(over: &impl IsA<gtk::Widget>) {
    let dialog = adw::ShortcutsDialog::new();
    for (title, items) in super::acts::KEYS {
        let section = adw::ShortcutsSection::new(Some(say(title)));
        items.iter().for_each(|(label, keys)| section.add(adw::ShortcutsItem::new(say(label), keys)));
        dialog.add(section);
    }
    dialog.present(Some(over));
}
