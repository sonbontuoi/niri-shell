use super::{entry::Entry, fade::reveal, questions};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell_tongue::say;
use std::rc::Rc;

pub fn launch(app: &gio::AppInfo, files: &[gio::File], over: &impl IsA<gtk::Widget>) {
    let uris: Vec<glib::GString> = files.iter().map(|file| file.uri()).collect();
    let uris: Vec<&str> = uris.iter().map(glib::GString::as_str).collect();
    let context = over.as_ref().display().app_launch_context();
    if let Err(error) = app.launch_uris(&uris, Some(&context)) {
        questions::fail_with(&say!("Could Not Open {}", app.display_name()), &error);
    }
}

pub fn open(over: &impl IsA<gtk::Widget>, entries: &[Entry]) {
    let Some(first) = entries.first() else { return };
    let (kind, name) = (first.facts().kind.clone(), first.facts().name.clone());
    let files: Vec<gio::File> = entries.iter().map(Entry::file).collect();
    let main = gio::AppInfo::default_for_type(&kind, false);
    let near = gio::AppInfo::recommended_for_type(&kind);
    let is = |a: &gio::AppInfo, b: &gio::AppInfo| a.equal(b);
    let mut apps: Vec<(gio::AppInfo, &str)> = main.iter().map(|app| (app.clone(), say!("Default App"))).collect();
    for app in near {
        if !apps.iter().any(|(known, _)| is(known, &app)) {
            apps.push((app, say!("Recommended Apps")));
        }
    }
    let mut rest: Vec<gio::AppInfo> = gio::AppInfo::all().into_iter().filter(|app| app.should_show()).collect();
    rest.sort_by_key(|app| app.display_name().to_lowercase());
    for app in rest {
        if !apps.iter().any(|(known, _)| is(known, &app)) {
            apps.push((app, say!("Other Apps")));
        }
    }

    let list = gtk::ListBox::builder().css_classes(["navigation-sidebar", "apps"]).build();
    let mut heads = Vec::new();
    for (app, head) in &apps {
        let line = gtk::Box::builder().spacing(12).build();
        let icon = gtk::Image::builder().pixel_size(32).build();
        match app.icon() {
            Some(gicon) => icon.set_from_gicon(&gicon),
            None => icon.set_icon_name(Some("application-x-executable")),
        }
        line.append(&icon);
        line.append(&gtk::Label::builder().label(app.display_name()).ellipsize(gtk::pango::EllipsizeMode::End).build());
        list.append(&line);
        heads.push(*head);
    }
    let heads = Rc::new(heads);
    let names: Rc<Vec<String>> = Rc::new(apps.iter().map(|(app, _)| app.display_name().to_lowercase()).collect());
    let titles = heads.clone();
    list.set_header_func(move |row, before| {
        let head = titles[row.index() as usize];
        let same = before.is_some_and(|before| titles[before.index() as usize] == head);
        let label = gtk::Label::builder().label(head).xalign(0.0).css_classes(["heading", "section"]).build();
        row.set_header((!same).then_some(&label));
    });
    let find = gtk::SearchEntry::builder().placeholder_text(say!("Search apps")).search_delay(0).hexpand(true).build();
    let (sought, known) = (find.clone(), names.clone());
    list.set_filter_func(move |row| names[row.index() as usize].contains(&sought.text().to_lowercase()));
    let shown = list.clone();
    find.connect_search_changed(move |find| {
        shown.invalidate_filter();
        let words = find.text().to_lowercase();
        let first = known.iter().position(|name| name.contains(&words));
        shown.select_row(first.and_then(|at| shown.row_at_index(at as i32)).as_ref());
    });
    list.select_row(list.row_at_index(0).as_ref());

    let words = gtk::Label::builder()
        .label(say!("Choose an app to open “{}”", name))
        .wrap(true)
        .justify(gtk::Justification::Center);
    let words = words.css_classes(["dim-label"]).build();
    let always = adw::SwitchRow::builder()
        .title(say!("Always use for this file type"))
        .subtitle(glib::markup_escape_text(&gio::content_type_get_description(&kind)))
        .build();
    let bottom = gtk::ListBox::builder().css_classes(["boxed-list"]).selection_mode(gtk::SelectionMode::None).build();
    bottom.append(&always);
    let scrolled =
        gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).css_classes(["form"]).build();
    page.append(&words);
    page.append(&find);
    page.append(&scrolled);
    page.append(&bottom);
    let (yes, no) = (
        gtk::Button::builder().label(say!("Open")).css_classes(["suggested-action"]).build(),
        gtk::Button::with_label(say!("Cancel")),
    );
    let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
    header.pack_start(&no);
    header.pack_end(&yes);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&page));
    let dialog = adw::Dialog::builder()
        .title(say!("Open With"))
        .content_width(420)
        .content_height(560)
        .child(&view)
        .default_widget(&yes)
        .build();
    let closing = dialog.clone();
    no.connect_clicked(move |_| {
        closing.close();
    });
    let button = yes.clone();
    list.connect_selected_rows_changed(move |list| button.set_sensitive(list.selected_row().is_some()));
    let (closing, over_, rows) = (dialog.clone(), over.as_ref().clone(), list.clone());
    let go = Rc::new(move || {
        let Some((app, _)) = rows.selected_row().and_then(|row| apps.get(row.index() as usize)) else { return };
        if always.is_active()
            && let Err(error) = app.set_as_default_for_type(&kind)
        {
            questions::fail_with(say!("Could Not Set the Default App"), &error);
        }
        launch(app, &files, &over_);
        closing.close();
    });
    let act = go.clone();
    yes.connect_clicked(move |_| act());
    let act = go.clone();
    find.connect_activate(move |_| act());
    list.connect_row_activated(move |_, _| go());
    reveal(&words, true);
    dialog.set_focus(Some(&find));
    dialog.present(Some(over));
}
