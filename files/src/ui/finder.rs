use super::{
    desk::desk,
    drawn::{FILTER, FIND_HERE, drawn},
    fade,
    view::Search,
};
use crate::core::search::{Query, What};
use adw::prelude::*;
use gtk::glib;
use niri_shell_tongue::{say, word};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const CALM: u64 = 160;
const DAY: i64 = 86400;
const KINDS: [(&str, What); 7] = [
    (word!("Anything"), What::Any),
    (word!("Folders"), What::Folders),
    (word!("Documents"), What::Documents),
    (word!("Images"), What::Images),
    (word!("Audio"), What::Audio),
    (word!("Videos"), What::Videos),
    (word!("Archives"), What::Archives),
];
const TIMES: [(&str, i64); 6] = [
    (word!("Any time"), 0),
    (word!("Today"), 0),
    (word!("Last 7 days"), 7),
    (word!("Last 30 days"), 30),
    (word!("Last year"), 365),
    (word!("Last 5 years"), 1826),
];

pub struct Finder {
    pub root: gtk::Box,
    pub text: gtk::Text,
    here: gtk::Image,
    wide: gtk::Image,
    filters: gtk::MenuButton,
    kind: gtk::DropDown,
    time: gtk::DropDown,
    inside: gtk::DropDown,
    everywhere: Cell<bool>,
    waiting: RefCell<Option<glib::SourceId>>,
    tell: Box<dyn Fn(Search)>,
}

fn drop_down(words: &[&str]) -> gtk::DropDown {
    gtk::DropDown::builder().model(&gtk::StringList::new(words)).valign(gtk::Align::Center).build()
}

impl Finder {
    pub fn new(tell: impl Fn(Search) + 'static) -> Rc<Self> {
        let (here, wide) = (drawn(FIND_HERE), gtk::Image::from_icon_name("system-search-symbolic"));
        let text = gtk::Text::builder().hexpand(true).build();
        let clear = gtk::Button::builder()
            .icon_name("edit-clear-symbolic")
            .tooltip_text(say!("Clear"))
            .css_classes(["flat"])
            .build();
        fade::hide(&clear);
        let kind = drop_down(&KINDS.map(|(word, _)| say(word)));
        let time = drop_down(&TIMES.map(|(word, _)| say(word)));
        let inside = drop_down(&[say!("Names"), say!("Names and text")]);
        let rows = gtk::Grid::builder().row_spacing(9).column_spacing(18).css_classes(["filters"]).build();
        let choices = [(say!("Type"), &kind), (say!("Modified"), &time), (say!("Look in"), &inside)];
        for (at, (word, choice)) in choices.into_iter().enumerate() {
            rows.attach(&gtk::Label::builder().label(word).xalign(0.0).hexpand(true).build(), 0, at as i32, 1, 1);
            rows.attach(choice, 1, at as i32, 1, 1);
        }
        let filters = gtk::MenuButton::builder().child(&drawn(FILTER)).tooltip_text(say!("Filter Search Results"));
        let filters = filters.popover(&gtk::Popover::builder().child(&rows).build()).css_classes(["flat"]).build();
        let root = gtk::Box::builder().css_classes(["finder"]).hexpand(true).valign(gtk::Align::Center).build();
        root.append(&here);
        root.append(&wide);
        root.append(&text);
        root.append(&clear);
        root.append(&filters);
        let finder = Rc::new(Self {
            root,
            text,
            here,
            wide,
            filters,
            kind,
            time,
            inside,
            everywhere: Cell::default(),
            waiting: RefCell::default(),
            tell: Box::new(tell),
        });
        let own = Rc::downgrade(&finder);
        let cross = clear.clone();
        finder.text.connect_changed(move |text| {
            fade::reveal(&cross, text.text_length() > 0);
            if let Some(finder) = own.upgrade() {
                finder.soon();
            }
        });
        let text = finder.text.clone();
        clear.connect_clicked(move |_| {
            text.set_text("");
            text.grab_focus();
        });
        for choice in [&finder.kind, &finder.time, &finder.inside] {
            let own = Rc::downgrade(&finder);
            choice.connect_selected_notify(move |_| {
                if let Some(finder) = own.upgrade() {
                    finder.soon();
                }
            });
        }
        finder
    }

    fn soon(self: &Rc<Self>) {
        if let Some(old) = self.waiting.take() {
            old.remove();
        }
        let own = Rc::downgrade(self);
        let wait = fade::after(CALM, move || {
            if let Some(finder) = own.upgrade() {
                finder.waiting.take();
                (finder.tell)(finder.search());
            }
        });
        self.waiting.replace(Some(wait));
    }

    pub fn stop(&self) {
        if let Some(old) = self.waiting.take() {
            old.remove();
        }
    }

    pub fn search(&self) -> Search {
        let midnight = || {
            let now = glib::DateTime::now_local().ok()?;
            glib::DateTime::from_local(now.year(), now.month(), now.day_of_month(), 0, 0, 0.0).ok()
        };
        let since = midnight().map(|day| day.to_unix()).filter(|_| self.time.selected() > 0);
        let (hidden, deep) = (desk().prefs().hidden, desk().prefs().deep_search);
        let what = KINDS[self.kind.selected() as usize % KINDS.len()].1;
        if [&self.kind, &self.time, &self.inside].iter().any(|choice| choice.selected() > 0) {
            self.filters.add_css_class("accent")
        } else {
            self.filters.remove_css_class("accent")
        }
        Search {
            query: Query {
                words: self.text.text().into(),
                what,
                since: since.map(|since| since - TIMES[self.time.selected() as usize % TIMES.len()].1 * DAY),
                hidden,
                deep: deep || self.everywhere.get(),
                inside: self.inside.selected() > 0,
            },
            everywhere: self.everywhere.get(),
        }
    }

    pub fn show(self: &Rc<Self>, search: &Search) {
        self.everywhere.set(search.everywhere);
        self.here.set_visible(!search.everywhere);
        self.wide.set_visible(search.everywhere);
        self.text.set_placeholder_text(Some(if search.everywhere {
            say!("Search everywhere")
        } else {
            say!("Search current folder")
        }));
        if self.text.text() != search.query.words {
            self.text.set_text(&search.query.words);
            self.text.set_position(-1);
            self.stop();
        }
    }
}
