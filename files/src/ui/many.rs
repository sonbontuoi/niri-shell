use super::{entry::Entry, fade::reveal, jobs};
use crate::{
    core::{
        kind_of,
        rename::{self, COUNTERS, ORIGINAL, Rule},
    },
    work::Task,
};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell_tongue::say;
use std::{cell::RefCell, rc::Rc};

pub fn show(over: &impl IsA<gtk::Widget>, entries: &[Entry]) {
    let names: Rc<Vec<(String, bool)>> =
        Rc::new(entries.iter().map(|entry| (entry.facts().name.clone(), entry.facts().folder)).collect());
    let files: Rc<Vec<gio::File>> = Rc::new(entries.iter().map(Entry::file).collect());
    let folders = names.iter().filter(|(_, folder)| *folder).count();
    let what = match folders {
        0 => say!("Rename {} Files", names.len()),
        some if some == names.len() => say!("Rename {} Folders", some),
        _ => say!("Rename {} Files and Folders", names.len()),
    };
    let (yes, no) = (
        gtk::Button::builder().label(say!("Rename")).css_classes(["suggested-action"]).build(),
        gtk::Button::with_label(say!("Cancel")),
    );
    let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
    header.pack_start(&no);
    header.pack_end(&yes);

    let by_template = gtk::CheckButton::builder().label(say!("Rename using a template")).active(true).build();
    let by_text = gtk::CheckButton::builder().label(say!("Find and replace text")).group(&by_template).build();
    let modes = adw::WrapBox::builder().child_spacing(18).line_spacing(6).align(0.5).build();
    modes.append(&by_template);
    modes.append(&by_text);

    let template = gtk::Entry::builder().text(ORIGINAL).hexpand(true).activates_default(true).build();
    let menu = gio::Menu::new();
    let tokens = gio::Menu::new();
    COUNTERS
        .iter()
        .for_each(|token| tokens.append(Some(token.trim_matches(['[', ']'])), Some(&format!("many.add::{token}"))));
    menu.append_section(Some(say!("Automatic Numbers")), &tokens);
    let original = gio::Menu::new();
    original.append(Some(say!("Original File Name")), Some(&format!("many.add::{ORIGINAL}")));
    menu.append_section(Some(say!("Metadata")), &original);
    let add = gtk::MenuButton::builder().menu_model(&menu).tooltip_text(say!("Add")).build();
    add.set_child(Some(&adw::ButtonContent::builder().icon_name("list-add-symbolic").label(say!("Add")).build()));
    let actions = gio::SimpleActionGroup::new();
    let insert = gio::SimpleAction::new("add", Some(glib::VariantTy::STRING));
    let field = template.clone();
    insert.connect_activate(move |_, token| {
        let Some(token) = token.and_then(|token| token.str()) else { return };
        let mut at = field.position();
        field.insert_text(token, &mut at);
        field.grab_focus();
        field.set_position(at);
    });
    actions.add_action(&insert);
    let first = gtk::Box::builder().css_classes(["linked"]).build();
    first.append(&template);
    first.append(&add);

    let labelled = |title: &str| {
        let entry = gtk::Entry::builder().placeholder_text(title).hexpand(true).activates_default(true).build();
        entry.update_property(&[gtk::accessible::Property::Label(title)]);
        entry
    };
    let (find, with) = (labelled(say!("Existing text")), labelled(say!("Replace with")));
    let second = gtk::Box::builder().spacing(6).build();
    second.append(&find);
    second.append(&with);
    let fields = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build();
    fields.add_named(&first, Some("template"));
    fields.add_named(&second, Some("text"));

    let table = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["rename-table"]).build();
    let label = |text: &str| {
        gtk::Label::builder()
            .label(text)
            .xalign(0.0)
            .hexpand(true)
            .width_chars(4)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build()
    };
    let mut results = Vec::new();
    for (name, _) in names.iter() {
        let line = gtk::Box::builder().spacing(12).homogeneous(false).build();
        let (old, new) = (label(name), label(name));
        line.append(&old);
        line.append(&gtk::Image::from_icon_name("go-next-symbolic"));
        line.append(&new);
        let pair = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        pair.add_widget(&old);
        pair.add_widget(&new);
        table.append(&line);
        results.push(new);
    }
    let problem = gtk::Label::builder().wrap(true).css_classes(["error", "caption"]).build();
    super::fade::hide(&problem);
    let scrolled =
        gtk::ScrolledWindow::builder().child(&table).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).css_classes(["form"]).build();
    [modes.upcast_ref::<gtk::Widget>(), fields.upcast_ref(), problem.upcast_ref(), scrolled.upcast_ref()]
        .into_iter()
        .for_each(|part| page.append(part));
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&page));
    view.insert_action_group("many", Some(&actions));
    let dialog = adw::Dialog::builder()
        .title(what)
        .content_width(600)
        .content_height(560)
        .child(&view)
        .default_widget(&yes)
        .build();

    let made: Rc<RefCell<Vec<String>>> = Rc::default();
    let refresh = {
        let (template, find, with, by_template, made, files, yes) = (
            template.clone(),
            find.clone(),
            with.clone(),
            by_template.clone(),
            made.clone(),
            files.clone(),
            yes.clone(),
        );
        Rc::new(move || {
            let rule = if by_template.is_active() {
                Rule::Template(template.text().into())
            } else {
                Rule::Replace { find: find.text().into(), with: with.text().into() }
            };
            let new = rename::apply(&rule, &names);
            let old: Vec<String> = names.iter().map(|(name, _)| name.clone()).collect();
            let up = files.first().and_then(|file| file.parent());
            let bad =
                rename::clashes(&old, &new, |name| up.as_ref().is_some_and(|up| kind_of(&up.child(name)).is_some()));
            for (at, (label, name)) in results.iter().zip(&new).enumerate() {
                label.set_text(name);
                if bad.contains(&at) { label.add_css_class("error") } else { label.remove_css_class("error") }
            }
            if let Some(at) = bad.first() {
                problem.set_text(&say!("“{}” is not a valid name or is already used.", new[*at]));
            }
            reveal(&problem, !bad.is_empty());
            yes.set_sensitive(bad.is_empty() && new != old);
            made.replace(new);
        })
    };
    refresh();
    for entry in [&template, &find, &with] {
        let refresh = refresh.clone();
        entry.connect_changed(move |_| refresh());
    }
    by_template.connect_toggled(move |by_template| {
        fields.set_visible_child_name(if by_template.is_active() { "template" } else { "text" });
        refresh();
    });
    let closing = dialog.clone();
    no.connect_clicked(move |_| {
        closing.close();
    });
    let closing = dialog.clone();
    yes.connect_clicked(move |_| {
        jobs::start(Task::Rename(files.iter().cloned().zip(made.borrow().iter().cloned()).collect()));
        closing.close();
    });
    dialog.set_focus(Some(&template));
    dialog.present(Some(over));
}
