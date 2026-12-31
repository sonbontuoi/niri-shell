use crate::{
    apply,
    columns::framed,
    fade::{self, Stage},
    places::{self, ROOMS, Room},
    search::{self, Found},
    store::Store,
};
use adw::prelude::*;
use gtk::{gio, glib};
use niri_shell_tongue::say;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};

pub const PAGE: &str = "page";
const SIZE: (i32, i32) = (1040, 720);
const RAIL: f64 = 210.0;
const GLOW: Duration = Duration::from_millis(1600);

struct Head {
    face: gtk::Widget,
    tabs: Option<adw::ToggleGroup>,
}

impl Head {
    fn new(room: &'static Room) -> Self {
        if let [place] = room.places {
            return Self { face: adw::WindowTitle::new(say(place.title), "").upcast(), tabs: None };
        }
        let tabs = adw::ToggleGroup::builder().halign(gtk::Align::Center).valign(gtk::Align::Center).build();
        tabs.set_can_shrink(false);
        for place in room.places {
            tabs.add(adw::Toggle::builder().name(place.id).label(say(place.title)).build());
        }
        Self { face: tabs.clone().upcast(), tabs: Some(tabs) }
    }
}

struct Frame {
    store: Rc<Store>,
    pages: Stage,
    built: RefCell<HashMap<usize, gtk::Widget>>,
    titles: Stage,
    heads: Vec<Head>,
    header: adw::HeaderBar,
    shelf: gtk::ScrolledWindow,
    rail: gtk::ListBox,
    content: adw::NavigationPage,
    split: adw::NavigationSplitView,
    now: Cell<Option<usize>>,
    narrow: Cell<bool>,
}

impl Frame {
    fn new(store: &Rc<Store>) -> Rc<Self> {
        let (pages, titles, header) = (Stage::keeping(), Stage::keeping(), adw::HeaderBar::new());
        titles.stack.set_hhomogeneous(false);
        header.set_title_widget(Some(&titles.stack));
        let shelf = gtk::ScrolledWindow::builder().vscrollbar_policy(gtk::PolicyType::Never).css_classes(["shelf"]);
        let shelf = shelf.hscrollbar_policy(gtk::PolicyType::External).visible(false).build();
        let view = adw::ToolbarView::builder().content(&pages.stack).build();
        view.add_top_bar(&header);
        view.add_top_bar(&shelf);
        let content = adw::NavigationPage::new(&view, say!("Settings"));
        let look = adw::NavigationSplitView::builder().content(&content);
        let frame = Rc::new(Self {
            store: store.clone(),
            pages,
            built: RefCell::default(),
            titles,
            heads: ROOMS.iter().map(Head::new).collect(),
            header,
            shelf,
            rail: rail(),
            content,
            split: look.min_sidebar_width(RAIL).max_sidebar_width(RAIL).build(),
            now: Cell::default(),
            narrow: Cell::default(),
        });
        for tabs in frame.heads.iter().filter_map(|head| head.tabs.as_ref()) {
            let shown = Rc::downgrade(&frame);
            tabs.connect_active_name_notify(move |tabs| {
                let at = tabs.active_name().and_then(|id| places::at(&id));
                if let Some((frame, at)) = shown.upgrade().zip(at) {
                    frame.show(at);
                }
            });
        }
        let shown = Rc::downgrade(&frame);
        frame.rail.connect_row_activated(move |_, row| {
            if let Some(frame) = shown.upgrade() {
                frame.enter(row.index() as usize);
            }
        });
        frame.split.set_sidebar(Some(&frame.sidebar()));
        frame
    }

    fn sidebar(self: &Rc<Self>) -> adw::NavigationPage {
        let field = gtk::SearchEntry::builder().placeholder_text(say!("Search")).hexpand(true).build();
        field.set_search_delay(60);
        let header = adw::HeaderBar::builder().title_widget(&field).build();
        let results = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).build();
        let (sides, nothing) = (Stage::keeping(), faint(say!("Nothing found")));
        let (rooms, answers) = (framed(&self.rail), framed(&results));
        sides.show(&rooms);
        let view = adw::ToolbarView::builder().content(&sides.stack).build();
        view.add_top_bar(&header);

        let found: Rc<RefCell<Vec<Found>>> = Rc::default();
        let (listed, list) = (found.clone(), results.clone());
        field.connect_search_changed(move |field| {
            let text = field.text();
            if text.trim().is_empty() {
                return sides.show(&rooms);
            }
            let now = search::find(&text);
            if now.is_empty() {
                return sides.show(&nothing);
            }
            if now != *listed.borrow() {
                list.remove_all();
                now.iter().for_each(|found| list.append(&answer(*found)));
                list.select_row(list.row_at_index(0).as_ref());
                listed.replace(now);
            }
            sides.show(&answers);
        });
        let frame = Rc::downgrade(self);
        let go = move |picked: Option<Found>| {
            if let Some((frame, picked)) = frame.upgrade().zip(picked) {
                frame.show(picked.place);
                frame.point_at(picked);
            }
        };
        let first = go.clone();
        field.connect_activate(move |field| first(search::find(&field.text()).first().copied()));
        field.connect_stop_search(|field| field.set_text(""));
        results.connect_row_activated(move |_, row| go(found.borrow().get(row.index() as usize).copied()));
        let page = adw::NavigationPage::new(&view, say!("Settings"));
        let keys = gtk::ShortcutController::new();
        keys.set_scope(gtk::ShortcutScope::Global);
        let act = gtk::CallbackAction::new(move |_, _| field.grab_focus().into());
        keys.add_shortcut(gtk::Shortcut::new(gtk::ShortcutTrigger::parse_string("<Control>f"), Some(act)));
        page.add_controller(keys);
        page
    }

    fn enter(self: &Rc<Self>, room: usize) {
        let last = self.heads[room].tabs.as_ref().and_then(adw::ToggleGroup::active_name);
        let first = || places::all().position(|(at, _)| at == room);
        if let Some(at) = last.and_then(|id| places::at(&id)).or_else(first) {
            self.show(at);
        }
    }

    fn show(self: &Rc<Self>, at: usize) {
        self.split.set_show_content(true);
        let Some((room, place)) = places::all().nth(at).filter(|_| self.now.get() != Some(at)) else { return };
        self.now.set(Some(at));
        let page = self.built.borrow().get(&at).cloned().unwrap_or_else(|| (place.build)(&self.store));
        self.built.borrow_mut().insert(at, page.clone());
        self.pages.show(&page);
        let head = &self.heads[room];
        self.titles.show(&head.face);
        if let Some(tabs) = &head.tabs {
            tabs.set_active_name(Some(place.id));
        }
        self.rail.select_row(self.rail.row_at_index(room as i32).as_ref());
        self.content.set_title(say(ROOMS[room].title));
        self.fit_tabs();
    }

    fn fold(&self, narrow: bool) {
        self.narrow.set(narrow);
        self.header.set_title_widget(None::<&gtk::Widget>);
        self.shelf.set_child(None::<&gtk::Widget>);
        if narrow {
            self.shelf.set_child(Some(&self.titles.stack));
        } else {
            self.header.set_title_widget(Some(&self.titles.stack));
        }
        self.fit_tabs();
    }

    fn fit_tabs(&self) {
        let room = self.now.get().and_then(|at| places::all().nth(at)).map(|(room, _)| room);
        let tabs = room.and_then(|room| self.heads[room].tabs.clone()).filter(|_| self.narrow.get());
        self.shelf.set_visible(tabs.is_some());
        let Some(tabs) = tabs else { return };
        glib::timeout_add_local_once(fade::SWITCH, move || {
            let mut children = std::iter::successors(tabs.first_child(), gtk::Widget::next_sibling);
            if let Some(chosen) = children.find(|child| child.state_flags().contains(gtk::StateFlags::CHECKED)) {
                bring_into_view(&chosen);
            }
        });
    }

    #[cfg(debug_assertions)]
    fn lost(&self) -> Vec<String> {
        let shown = self.now.get().and_then(|at| places::all().nth(at).zip(self.built.borrow().get(&at).cloned()));
        let Some(((_, place), page)) = shown else { return Vec::new() };
        let titles = place.holds.iter().map(|title| say(title));
        titles.filter(|title| holder(&page, title).is_none()).map(String::from).collect()
    }

    fn point_at(&self, found: Found) {
        let Some(page) = self.built.borrow().get(&found.place).cloned() else { return };
        glib::timeout_add_local_once(fade::SWITCH, move || {
            let Some(row) = holder(&page, say(found.text)) else { return };
            bring_into_view(&row);
            row.add_css_class("found");
            glib::timeout_add_local_once(GLOW, move || row.remove_css_class("found"));
        });
    }
}

fn bring_into_view(widget: &gtk::Widget) {
    let mut above = widget.ancestor(gtk::Viewport::static_type());
    while let Some(room) = above {
        if let Some(room) = room.downcast_ref::<gtk::Viewport>() {
            room.scroll_to(widget, None);
        }
        above = room.parent().and_then(|parent| parent.ancestor(gtk::Viewport::static_type()));
    }
}

fn holder(under: &gtk::Widget, title: &str) -> Option<gtk::Widget> {
    let row = under.downcast_ref::<adw::PreferencesRow>().map(|row| row.title());
    let block = || under.downcast_ref::<adw::PreferencesGroup>().map(|block| block.title());
    let face = || under.downcast_ref::<adw::ButtonContent>().map(|face| face.label());
    if row.or_else(block).or_else(face).is_some_and(|name| name == title) {
        return Some(under.clone());
    }
    std::iter::successors(under.first_child(), gtk::Widget::next_sibling).find_map(|child| holder(&child, title))
}

fn rail() -> gtk::ListBox {
    let list = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).build();
    for room in &ROOMS {
        let line = gtk::Box::builder().spacing(12).margin_top(10).margin_bottom(10).build();
        line.append(&gtk::Image::from_icon_name(room.icon));
        line.append(&gtk::Label::new(Some(say(room.title))));
        list.append(&gtk::ListBoxRow::builder().child(&line).build());
    }
    list
}

fn faint(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).css_classes(["dim-label"]).margin_top(24).valign(gtk::Align::Start).build()
}

fn answer(found: Found) -> gtk::ListBoxRow {
    let words = gtk::Box::builder().orientation(gtk::Orientation::Vertical).margin_top(7).margin_bottom(7).build();
    let label = |text: &str| gtk::Label::builder().label(text).xalign(0.0).wrap(true).build();
    words.append(&label(say(found.text)));
    if let Some((room, place)) = places::all().nth(found.place) {
        let (room, page) = (say(ROOMS[room].title), say(place.title));
        let way = label(&if room == page { room.to_owned() } else { format!("{room} › {page}") });
        way.set_css_classes(&["dim-label", "caption"]);
        words.append(&way);
    }
    gtk::ListBoxRow::builder().child(&words).build()
}

pub fn open(app: &adw::Application, first: &str) -> Rc<Store> {
    niri_shell_look::dress(include_str!("style.css"));
    let toasts = adw::ToastOverlay::new();
    let outer = adw::ToolbarView::builder().content(&toasts).bottom_bar_style(adw::ToolbarStyle::Raised);
    let outer = outer.reveal_bottom_bars(false).build();
    let store = Store::open(&outer, &toasts);
    outer.add_bottom_bar(&apply::bar(&store));
    let frame = Frame::new(&store);
    frame.show(places::at(first).unwrap_or(0));
    toasts.set_child(Some(&frame.split));

    let goto = gio::SimpleAction::new(PAGE, Some(glib::VariantTy::STRING));
    let shown = frame.clone();
    goto.connect_activate(move |_, name| {
        if let Some(at) = name.and_then(|name| name.str()).and_then(places::at) {
            shown.show(at);
        }
    });
    app.add_action(&goto);

    let window = niri_shell_look::Window::new(app, say!("Settings"), SIZE);
    window.set_size_request(360, 320);
    window.set_content(Some(&outer));
    if let Ok(narrow) = adw::BreakpointCondition::parse("max-width: 640sp") {
        let breakpoint = adw::Breakpoint::new(narrow);
        breakpoint.add_setter(&frame.split, "collapsed", Some(&true.to_value()));
        let folded = frame.clone();
        breakpoint.connect_apply(move |_| folded.fold(true));
        let unfolded = frame.clone();
        breakpoint.connect_unapply(move |_| unfolded.fold(false));
        window.add_breakpoint(breakpoint);
    }
    guard(&window, &store);
    window.present();
    #[cfg(feature = "nhip")]
    crate::pace::walk(app);
    #[cfg(debug_assertions)]
    crate::map::when_asked(&window, move || frame.lost());
    store
}

fn guard(window: &niri_shell_look::Window, store: &Rc<Store>) {
    let behind = store.clone();
    window.connect_is_active_notify(move |window| {
        if window.is_active() {
            let store = behind.clone();
            glib::spawn_future_local(async move { store.catch_up().await });
        }
    });
    let store = store.clone();
    window.connect_close_request(move |window| {
        if !store.changed() && !store.busy.get() {
            let _ = store.settle();
            return glib::Propagation::Proceed;
        }
        let (store, window) = (store.clone(), window.clone());
        glib::spawn_future_local(async move {
            if apply::may_close(&store, window.upcast_ref()).await {
                let _ = store.settle();
                window.destroy();
            }
        });
        glib::Propagation::Stop
    });
}
