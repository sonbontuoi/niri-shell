use crate::{
    columns,
    live::{Items, Line, Live},
    rows,
    store::Store,
};
use adw::prelude::*;
use niri_shell::system::about::{self, Fact};
use niri_shell_tongue::say;
use std::{cell::RefCell, rc::Rc};

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let live = Live::once(store, about::read);
    let lists = [(); 2].map(|()| Items::new(|(name, _): &Fact| (*name).to_owned(), line));
    let [device, system] = [say!("Device"), say!("System")].map(|title| rows::group(title, &[]));
    device.add(&lists[0].stage.stack);
    system.add(&lists[1].stage.stack);
    let copy = rows::small_button("edit-copy-symbolic", say!("Copy the details"));
    device.set_header_suffix(Some(&copy));
    let known = Rc::new(RefCell::new(String::new()));
    let (text, saying) = (known.clone(), store.clone());
    copy.connect_clicked(move |button| {
        button.clipboard().set_text(&text.borrow());
        saying.say(say!("Copied"));
    });
    let page = columns::page(&[device.upcast()], &[system.upcast()]);
    live.start(&page, move |parts| {
        let parts = parts.map(Vec::as_slice).unwrap_or_default();
        for ((_, facts), list) in parts.iter().zip(&lists) {
            list.show(facts, say!("Nothing to show"));
        }
        let all = parts.iter().flat_map(|(_, facts)| facts);
        known.replace(all.map(|(name, value)| format!("{name}: {}\n", value.replace('\n', ", "))).collect());
    });
    page
}

fn line((name, _): &Fact) -> Line<Fact> {
    let row = adw::ActionRow::builder().title(*name).build();
    let value = gtk::Label::builder().selectable(true).wrap(true).xalign(1.0).css_classes(["dim-label"]).build();
    value.set_justify(gtk::Justification::Right);
    value.set_margin_top(12);
    value.set_margin_bottom(12);
    row.add_suffix(&value);
    (row.upcast(), Box::new(move |(_, now): &Fact| value.set_text(now)))
}
