use super::{
    acts,
    desk::{News, desk},
    drawn::{FIND_HERE, drawn},
    entry::Entry,
    fade::reveal,
    finder::Finder,
    menus,
    pathbar::{Address, Pathbar},
    sidebar::{self, How, Sidebar},
    view::{Say, View},
};
use crate::core::place::Place;
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use niri_shell_tongue::say;
use std::{
    cell::Cell,
    rc::{Rc, Weak},
};

const PATH: &str = "path";
const ADDRESS: &str = "address";
const SEARCH: &str = "search";

pub struct Win {
    pub window: adw::ApplicationWindow,
    pub tabs: adw::TabView,
    pub split: adw::OverlaySplitView,
    pub overview: adw::TabOverview,
    toasts: adw::ToastOverlay,
    title: gtk::Stack,
    path: Pathbar,
    address: Address,
    finder: Rc<Finder>,
    sidebar: Rc<Sidebar>,
    banner: adw::Banner,
    nav: gtk::Box,
    here: gtk::ToggleButton,
    everywhere: gtk::ToggleButton,
    looks: [adw::SplitButton; 2],
    narrow: Cell<bool>,
    showing: Cell<bool>,
}

fn icon(name: &str, tip: &str, action: &str) -> gtk::Button {
    gtk::Button::builder().icon_name(name).tooltip_text(tip).action_name(action).css_classes(["flat"]).build()
}

fn ways() -> gtk::Box {
    let both = gtk::Box::builder().spacing(3).build();
    both.append(&icon("go-previous-symbolic", say!("Back"), "win.back"));
    both.append(&icon("go-next-symbolic", say!("Forward"), "win.forward"));
    both
}

fn sizes() -> gtk::Box {
    let row = gtk::Box::builder().css_classes(["zoom"]).build();
    row.append(&gtk::Label::builder().label(say!("Icon Size")).xalign(0.0).hexpand(true).build());
    for (name, tip, action) in
        [("zoom-out-symbolic", say!("Zoom Out"), "win.zoom-out"), ("zoom-in-symbolic", say!("Zoom In"), "win.zoom-in")]
    {
        let button = icon(name, tip, action);
        button.add_css_class("circular");
        row.append(&button);
    }
    row
}

fn look() -> adw::SplitButton {
    let menu = gio::Menu::new();
    let size = gio::Menu::new();
    let custom = gio::MenuItem::new(None, None);
    custom.set_attribute_value("custom", Some(&"zoom".to_variant()));
    size.append_item(&custom);
    menu.append_section(None, &size);
    let sort = gio::Menu::new();
    let ways = [
        ("A-Z", "name"),
        ("Z-A", "name-back"),
        (say!("Last Modified"), "newest"),
        (say!("First Modified"), "oldest"),
        (say!("Size"), "largest"),
        (say!("Type"), "type"),
    ];
    for (label, word) in ways {
        sort.append(Some(label), Some(&format!("win.sort::{word}")));
    }
    menu.append_section(Some(say!("Sort")), &sort);
    let hidden = gio::Menu::new();
    hidden.append(Some(say!("Show Hidden Files")), Some("win.hidden"));
    let columns = gio::MenuItem::new(Some(say!("Visible Columns…")), Some("win.columns"));
    columns.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    hidden.append_item(&columns);
    menu.append_section(None, &hidden);
    let popover = gtk::PopoverMenu::from_model(Some(&menu));
    popover.add_child(&sizes(), "zoom");
    let button = adw::SplitButton::builder().popover(&popover).action_name("win.toggle-look");
    button.dropdown_tooltip(say!("View Options")).css_classes(["flat"]).build()
}

fn main_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let sections: [&[(&str, &str)]; 3] = [
        &[
            (say!("New Window"), "app.new-window"),
            (say!("New Tab"), "win.new-tab"),
            (say!("Show All Tabs"), "win.overview"),
        ],
        &[(say!("Undo"), "win.undo"), (say!("Redo"), "win.redo")],
        &[
            (say!("Preferences"), "win.preferences"),
            (say!("Keyboard Shortcuts"), "win.shortcuts"),
            (say!("About Files"), "win.about"),
        ],
    ];
    for items in sections {
        let section = gio::Menu::new();
        items.iter().for_each(|(label, action)| section.append(Some(label), Some(action)));
        menu.append_section(None, &section);
    }
    menu
}

impl Win {
    pub fn open(folder: &gio::File, select: &[gio::File]) {
        Self::open_place(Place::Folder(folder.clone()), select);
    }

    pub fn open_place(place: Place, select: &[gio::File]) {
        let win = Self::new();
        win.add_tab(place, select, true);
        win.window.present();
        if let Some(view) = win.view() {
            view.focus();
        }
    }

    pub fn new() -> Rc<Self> {
        let desk = desk();
        let prefs = desk.prefs().clone();
        let window = niri_shell_look::Window::new(&desk.app, crate::NAME, (prefs.width, prefs.height));
        let window: adw::ApplicationWindow = window.upcast();
        window.set_size_request(360, 294);
        window.set_maximized(prefs.maximized);
        let tabs = adw::TabView::new();
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&tabs));
        let title = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).transition_duration(160);
        let title = title.hexpand(true).valign(gtk::Align::Center).build();
        let banner = adw::Banner::builder().button_label(say!("Empty Trash…")).build();
        banner.connect_button_clicked(|_| acts::empty_trash());
        let (split, overview) = (
            adw::OverlaySplitView::builder()
                .min_sidebar_width(170.0)
                .max_sidebar_width(240.0)
                .sidebar_width_fraction(0.2)
                .build(),
            adw::TabOverview::new(),
        );

        let win = Rc::new_cyclic(|own: &Weak<Self>| {
            let (go, ask) = (own.clone(), own.clone());
            let path = Pathbar::new(
                Rc::new(move |place, aside| {
                    if let Some(win) = go.upgrade() {
                        if aside { win.add_tab(place, &[], false) } else { win.go(place) }
                    }
                }),
                Rc::new(move || ask.upgrade().iter().for_each(|win| win.type_address(None))),
            );
            let (base, go, close, left) = (own.clone(), own.clone(), own.clone(), own.clone());
            let address = Address::new(
                move || {
                    let folder =
                        base.upgrade().and_then(|win| win.view()).and_then(|view| view.place().file().cloned());
                    folder.unwrap_or_else(|| gio::File::for_path(glib::home_dir()))
                },
                move |place| go.upgrade().iter().for_each(|win| win.enter(place.clone())),
                move || close.upgrade().iter().for_each(|win| win.show_path()),
                move || left.upgrade().iter().filter(|win| win.window.is_active()).for_each(|win| win.update()),
            );
            let tell = own.clone();
            let finder = Finder::new(move |search| {
                if let Some(view) = tell.upgrade().and_then(|win| win.view()).filter(|view| view.searching().is_some())
                {
                    view.search(Some(search));
                }
            });
            let go = own.clone();
            let sidebar = Sidebar::new(move |place, how| {
                let Some(win) = go.upgrade() else { return };
                match how {
                    How::Here => win.go(place),
                    How::Tab => win.add_tab(place, &[], true),
                    How::Window => Self::open_place(place, &[]),
                }
                if win.split.is_collapsed() {
                    win.split.set_show_sidebar(false);
                }
            });
            let here =
                gtk::ToggleButton::builder().child(&drawn(FIND_HERE)).tooltip_text(say!("Search Current Folder"));
            let everywhere = gtk::ToggleButton::builder()
                .icon_name("system-search-symbolic")
                .tooltip_text(say!("Search Everywhere"));
            Self {
                window,
                tabs,
                split,
                overview,
                toasts,
                title,
                path,
                address,
                finder,
                sidebar,
                banner,
                nav: ways(),
                here: here.css_classes(["flat"]).build(),
                everywhere: everywhere.css_classes(["flat"]).build(),
                looks: [look(), look()],
                narrow: Cell::default(),
                showing: Cell::default(),
            }
        });
        win.lay_out();
        win.wire();
        acts::install(&win);
        desk.windows.borrow_mut().push(win.clone());
        win
    }

    fn lay_out(&self) {
        self.title.add_named(&self.path.root, Some(PATH));
        self.title.add_named(&self.address.root, Some(ADDRESS));
        self.title.add_named(&self.finder.root, Some(SEARCH));

        let side_header = adw::HeaderBar::builder().title_widget(&adw::WindowTitle::new(crate::NAME, "")).build();
        side_header.pack_start(&self.everywhere);
        let menu = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .primary(false)
            .tooltip_text(say!("Main Menu"))
            .build();
        menu.set_menu_model(Some(&main_menu()));
        side_header.pack_end(&menu);
        let side = adw::ToolbarView::new();
        side.add_top_bar(&side_header);
        side.set_content(Some(&self.sidebar.root));
        side.add_bottom_bar(&sidebar::jobs_bar());
        self.split.set_sidebar(Some(&side));

        let bar = gtk::Box::builder().css_classes(["toolbar", "bar"]).build();
        let start = gtk::WindowControls::new(gtk::PackType::Start);
        self.split.bind_property("collapsed", &start, "visible").sync_create().build();
        let show = gtk::Button::builder()
            .icon_name("sidebar-show-symbolic")
            .tooltip_text(say!("Show Sidebar"))
            .action_name("win.sidebar");
        let show = show.css_classes(["flat"]).build();
        self.split.bind_property("collapsed", &show, "visible").sync_create().build();
        bar.append(&start);
        bar.append(&show);
        bar.append(&self.nav);
        bar.append(&self.title);
        bar.append(&self.here);
        bar.append(&self.looks[0]);
        bar.append(&gtk::WindowControls::new(gtk::PackType::End));
        let header = gtk::WindowHandle::builder().child(&bar).build();

        let strip = adw::TabBar::builder().view(&self.tabs).autohide(true).build();
        let bottom = gtk::Box::builder().css_classes(["toolbar"]).build();
        bottom.append(&ways());
        bottom.append(&gtk::Box::builder().hexpand(true).build());
        bottom.append(&adw::TabButton::builder().view(&self.tabs).action_name("win.overview").build());
        bottom.append(&self.looks[1]);
        let body = adw::ToolbarView::builder().css_classes(["pane"]).build();
        body.add_top_bar(&header);
        body.add_top_bar(&strip);
        body.add_top_bar(&self.banner);
        body.set_content(Some(&self.toasts));
        body.add_bottom_bar(&bottom);
        body.set_reveal_bottom_bars(false);
        self.overview.set_view(Some(&self.tabs));
        self.overview.set_child(Some(&body));
        self.overview.set_enable_new_tab(true);
        self.split.set_content(Some(&self.overview));
        self.window.set_content(Some(&self.split));

        let point = |width: u32| {
            adw::BreakpointCondition::parse(&format!("max-width: {width}sp")).ok().map(adw::Breakpoint::new)
        };
        for (width, small) in [(682, false), (500, true)] {
            let Some(point) = point(width) else { continue };
            point.add_setter(&self.split, "collapsed", Some(&true.to_value()));
            if small {
                point.add_setter(&body, "reveal-bottom-bars", Some(&true.to_value()));
                point.add_setter(&self.nav, "visible", Some(&false.to_value()));
                point.add_setter(&self.looks[0], "visible", Some(&false.to_value()));
                point.add_setter(&strip, "visible", Some(&false.to_value()));
                let narrow = |on: bool| {
                    let window = self.window.downgrade();
                    move |_: &adw::Breakpoint| {
                        if let Some(win) = window.upgrade().and_then(|window| desk().find(&window)) {
                            win.set_narrow(on);
                        }
                    }
                };
                point.connect_apply(narrow(true));
                point.connect_unapply(narrow(false));
            }
            self.window.add_breakpoint(point);
        }
    }

    fn set_narrow(&self, narrow: bool) {
        self.narrow.set(narrow);
        self.views().iter().for_each(|view| view.set_narrow(narrow));
    }

    fn wire(self: &Rc<Self>) {
        let own = Rc::downgrade(self);
        self.tabs.connect_selected_page_notify(move |_| own.upgrade().iter().for_each(|win| win.update()));
        let own = Rc::downgrade(self);
        self.tabs.connect_page_attached(move |_, page, _| {
            let (Some(win), Some(view)) = (own.upgrade(), page.child().downcast::<View>().ok()) else { return };
            view.set_narrow(win.narrow.get());
            let own = own.clone();
            view.on_say(Some(Rc::new(move |view, say| own.upgrade().is_some_and(|win| win.hear(view, say)))));
        });
        let own = Rc::downgrade(self);
        self.tabs.connect_close_page(|_, page| {
            if let Ok(view) = page.child().downcast::<View>() {
                desk().closed.borrow_mut().push(view.place());
            }
            glib::Propagation::Proceed
        });
        self.tabs.connect_page_detached(move |tabs, _, _| {
            if tabs.n_pages() == 0
                && let Some(win) = own.upgrade()
            {
                win.window.close();
            }
        });
        self.tabs.connect_create_window(|_| {
            let win = Self::new();
            win.window.present();
            Some(win.tabs.clone())
        });
        let own = Rc::downgrade(self);
        self.overview.connect_create_tab(move |overview| {
            if let Some(win) = own.upgrade() {
                win.add_tab(Place::home(), &[], true);
            }
            overview.view().and_then(|tabs| tabs.selected_page()).expect("a tab was just added, so one is selected")
        });
        let own = Rc::downgrade(self);
        self.split.connect_collapsed_notify(move |_| {
            if let Some(win) = own.upgrade().filter(|win| win.title.visible_child_name().as_deref() == Some(PATH)) {
                win.view().iter().for_each(View::focus);
            }
        });
        for (button, wide) in [(&self.here, false), (&self.everywhere, true)] {
            let own = Rc::downgrade(self);
            button.connect_toggled(move |button| {
                let Some(win) = own.upgrade().filter(|win| !win.showing.get()) else { return };
                if button.is_active() { win.find(wide) } else { win.show_path() }
            });
        }
        let own = Rc::downgrade(self);
        self.path.menu.set_create_popup_func(move |button| {
            if let Some(view) = own.upgrade().and_then(|win| win.view()) {
                button.set_menu_model(Some(&menus::background(&view, true)));
            }
        });
        let keys = gtk::EventControllerKey::new();
        let own = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(win) = own.upgrade() else { return glib::Propagation::Proceed };
            match key {
                gdk::Key::Escape => win.show_path(),
                gdk::Key::Down | gdk::Key::Return | gdk::Key::KP_Enter => {
                    let Some(view) = win.view().filter(View::has_items) else { return glib::Propagation::Proceed };
                    win.finder.stop();
                    view.focus_first();
                    if key != gdk::Key::Down {
                        win.hear(&view, Say::Open(view.selected()));
                    }
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        self.finder.text.add_controller(keys);
        let own = Rc::downgrade(self);
        desk().hear(move |news| {
            let Some(win) = own.upgrade() else { return false };
            if matches!(news, News::Prefs | News::History | News::Cut) {
                win.dress();
                acts::refresh(&win);
            }
            true
        });
        let own = Rc::downgrade(self);
        self.window.clipboard().connect_changed(move |_| own.upgrade().iter().for_each(|win| acts::refresh(win)));
        let own = Rc::downgrade(self);
        self.window.connect_close_request(move |window| {
            let Some(win) = own.upgrade() else { return glib::Propagation::Proceed };
            let (width, height) = window.default_size();
            desk().change(|prefs| {
                prefs.maximized = window.is_maximized();
                if !prefs.maximized && width > 0 {
                    (prefs.width, prefs.height) = (width, height);
                }
            });
            desk().save_prefs();
            desk().windows.borrow_mut().retain(|kept| !Rc::ptr_eq(kept, &win));
            glib::Propagation::Proceed
        });
        let sides = gtk::GestureClick::builder().button(0).propagation_phase(gtk::PropagationPhase::Capture).build();
        let own = Rc::downgrade(self);
        sides.connect_pressed(move |click, _, _, _| {
            let back = match click.current_button() {
                8 => true,
                9 => false,
                _ => return,
            };
            if let Some(view) = own.upgrade().and_then(|win| win.view()) {
                view.walk(back);
                click.set_state(gtk::EventSequenceState::Claimed);
            }
        });
        self.window.add_controller(sides);
        self.dress();
    }

    fn dress(&self) {
        let grid = desk().prefs().grid;
        let (name, tip) =
            if grid { ("view-list-symbolic", say!("List View")) } else { ("view-grid-symbolic", say!("Grid View")) };
        for look in &self.looks {
            look.set_icon_name(name);
            look.set_tooltip_text(Some(tip));
        }
    }

    pub fn views(&self) -> Vec<View> {
        (0..self.tabs.n_pages()).filter_map(|at| self.tabs.nth_page(at).child().downcast().ok()).collect()
    }

    pub fn view(&self) -> Option<View> {
        self.tabs.selected_page().and_then(|page| page.child().downcast().ok())
    }

    pub fn add_tab(&self, place: Place, select: &[gio::File], switch: bool) {
        let title = desk().title(&place);
        let view = View::new(place, select);
        let page = match self.tabs.selected_page() {
            Some(now) => self.tabs.add_page(&view, Some(&now)),
            None => self.tabs.append(&view),
        };
        page.set_title(&title);
        if switch {
            self.tabs.set_selected_page(&page);
            view.focus();
        }
    }

    pub fn go(&self, place: Place) {
        self.finder.stop();
        if let Some(view) = self.view() {
            if view.searching().is_some() && view.place() == place {
                view.search(None);
            }
            view.go(place);
            view.focus();
        }
        self.update();
    }

    fn enter(&self, place: Place) {
        let file = place.file().cloned();
        let plain = file.as_ref().filter(|file| {
            file.query_file_type(gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE) == gio::FileType::Regular
        });
        match plain.and_then(|file| file.parent()) {
            Some(parent) => {
                self.go(Place::Folder(parent));
                self.view().iter().zip(&file).for_each(|(view, file)| view.choose(std::slice::from_ref(file)));
            }
            None => self.go(place),
        }
        self.show_path();
    }

    fn hear(self: &Rc<Self>, view: &View, say: Say) -> bool {
        let front = self.view().as_ref() == Some(view);
        match say {
            Say::Moved => {
                let page = self.tabs.page(view);
                page.set_title(&desk().title(&view.place()));
                if front {
                    self.update();
                }
            }
            Say::Picked if front => acts::refresh(self),
            Say::Picked => {}
            Say::Open(entries) => acts::open(self, view, &entries),
            Say::OpenAside(entry) => {
                if entry.facts().folder {
                    self.add_tab(Place::Folder(entry.file()), &[], false);
                }
            }
            Say::Typed(keys, key) => return self.typed(&keys, key),
        }
        true
    }

    fn typed(&self, keys: &gtk::EventControllerKey, key: gdk::Key) -> bool {
        let held = keys.current_event_state();
        let odd = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK;
        if held.intersects(odd) {
            return false;
        }
        match key.to_unicode() {
            Some(first @ ('/' | '~')) => self.type_address(Some(&first.to_string())),
            Some(letter) if !letter.is_control() && !letter.is_whitespace() => {
                self.find(self.view().is_some_and(|view| view.place().file().is_none()));
                if !keys.forward(&self.finder.text) {
                    self.finder.text.set_text(&letter.to_string());
                    self.finder.text.set_position(-1);
                }
            }
            _ => return false,
        }
        true
    }

    pub fn type_address(&self, start: Option<&str>) {
        self.finder.stop();
        let Some(view) = self.view() else { return };
        view.search(None);
        self.title.set_visible_child_name(ADDRESS);
        let entry = &self.address.entry;
        entry.grab_focus();
        match start {
            Some(start) => {
                entry.set_text(start);
                entry.set_position(-1);
            }
            None => {
                entry.set_text(&view.place().address());
                entry.select_region(0, -1);
            }
        }
    }

    pub fn find(&self, everywhere: bool) {
        let Some(view) = self.view() else { return };
        let mut search = view.searching().unwrap_or_default();
        search.everywhere = everywhere;
        self.finder.show(&search);
        view.search(Some(self.finder.search()));
        self.update();
        self.finder.text.grab_focus_without_selecting();
    }

    pub fn show_path(&self) {
        self.finder.stop();
        if let Some(view) = self.view() {
            view.search(None);
            view.focus();
        }
        self.title.set_visible_child_name(PATH);
        self.update();
    }

    pub fn update(&self) {
        let Some(view) = self.view() else { return };
        let place = view.place();
        let search = view.searching();
        self.showing.set(true);
        self.path.show(&place);
        self.window.set_title(Some(&desk().title(&place)));
        match &search {
            Some(search) => {
                self.finder.show(search);
                self.title.set_visible_child_name(SEARCH);
            }
            None if self.title.visible_child_name().as_deref() == Some(SEARCH)
                || !self.address.entry.has_focus_within() =>
            {
                self.title.set_visible_child_name(PATH);
            }
            None => {}
        }
        let wide = search.as_ref().is_some_and(|search| search.everywhere);
        self.here.set_active(search.is_some() && !wide);
        self.everywhere.set_active(wide);
        reveal(&self.here, !wide);
        self.sidebar.show(Some((!wide).then_some(place)));
        self.banner.set_revealed(view.trash() && search.is_none() && view.has_items());
        self.showing.set(false);
        acts::refresh(self);
    }

    pub fn show_banner(&self) {
        let on = self.view().is_some_and(|view| view.trash() && view.searching().is_none() && view.has_items());
        self.banner.set_revealed(on);
    }

    pub fn open_menu(&self) {
        self.path.menu.popup();
    }

    pub fn toast_undo(&self, words: &str) {
        let toast = adw::Toast::builder()
            .title(glib::markup_escape_text(words))
            .button_label(say!("Undo"))
            .action_name("win.undo")
            .build();
        let views: Vec<_> = self.views().iter().map(View::downgrade).collect();
        toast.connect_dismissed(move |_| {
            views.iter().filter_map(glib::WeakRef::upgrade).for_each(|view| view.lift(false))
        });
        self.toasts.dismiss_all();
        self.toasts.add_toast(toast);
        self.views().iter().for_each(|view| view.lift(true));
    }

    pub fn drop_toasts(&self) {
        self.toasts.dismiss_all();
    }
}

trait Within {
    fn has_focus_within(&self) -> bool;
}

impl Within for gtk::Entry {
    fn has_focus_within(&self) -> bool {
        self.root().and_then(|root| root.focus()).is_some_and(|focus| focus.is_ancestor(self))
    }
}

pub fn first_folder(entries: &[Entry]) -> Option<gio::File> {
    entries.first().filter(|entry| entry.facts().folder).map(Entry::file)
}
