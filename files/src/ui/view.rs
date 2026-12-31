use super::{
    desk::{News, desk},
    drag,
    entry::Entry,
    fade::{self, Stage, reveal},
    feed::{Feed, State},
    menus,
    slot::{self, Slot},
    tiles,
};
use crate::core::{
    columns::{self, Column},
    format::Tally,
    order::{By, Order},
    place::Place,
    prefs::{GRID_SIZES, LIST_SIZES, Prefs},
    read::Source,
    search::{Query, like},
};
use adw::{prelude::*, subclass::prelude::*};
use gtk::{gdk, gio, glib};
use niri_shell_tongue::say;
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashSet,
    rc::Rc,
};

const SLOW: u64 = 250;
const STEP: u32 = 4;
const MANY: u32 = 2000;

#[derive(Clone, PartialEq)]
pub enum Say {
    Moved,
    Picked,
    Typed(gtk::EventControllerKey, gdk::Key),
    Open(Vec<Entry>),
    OpenAside(Entry),
}

type Tell = Rc<dyn Fn(&View, Say) -> bool>;

#[derive(Clone, Default, PartialEq)]
pub struct Search {
    pub query: Query,
    pub everywhere: bool,
}

pub struct Parts {
    layers: gtk::Overlay,
    place: RefCell<Place>,
    back: RefCell<Vec<Place>>,
    forward: RefCell<Vec<Place>>,
    search: RefCell<Option<Search>>,
    feed: RefCell<Option<Rc<Feed>>>,
    coming: RefCell<Option<Rc<Feed>>>,
    trouble: RefCell<Option<glib::Error>>,
    hidden: gtk::FilterListModel,
    filter: gtk::CustomFilter,
    sorter: gtk::CustomSorter,
    selection: gtk::MultiSelection,
    order: Rc<Cell<Order>>,
    stamped: Rc<Cell<bool>>,
    grid: gtk::GridView,
    list: gtk::ColumnView,
    columns: [gtk::ColumnViewColumn; columns::ALL.len()],
    grid_box: gtk::ScrolledWindow,
    list_box: gtk::ScrolledWindow,
    empty: adw::StatusPage,
    dots: gtk::Box,
    stage: Stage,
    status: gtk::Label,
    wanted: RefCell<HashSet<String>>,
    next: Cell<Option<u32>>,
    say: RefCell<Option<Tell>>,
    seen: RefCell<Prefs>,
    syncing: Cell<bool>,
    counting: Cell<bool>,
    narrow: Cell<bool>,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct View {
        pub parts: OnceCell<Parts>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for View {
        const NAME: &'static str = "NsfView";
        type Type = super::View;
        type ParentType = adw::Bin;
    }

    impl ObjectImpl for View {}
    impl WidgetImpl for View {}
    impl BinImpl for View {}
}

glib::wrapper! {
    pub struct View(ObjectSubclass<imp::View>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

fn column(title: &str, factory: &gtk::SignalListItemFactory, sorts: bool) -> gtk::ColumnViewColumn {
    let column = gtk::ColumnViewColumn::new(Some(title), Some(factory.clone()));
    if sorts {
        column.set_sorter(Some(&gtk::CustomSorter::new(|_, _| gtk::Ordering::Equal)));
    }
    column
}

fn lifted(view: &glib::WeakRef<View>, slot: Slot) -> Slot {
    match view.upgrade() {
        Some(view) => drag::liftable(&view, slot),
        None => slot,
    }
}

fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let scrolled = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(child);
    scrolled.vexpand(true).hexpand(true).build()
}

impl View {
    pub fn new(place: Place, select: &[gio::File]) -> Self {
        let view: Self = glib::Object::new();
        let _ = view.imp().parts.set(build(place));
        let it = view.it();
        it.layers.set_child(Some(&it.stage.stack));
        it.layers.add_overlay(&it.status);
        view.set_child(Some(&it.layers));
        view.connect();
        view.apply_zoom();
        view.want(select);
        view.load();
        view
    }

    fn it(&self) -> &Parts {
        self.imp().parts.get().expect("a view always has its parts")
    }

    fn connect(&self) {
        let it = self.it();
        for list in [it.grid.upcast_ref::<gtk::Widget>(), it.list.upcast_ref()] {
            self.mouse(list);
            drag::attach(self, list);
        }
        let open = |view: &Self, at: u32| {
            if let Some(entry) = view.it().selection.item(at).and_downcast::<Entry>() {
                let mut entries = view.selected();
                let clicked = desk().prefs().single_click && !entries.contains(&entry);
                if clicked || entries.is_empty() {
                    entries = vec![entry];
                }
                view.say(Say::Open(entries));
            }
        };
        it.grid.connect_activate(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, at| open(&view, at)
        ));
        it.list.connect_activate(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, at| open(&view, at)
        ));
        it.selection.connect_selection_changed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _, _| view.count()
        ));
        it.hidden.connect_items_changed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _, _, _| view.count()
        ));
        if let Some(sorter) = it.list.sorter().and_downcast::<gtk::ColumnViewSorter>() {
            sorter.connect_changed(glib::clone!(
                #[weak(rename_to = view)]
                self,
                move |sorter, _| view.header(sorter)
            ));
        }
        let weak = self.downgrade();
        it.grid_box.hadjustment().connect_page_size_notify(move |_| {
            let weak = weak.clone();
            glib::idle_add_local_once(move || weak.upgrade().iter().for_each(Self::widen));
        });
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |keys, key, _, _| if view.say(Say::Typed(keys.clone(), key)) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        ));
        self.add_controller(keys);
        let wheel = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
        );
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        wheel.connect_scroll(|wheel, _, step| {
            if !wheel.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                return glib::Propagation::Proceed;
            }
            zoom(if step < 0.0 { 1 } else { -1 });
            glib::Propagation::Stop
        });
        self.add_controller(wheel);
        let weak = self.downgrade();
        it.stage.on_shown(move |held| {
            if let Some(view) = weak.upgrade().filter(|view| held || view.it().layers.is_focus() || view.bereft()) {
                view.focus();
            }
        });
        let weak = self.downgrade();
        desk().hear(move |news| {
            weak.upgrade().is_some_and(|view| {
                view.hear(news);
                true
            })
        });
    }

    fn mouse(&self, list: &gtk::Widget) {
        let click = gtk::GestureClick::builder().button(0).build();
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |click, times, x, y| {
                let Some(list) = click.widget() else { return };
                let slot = Slot::at(&list, x, y);
                let held = click.current_event_state();
                match click.current_button() {
                    gdk::BUTTON_PRIMARY if slot.is_none() && !on_header(&list, x, y) => {
                        if !held.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK) {
                            view.it().selection.unselect_all();
                        }
                        list.grab_focus();
                    }
                    gdk::BUTTON_SECONDARY => {
                        click.set_state(gtk::EventSequenceState::Claimed);
                        view.point_at(slot.as_ref());
                        slot.iter().for_each(Slot::take_focus);
                        let spot = list.compute_point(&view, &gtk::graphene::Point::new(x as f32, y as f32));
                        menus::pop_up(&view, spot.map_or((x, y), |spot| (spot.x().into(), spot.y().into())));
                    }
                    gdk::BUTTON_MIDDLE if times == 1 => {
                        if let Some(entry) = slot.and_then(|slot| slot.entry()) {
                            view.say(Say::OpenAside(entry));
                        }
                    }
                    _ => {}
                }
            }
        ));
        list.add_controller(click);
        let first = gtk::GestureClick::builder()
            .button(gdk::BUTTON_PRIMARY)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        first.connect_pressed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |first, _, x, y| {
                let Some(list) = first.widget() else { return };
                let free = !Slot::holds(&list, x, y);
                view.it().grid.set_enable_rubberband(free);
                view.it().list.set_enable_rubberband(free);
            }
        ));
        self.add_controller(first);
        let press = gtk::GestureLongPress::builder().touch_only(true).build();
        press.connect_pressed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |press, x, y| {
                let Some(list) = press.widget() else { return };
                view.point_at(Slot::at(&list, x, y).as_ref());
                menus::pop_up(&view, (x, y));
            }
        ));
        list.add_controller(press);
    }

    pub fn point_at(&self, slot: Option<&Slot>) {
        let selection = &self.it().selection;
        match slot.and_then(Slot::position) {
            Some(at) if !selection.is_selected(at) => drop(selection.select_item(at, true)),
            Some(_) => {}
            None => drop(selection.unselect_all()),
        }
    }

    pub fn on_say(&self, tell: Option<Tell>) {
        self.it().say.replace(tell);
    }

    fn say(&self, what: Say) -> bool {
        let tell = self.it().say.borrow().clone();
        tell.is_some_and(|tell| tell(self, what))
    }

    fn hear(&self, news: News) {
        let it = self.it();
        match news {
            News::Prefs => self.refresh(),
            News::Cut => {
                if let Some(feed) = it.feed.borrow().as_ref() {
                    feed.each_shown(Entry::touch);
                }
            }
            News::Stars => {
                let feed = it.feed.borrow().clone();
                feed.iter().for_each(|feed| feed.each_shown(Entry::touch));
                if *it.place.borrow() == Place::Starred && it.search.borrow().is_none() {
                    self.load();
                }
            }
            _ => {}
        }
    }

    fn refresh(&self) {
        let it = self.it();
        let new = desk().prefs().clone();
        let old = it.seen.replace(new.clone());
        it.grid.set_single_click_activate(new.single_click);
        it.list.set_single_click_activate(new.single_click);
        if old.hidden != new.hidden {
            it.filter.changed(gtk::FilterChange::Different);
            self.settle();
        }
        if old.folders_first != new.folders_first {
            self.set_order(Order { folders_first: new.folders_first, ..it.order.get() }, false);
        }
        if old.thumbnails != new.thumbnails {
            self.reload();
        }
        if old.columns != new.columns {
            let view = self.downgrade();
            let fit = move || view.upgrade().iter().for_each(Self::fit);
            if new.grid { fit() } else { it.stage.swap(fit) }
        }
        let sizes = |prefs: &Prefs| (prefs.grid, if prefs.grid { prefs.grid_zoom } else { prefs.list_zoom });
        if sizes(&old) != sizes(&new) {
            let view = self.downgrade();
            it.stage.swap(move || {
                if let Some(view) = view.upgrade() {
                    let chosen: Vec<gio::File> = view.selected().iter().map(Entry::file).collect();
                    view.apply_zoom();
                    view.settle();
                    view.choose(&chosen);
                }
            });
        }
    }

    fn apply_zoom(&self) {
        let it = self.it();
        let prefs = it.seen.borrow().clone();
        if prefs.grid {
            it.list.set_model(None::<&gtk::MultiSelection>);
            let pixels = GRID_SIZES[prefs.grid_zoom];
            self.widen();
            let view = self.downgrade();
            it.grid.set_factory(Some(&slot::factory(move || lifted(&view, tiles::grid(pixels)))));
            it.grid.set_model(Some(&it.selection));
        } else {
            it.grid.set_model(None::<&gtk::MultiSelection>);
            let pixels = LIST_SIZES[prefs.list_zoom];
            if let Some(column) = it.list.columns().item(0).and_downcast::<gtk::ColumnViewColumn>() {
                let view = self.downgrade();
                column.set_factory(Some(&slot::factory(move || lifted(&view, tiles::name(pixels)))));
            }
            it.list.set_model(Some(&it.selection));
        }
    }

    pub fn place(&self) -> Place {
        self.it().place.borrow().clone()
    }

    pub fn searching(&self) -> Option<Search> {
        self.it().search.borrow().clone()
    }

    pub fn ways(&self) -> (bool, bool) {
        (!self.it().back.borrow().is_empty(), !self.it().forward.borrow().is_empty())
    }

    pub fn folder(&self) -> Option<gio::File> {
        self.place().file().cloned().filter(|_| self.searching().is_none())
    }

    pub fn trash(&self) -> bool {
        self.place() == Place::Trash
    }

    pub fn go(&self, place: Place) {
        let it = self.it();
        if place == *it.place.borrow() && it.search.borrow().is_none() {
            return;
        }
        let old = it.place.replace(place);
        it.back.borrow_mut().push(old);
        it.forward.borrow_mut().clear();
        self.arrived();
    }

    pub fn walk(&self, back: bool) {
        let it = self.it();
        let (from, to) = if back { (&it.back, &it.forward) } else { (&it.forward, &it.back) };
        let Some(place) = from.borrow_mut().pop() else { return };
        let old = it.place.replace(place);
        if let Some(file) = old.file() {
            self.want(std::slice::from_ref(file));
        }
        to.borrow_mut().push(old);
        self.arrived();
    }

    pub fn up(&self) {
        let place = self.place();
        if let Some(parent) = place.parent() {
            place.file().iter().for_each(|file| self.want(std::slice::from_ref(*file)));
            self.go(parent);
        }
    }

    fn arrived(&self) {
        self.it().search.take();
        self.load();
        self.say(Say::Moved);
    }

    pub fn reload(&self) {
        let chosen: Vec<gio::File> = self.selected().iter().map(Entry::file).collect();
        self.want(&chosen);
        self.load();
    }

    pub fn search(&self, search: Option<Search>) {
        if *self.it().search.borrow() != search {
            self.it().search.replace(search);
            self.load();
            self.say(Say::Moved);
        }
    }

    fn source(&self) -> Source {
        let it = self.it();
        let place = self.place();
        if let Some(search) = it.search.borrow().as_ref()
            && (search.everywhere || !search.query.words.trim().is_empty())
        {
            let home = gio::File::for_path(glib::home_dir());
            let root = place.file().filter(|_| !search.everywhere).cloned().unwrap_or(home);
            if search.query.words.trim().is_empty() {
                return Source::Files(vec![]);
            }
            return Source::Search { root, query: search.query.clone() };
        }
        match place {
            Place::Folder(file) => Source::Folder(file),
            Place::Trash => Source::Trash(desk().bin()),
            Place::Network => Source::Folder(gio::File::for_uri("network:///")),
            Place::Starred => {
                Source::Files(desk().stars.borrow().files().iter().map(|file| (file.clone(), 0)).collect())
            }
            Place::Recent => {
                let recent = gtk::RecentManager::default().items().into_iter();
                let recent = recent.map(|item| (gio::File::for_uri(&item.uri()), item.modified().to_unix()));
                Source::Files(recent.collect())
            }
        }
    }

    fn load(&self) {
        let it = self.it();
        it.trouble.take();
        let hidden = it.seen.borrow().hidden;
        let weak = self.downgrade();
        let feed = Feed::load(self.source(), hidden, self.usual(), move |feed, state| {
            if let Some(view) = weak.upgrade() {
                view.follow(feed, state);
            }
        });
        it.coming.replace(Some(feed.clone()));
        let (view, feed) = (self.downgrade(), Rc::downgrade(&feed));
        fade::after(SLOW, move || {
            let Some((view, feed)) = view.upgrade().zip(feed.upgrade()) else { return };
            let still = view.it().coming.borrow().as_ref().is_some_and(|coming| Rc::ptr_eq(coming, &feed));
            if still || (!feed.ready.get() && view.it().selection.n_items() == 0) {
                view.it().stage.show(&view.it().dots);
            }
        });
    }

    fn follow(&self, feed: &Rc<Feed>, state: State) {
        let it = self.it();
        let coming = it.coming.borrow().as_ref().is_some_and(|coming| Rc::ptr_eq(coming, feed));
        let current = it.feed.borrow().as_ref().is_some_and(|now| Rc::ptr_eq(now, feed));
        if !coming && !current {
            return;
        }
        match state {
            State::Failed(error) => {
                if error.matches(gio::IOErrorEnum::NotMounted) {
                    self.mount();
                } else {
                    it.trouble.replace(Some(error));
                }
            }
            State::Gone => return self.leave(),
            State::Leaving(entries) => {
                let chosen = self.selected();
                if !chosen.is_empty() && chosen.iter().all(|entry| entries.contains(entry)) {
                    it.next.set(Some(it.selection.selection().minimum()));
                }
                return;
            }
            State::Detailed => {
                if matches!(it.order.get().by, By::Size | By::Kind) {
                    it.sorter.changed(gtk::SorterChange::Different);
                }
                self.count();
                return;
            }
            State::Some | State::Ready => {}
        }
        if coming {
            if feed.ready.get() || feed.store.n_items() > 0 {
                it.coming.take();
                self.arrive(feed.clone());
            }
            return;
        }
        self.settle();
    }

    fn arrive(&self, feed: Rc<Feed>) {
        let it = self.it();
        let view = self.downgrade();
        let searching = it.search.borrow().is_some();
        let quiet = searching && it.selection.n_items() > 0 && feed.store.n_items() > 0;
        let change = move || {
            let Some(view) = view.upgrade() else { return };
            let it = view.it();
            let place = view.place();
            let stamped = matches!(place, Place::Trash | Place::Recent) && !searching;
            it.stamped.set(stamped);
            view.column(Column::Modified).set_title(Some(match place {
                Place::Trash if stamped => say!("Trashed On"),
                Place::Recent if stamped => say!("Last Used"),
                _ => say!("Modified"),
            }));
            view.fit();
            view.set_order(view.usual(), false);
            it.hidden.set_model(Some(&feed.store));
            it.feed.replace(Some(feed));
            for scrolled in [&it.grid_box, &it.list_box] {
                scrolled.vadjustment().set_value(0.0);
            }
            view.settle();
        };
        if quiet { change() } else { it.stage.swap(change) }
    }

    fn usual(&self) -> Order {
        let it = self.it();
        let prefs = it.seen.borrow().order();
        match (self.place(), it.search.borrow().as_ref()) {
            (_, Some(search)) if !search.query.words.is_empty() => Order { by: By::Rank, back: true, ..prefs },
            (Place::Trash | Place::Recent, _) => Order { by: By::Stamp, back: true, ..prefs },
            _ => prefs,
        }
    }

    fn leave(&self) {
        let mut place = self.place().parent();
        while let Some(now) = place {
            if now.file().is_some_and(|file| file.query_exists(gio::Cancellable::NONE)) {
                return self.go(now);
            }
            place = now.parent();
        }
    }

    fn mount(&self) {
        let Some(file) = self.place().file().cloned() else { return };
        let window = self.root().and_downcast::<gtk::Window>();
        let view = self.downgrade();
        glib::spawn_future_local(async move {
            let ask = gtk::MountOperation::new(window.as_ref());
            let done = file.mount_enclosing_volume_future(gio::MountMountFlags::NONE, Some(&ask)).await;
            let Some(view) = view.upgrade() else { return };
            match done {
                Ok(()) => view.load(),
                Err(error) => {
                    view.it().trouble.replace(Some(error));
                    view.settle();
                }
            }
        });
    }

    fn settle(&self) {
        let it = self.it();
        let Some(feed) = it.feed.borrow().clone() else { return };
        if it.selection.n_items() > 0 {
            if it.seen.borrow().grid {
                it.stage.show(&it.grid_box)
            } else {
                it.stage.show(&it.list_box)
            }
            self.pick();
        } else if feed.ready.get() && it.coming.borrow().is_none() {
            self.explain();
            it.stage.show(&it.empty);
        }
        self.count();
    }

    fn explain(&self) {
        let it = self.it();
        let place = self.place();
        let (icon, title, detail) = match (&place, it.search.borrow().as_ref(), it.trouble.borrow().as_ref()) {
            (_, Some(search), _) if search.everywhere && search.query.words.trim().is_empty() => (
                "system-search-symbolic",
                say!("Search Everywhere").into(),
                say!("Find files and folders in your home folder").into(),
            ),
            (_, Some(search), _) if search.everywhere => (
                "system-search-symbolic",
                say!("No Results Found").into(),
                say!("Nothing in your home folder matches").into(),
            ),
            (_, Some(_), _) => {
                let where_ = desk().title(&place);
                ("system-search-symbolic", say!("No Results Found").into(), say!("No matches in “{}”", where_))
            }
            (Place::Network, ..) => (
                "network-workgroup-symbolic",
                say!("No Known Connections").into(),
                say!("Press Ctrl+L and enter an address, for example smb://server/share").into(),
            ),
            (_, _, Some(error)) => {
                ("dialog-error-symbolic", say!("Unable to Open This Folder").to_owned(), error.message().to_owned())
            }
            (Place::Starred, ..) => ("starred-symbolic", say!("No Starred Files").into(), String::new()),
            (Place::Recent, ..) => ("document-open-recent-symbolic", say!("No Recent Files").into(), String::new()),
            (Place::Trash, ..) => ("user-trash-symbolic", say!("Trash is Empty").into(), String::new()),
            (Place::Folder(_), ..) => ("folder-symbolic", say!("Folder is Empty").into(), String::new()),
        };
        it.empty.set_icon_name(Some(icon));
        it.empty.set_title(&title);
        it.empty.set_description(Some(&glib::markup_escape_text(&detail)));
    }

    fn count(&self) {
        if self.it().counting.replace(true) {
            return;
        }
        let view = self.downgrade();
        glib::idle_add_local_once(move || {
            let Some(view) = view.upgrade() else { return };
            let it = view.it();
            it.counting.set(false);
            let mut tally = Tally::default();
            view.each_selected(|entry| tally.add(&entry.facts()));
            let words = tally.words();
            if !words.is_empty() {
                it.status.set_text(&words);
            }
            reveal(&it.status, !words.is_empty());
            view.say(Say::Picked);
        });
    }

    fn each_selected(&self, mut run: impl FnMut(&Entry)) {
        let selection = &self.it().selection;
        let chosen = selection.selection();
        if let Some((mut iter, first)) = gtk::BitsetIter::init_first(&chosen) {
            let mut at = Some(first);
            while let Some(now) = at {
                if let Some(entry) = selection.item(now).and_downcast::<Entry>() {
                    run(&entry);
                }
                at = iter.next();
            }
        }
    }

    pub fn selected(&self) -> Vec<Entry> {
        let mut entries = Vec::new();
        self.each_selected(|entry| entries.push(entry.clone()));
        entries
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.it()
            .selection
            .iter::<glib::Object>()
            .filter_map(Result::ok)
            .filter_map(|item| item.downcast().ok())
            .collect()
    }

    pub fn has_choice(&self) -> bool {
        !self.it().selection.selection().is_empty()
    }

    pub fn has_items(&self) -> bool {
        self.it().selection.n_items() > 0
    }

    pub fn select_all(&self) {
        self.it().selection.select_all();
    }

    pub fn unselect(&self) {
        self.it().selection.unselect_all();
    }

    pub fn invert(&self) {
        let selection = &self.it().selection;
        let all = gtk::Bitset::new_range(0, selection.n_items());
        let chosen = selection.selection();
        let others = all.copy();
        others.subtract(&chosen);
        selection.set_selection(&others, &all);
    }

    pub fn select_like(&self, pattern: &str) {
        let selection = &self.it().selection;
        let chosen = gtk::Bitset::new_empty();
        for (at, entry) in self.entries().iter().enumerate() {
            if like(pattern, &entry.facts().name) {
                chosen.add(at as u32);
            }
        }
        if !chosen.is_empty() {
            self.focus_on(chosen.minimum());
        }
        selection.set_selection(&chosen, &gtk::Bitset::new_range(0, selection.n_items()));
    }

    fn want(&self, files: &[gio::File]) {
        self.it().wanted.replace(files.iter().map(|file| file.uri().into()).collect());
    }

    pub fn choose(&self, files: &[gio::File]) {
        self.want(files);
        self.pick();
        let view = self.downgrade();
        fade::after(3000, move || {
            if let Some(view) = view.upgrade() {
                view.it().wanted.take();
            }
        });
    }

    fn pick(&self) {
        let it = self.it();
        let count = it.selection.n_items();
        if let Some(at) = it.next.take().filter(|_| count > 0 && it.selection.selection().is_empty()) {
            self.focus_on(at.min(count - 1));
        }
        let wanted = it.wanted.borrow().clone();
        let known = |uri: &String| it.feed.borrow().as_ref().is_some_and(|feed| feed.find(uri).is_some());
        if wanted.is_empty() || !wanted.iter().all(known) {
            return;
        }
        let entries = self.entries();
        let places = entries.iter().enumerate().filter(|(_, entry)| wanted.contains(&entry.uri()));
        let places: Vec<u32> = places.map(|(at, _)| at as u32).collect();
        let Some(first) = places.first() else { return };
        it.wanted.take();
        self.focus_on(*first);
        for at in places {
            it.selection.select_item(at, false);
        }
    }

    fn focus_on(&self, at: u32) {
        let it = self.it();
        let flags = gtk::ListScrollFlags::FOCUS | gtk::ListScrollFlags::SELECT;
        if it.seen.borrow().grid {
            it.grid.scroll_to(at, flags, None);
        } else {
            it.list.scroll_to(at, None, flags, None);
        }
    }

    pub fn focus(&self) {
        let it = self.it();
        let grid = it.seen.borrow().grid;
        let ready = it.selection.n_items() > 0 && it.coming.borrow().is_none();
        if !(ready && if grid { it.grid.grab_focus() } else { it.list.grab_focus() }) {
            it.layers.set_focusable(true);
            it.layers.grab_focus();
        } else {
            it.layers.set_focusable(false);
        }
    }

    pub fn lift(&self, on: bool) {
        let status = &self.it().status;
        if on { status.add_css_class("lifted") } else { status.remove_css_class("lifted") }
    }

    fn bereft(&self) -> bool {
        let focus = self.root().and_then(|root| root.focus());
        let toast = std::iter::successors(focus, |widget| widget.parent()).any(|widget| widget.css_name() == "toast");
        toast && self.is_mapped() && self.it().selection.n_items() == 0
    }

    pub fn focus_first(&self) {
        self.focus_on(0);
        self.focus();
    }

    pub fn order(&self) -> Order {
        self.it().order.get()
    }

    pub fn set_order(&self, order: Order, keep: bool) {
        let it = self.it();
        let new = it.order.replace(order) != order;
        if new && it.selection.n_items() > MANY {
            self.resort(order);
        }
        it.sorter.changed(gtk::SorterChange::Different);
        let column = match order.by {
            By::Name => it.list.columns().item(0).and_downcast::<gtk::ColumnViewColumn>(),
            By::Rank => None,
            By::Stamp => Some(self.column(Column::Modified).clone()),
            by => columns::ALL.iter().zip(&it.columns).find(|((.., own), _)| *own == Some(by)).map(|(_, c)| c.clone()),
        };
        it.syncing.set(true);
        it.list.sort_by_column(None, gtk::SortType::Ascending);
        it.list.sort_by_column(
            column.as_ref(),
            if order.back { gtk::SortType::Descending } else { gtk::SortType::Ascending },
        );
        it.syncing.set(false);
        if keep && !it.stamped.get() && it.search.borrow().is_none() {
            desk().change(|prefs| (prefs.by, prefs.back) = (order.by, order.back));
        }
        if new && keep {
            self.top();
        }
        self.say(Say::Picked);
    }

    fn top(&self) {
        let it = self.it();
        if it.selection.n_items() == 0 {
            return;
        }
        if it.seen.borrow().grid {
            it.grid.scroll_to(0, gtk::ListScrollFlags::NONE, None);
        } else {
            it.list.scroll_to(0, None, gtk::ListScrollFlags::NONE, None);
        }
    }

    fn resort(&self, order: Order) {
        let it = self.it();
        let Some(feed) = it.feed.borrow().clone() else { return };
        let chosen: Vec<gio::File> = self.selected().iter().map(Entry::file).collect();
        feed.sort(order);
        self.want(&chosen);
        self.pick();
    }

    fn widen(&self) {
        let it = self.it();
        let cell = tiles::width(GRID_SIZES[it.seen.borrow().grid_zoom]) + 2 * tiles::EDGE;
        let width = it.layers.width();
        if width == 0 {
            return;
        }
        let fit = width.unsigned_abs() / cell.unsigned_abs();
        let most = (fit / STEP + 1) * STEP;
        if it.grid.max_columns() != most {
            it.grid.set_max_columns(most);
        }
    }

    fn header(&self, sorter: &gtk::ColumnViewSorter) {
        let it = self.it();
        let Some(column) = sorter.primary_sort_column().filter(|_| !it.syncing.get()) else { return };
        let by = match columns::ALL.iter().zip(&it.columns).find(|(_, own)| **own == column) {
            Some(((Column::Modified, ..), _)) if it.stamped.get() => By::Stamp,
            Some(((.., by), _)) => by.unwrap_or(By::Name),
            None => By::Name,
        };
        let back = sorter.primary_sort_order() == gtk::SortType::Descending;
        self.set_order(Order { by, back, ..it.order.get() }, true);
    }

    pub fn set_narrow(&self, narrow: bool) {
        self.it().narrow.set(narrow);
        self.fit();
    }

    fn fit(&self) {
        let it = self.it();
        let shown = columns::fitting(&it.seen.borrow().columns, it.narrow.get(), self.trash());
        for ((column, ..), own) in columns::ALL.iter().zip(&it.columns) {
            own.set_visible(shown.contains(column));
        }
    }

    fn column(&self, wanted: Column) -> &gtk::ColumnViewColumn {
        &self.it().columns[wanted as usize]
    }

    pub fn spot(&self) -> (f64, f64) {
        let focus = self.root().and_then(|root| root.focus()).filter(|focus| focus.is_ancestor(self));
        let bounds =
            focus.filter(|_| !self.it().selection.selection().is_empty()).and_then(|focus| focus.compute_bounds(self));
        match bounds {
            Some(bounds) => {
                (f64::from(bounds.x() + bounds.width().min(80.0) / 2.0), f64::from(bounds.y() + bounds.height() / 2.0))
            }
            None => (f64::from(self.width()) / 2.0, f64::from(self.height()) / 3.0),
        }
    }

    pub fn slot_of(&self, entry: &Entry) -> Option<gtk::Widget> {
        let it = self.it();
        let list: &gtk::Widget = if it.seen.borrow().grid { it.grid.upcast_ref() } else { it.list.upcast_ref() };
        find_slot(list, entry)
    }

    pub fn bounds_of(&self, entry: &Entry) -> gdk::Rectangle {
        let bounds = self.slot_of(entry).and_then(|slot| slot.compute_bounds(self));
        let bounds = bounds.filter(|bounds| bounds.y() >= 0.0 && bounds.y() < self.height() as f32);
        match bounds {
            Some(b) => gdk::Rectangle::new(b.x() as i32, b.y() as i32, b.width().min(320.0) as i32, b.height() as i32),
            None => gdk::Rectangle::new(self.width() / 2, 40, 1, 1),
        }
    }
}

fn find_slot(widget: &gtk::Widget, entry: &Entry) -> Option<gtk::Widget> {
    let mut child = widget.first_child();
    while let Some(now) = child {
        if let Some(slot) = now.downcast_ref::<Slot>() {
            if slot.entry().as_ref() == Some(entry) && slot.is_mapped() {
                return Some(now);
            }
        } else if let Some(found) = find_slot(&now, entry) {
            return Some(found);
        }
        child = now.next_sibling();
    }
    None
}

fn on_header(list: &gtk::Widget, x: f64, y: f64) -> bool {
    let mut widget = list.pick(x, y, gtk::PickFlags::DEFAULT);
    while let Some(now) = widget {
        if now.css_name() == "header" {
            return true;
        }
        widget = now.parent().filter(|_| now != *list);
    }
    false
}

pub fn zoom(step: i32) {
    desk().change(|prefs| {
        let moved = |now: usize, sizes: usize| match step {
            0 => 1,
            step => (now as i32 + step).clamp(0, sizes as i32 - 1) as usize,
        };
        if prefs.grid {
            prefs.grid_zoom = moved(prefs.grid_zoom, GRID_SIZES.len());
        } else {
            prefs.list_zoom = moved(prefs.list_zoom, LIST_SIZES.len());
        }
    });
}

fn build(place: Place) -> Parts {
    let prefs = desk().prefs().clone();
    let order = Rc::new(Cell::new(prefs.order()));
    let stamped = Rc::new(Cell::new(false));
    let filter = gtk::CustomFilter::new(|item| {
        item.downcast_ref::<Entry>().is_some_and(|entry| !entry.facts().hidden || desk().prefs().hidden)
    });
    let hidden = gtk::FilterListModel::new(None::<gio::ListStore>, Some(filter.clone()));
    let by = order.clone();
    let sorter = gtk::CustomSorter::new(move |a, b| match (a.downcast_ref::<Entry>(), b.downcast_ref::<Entry>()) {
        (Some(a), Some(b)) => by.get().compare(&a.facts(), &b.facts()).into(),
        _ => gtk::Ordering::Equal,
    });
    let sorted = gtk::SortListModel::new(Some(hidden.clone()), Some(sorter.clone()));
    let selection = gtk::MultiSelection::new(Some(sorted));

    let grid = gtk::GridView::builder().max_columns(2 * STEP).min_columns(1).enable_rubberband(true);
    let grid = grid.single_click_activate(prefs.single_click).css_classes(["files"]).build();
    let list = gtk::ColumnView::builder().enable_rubberband(true).single_click_activate(prefs.single_click);
    let list = list.show_row_separators(false).css_classes(["files"]).build();
    let name = column(say!("Name"), &slot::factory(|| tiles::name(LIST_SIZES[1])), true);
    name.set_expand(true);
    list.append_column(&name);
    let columns = columns::ALL.map(|(kind, _, title, by)| {
        let clock = stamped.clone();
        let cells = slot::factory(move || tiles::fact(kind, clock.clone()));
        let column = column(if by.is_some() { say(title) } else { "" }, &cells, by.is_some());
        column.set_visible(prefs.columns.contains(&kind));
        list.append_column(&column);
        column
    });

    let (grid_box, list_box) = (scrolled(&grid), scrolled(&list));
    list_box.set_hscrollbar_policy(gtk::PolicyType::Automatic);
    let empty = adw::StatusPage::builder().vexpand(true).build();
    let dots = fade::dots();
    let stage = Stage::new();
    stage.add(&grid_box);
    stage.add(&list_box);
    stage.add(&empty);
    stage.add(&dots);
    let status = gtk::Label::builder().css_classes(["status"]).ellipsize(gtk::pango::EllipsizeMode::Middle);
    let status = status.halign(gtk::Align::End).valign(gtk::Align::End).can_target(false).build();
    fade::hide(&status);
    Parts {
        layers: gtk::Overlay::new(),
        place: RefCell::new(place),
        back: RefCell::default(),
        forward: RefCell::default(),
        search: RefCell::default(),
        feed: RefCell::default(),
        coming: RefCell::default(),
        trouble: RefCell::default(),
        hidden,
        filter,
        sorter,
        selection,
        order,
        stamped,
        grid,
        list,
        columns,
        grid_box,
        list_box,
        empty,
        dots,
        stage,
        status,
        wanted: RefCell::default(),
        next: Cell::default(),
        say: RefCell::default(),
        seen: RefCell::new(prefs),
        syncing: Cell::default(),
        counting: Cell::default(),
        narrow: Cell::default(),
    }
}
