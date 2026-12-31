use super::{
    desk::{News, desk},
    drag,
    drawn::{NETWORK, drawn},
    fade, forms, jobs, menus, questions,
};
use crate::core::place::Place;
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use niri_shell_tongue::say;
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

#[derive(Clone)]
enum What {
    Known(Place),
    Mark(gio::File),
    Mount(gio::Mount),
    Volume(gio::Volume),
}

#[derive(Clone)]
struct Item {
    key: String,
    title: String,
    icon: gio::Icon,
    section: u32,
    what: What,
}

pub enum How {
    Here,
    Tab,
    Window,
}

pub struct Sidebar {
    pub root: adw::Bin,
    list: gtk::ListBox,
    items: Rc<RefCell<Vec<(Item, gtk::ListBoxRow)>>>,
    now: RefCell<Option<Place>>,
    go: Box<dyn Fn(Place, How)>,
}

fn themed(name: &str) -> gio::Icon {
    gio::ThemedIcon::new(name).upcast()
}

fn face(file: &gio::File) -> &'static str {
    use glib::UserDirectory as Dir;
    let kinds = [
        (Dir::Documents, "folder-documents-symbolic"),
        (Dir::Downloads, "folder-download-symbolic"),
        (Dir::Music, "folder-music-symbolic"),
        (Dir::Pictures, "folder-pictures-symbolic"),
        (Dir::Videos, "folder-videos-symbolic"),
        (Dir::Templates, "folder-templates-symbolic"),
        (Dir::PublicShare, "folder-publicshare-symbolic"),
        (Dir::Desktop, "user-desktop-symbolic"),
    ];
    let path = file.path();
    let own = |(dir, _): &&(Dir, &str)| {
        path.is_some() && glib::user_special_dir(*dir) == path && path != Some(glib::home_dir())
    };
    let usual = if file.is_native() { "folder-symbolic" } else { "folder-remote-symbolic" };
    kinds.iter().find(own).map_or(usual, |(_, icon)| icon)
}

fn items() -> Vec<Item> {
    let known = [
        (Place::home(), say!("Home"), "user-home-symbolic"),
        (Place::Recent, say!("Recent"), "document-open-recent-symbolic"),
        (Place::Starred, say!("Starred"), "starred-symbolic"),
        (Place::Network, say!("Network"), "network-server-symbolic"),
        (Place::Trash, say!("Trash"), "user-trash-symbolic"),
    ];
    let mut all: Vec<Item> = known
        .into_iter()
        .map(|(place, title, icon)| Item {
            key: title.into(),
            title: title.into(),
            icon: themed(icon),
            section: 0,
            what: What::Known(place),
        })
        .collect();
    for mark in desk().marks() {
        all.push(Item {
            key: format!("mark {} {}", mark.file.uri(), mark.title()),
            title: mark.title(),
            icon: themed(face(&mark.file)),
            section: 1,
            what: What::Mark(mark.file),
        });
    }
    let desk = desk();
    let known = all.len();
    let of_mount = |mount: gio::Mount| Item {
        key: format!("mount {}", mount.default_location().uri()),
        title: mount.name().into(),
        icon: mount.symbolic_icon(),
        section: 2,
        what: What::Mount(mount),
    };
    for volume in desk.volumes.volumes() {
        all.push(match volume.get_mount() {
            Some(mount) => of_mount(mount),
            None => Item {
                key: format!("volume {}", volume.identifier("unix-device").or(volume.uuid()).unwrap_or(volume.name())),
                title: volume.name().into(),
                icon: volume.symbolic_icon(),
                section: 2,
                what: What::Volume(volume),
            },
        });
    }
    let alone = desk.volumes.mounts().into_iter().filter(|mount| !mount.is_shadowed() && mount.volume().is_none());
    all.extend(alone.map(of_mount));
    all[known..].sort_by_key(|item| item.title.to_lowercase());
    all
}

impl Item {
    fn place(&self) -> Option<Place> {
        match &self.what {
            What::Known(place) => Some(place.clone()),
            What::Mark(file) => Some(Place::Folder(file.clone())),
            What::Mount(mount) => Some(Place::Folder(mount.default_location())),
            What::Volume(_) => None,
        }
    }
}

async fn eject(mount: gio::Mount) {
    let ask = gtk::MountOperation::new(desk().app.active_window().as_ref());
    let done = if mount.can_eject() {
        mount.eject_with_operation_future(gio::MountUnmountFlags::NONE, Some(&ask)).await
    } else {
        mount.unmount_with_operation_future(gio::MountUnmountFlags::NONE, Some(&ask)).await
    };
    if let Err(error) = done {
        questions::fail_with(&say!("Unable to Eject “{}”", mount.name()), &error);
    }
}

impl Sidebar {
    pub fn new(go: impl Fn(Place, How) + 'static) -> Rc<Self> {
        let list = gtk::ListBox::builder().css_classes(["navigation-sidebar", "places"]).build();
        let scrolled =
            gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
        let root = adw::Bin::builder().child(&scrolled).build();
        let sidebar = Rc::new(Self { root, list, items: Rc::default(), now: RefCell::default(), go: Box::new(go) });
        let kept = sidebar.items.clone();
        sidebar.list.set_header_func(move |row, before| {
            let kept = kept.borrow();
            let section = |row: &gtk::ListBoxRow| kept.iter().find(|(_, own)| own == row).map(|(item, _)| item.section);
            let line = before.is_some_and(|before| section(before) != section(row));
            row.set_header(line.then(|| gtk::Separator::new(gtk::Orientation::Horizontal)).as_ref());
        });
        let own = Rc::downgrade(&sidebar);
        sidebar.list.connect_row_activated(move |_, row| {
            if let Some((sidebar, item)) = own.upgrade().and_then(|sidebar| Some((sidebar.clone(), sidebar.item(row)?)))
            {
                sidebar.open(&item, How::Here);
            }
        });
        sidebar.mouse();
        sidebar.fill();
        let own = Rc::downgrade(&sidebar);
        desk().hear(move |news| {
            let Some(sidebar) = own.upgrade() else { return false };
            if news == News::Marks {
                sidebar.fill();
            }
            true
        });
        let volumes = desk().volumes.clone();
        let own = Rc::downgrade(&sidebar);
        let fill: Rc<dyn Fn()> = Rc::new(move || own.upgrade().iter().for_each(|sidebar| sidebar.fill()));
        let (a, b, c, d, e, f) = (fill.clone(), fill.clone(), fill.clone(), fill.clone(), fill.clone(), fill);
        volumes.connect_mount_added(move |_, _| a());
        volumes.connect_mount_removed(move |_, _| b());
        volumes.connect_mount_changed(move |_, _| c());
        volumes.connect_volume_added(move |_, _| d());
        volumes.connect_volume_removed(move |_, _| e());
        volumes.connect_volume_changed(move |_, _| f());
        sidebar
    }

    fn item(&self, row: &gtk::ListBoxRow) -> Option<Item> {
        self.items.borrow().iter().find(|(_, own)| own == row).map(|(item, _)| item.clone())
    }

    fn open(self: &Rc<Self>, item: &Item, how: How) {
        if let Some(place) = item.place() {
            return (self.go)(place, how);
        }
        let What::Volume(volume) = item.what.clone() else { return };
        let sidebar = self.clone();
        glib::spawn_future_local(async move {
            let ask = gtk::MountOperation::new(desk().app.active_window().as_ref());
            match volume.mount_future(gio::MountMountFlags::NONE, Some(&ask)).await {
                Ok(()) => volume
                    .get_mount()
                    .iter()
                    .for_each(|mount| (sidebar.go)(Place::Folder(mount.default_location()), How::Here)),
                Err(error) => questions::fail_with(&say!("Unable to Open “{}”", volume.name()), &error),
            }
            sidebar.show(None);
        });
    }

    fn mouse(self: &Rc<Self>) {
        let click = gtk::GestureClick::builder().button(0).build();
        let own = Rc::downgrade(self);
        click.connect_pressed(move |click, _, x, y| {
            let Some(sidebar) = own.upgrade() else { return };
            let Some(item) = sidebar.list.row_at_y(y as i32).and_then(|row| sidebar.item(&row)) else { return };
            match click.current_button() {
                gdk::BUTTON_SECONDARY => sidebar.menu(&item, (x, y)),
                gdk::BUTTON_MIDDLE => sidebar.open(&item, How::Tab),
                _ => return,
            }
            click.set_state(gtk::EventSequenceState::Claimed);
        });
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        self.list.add_controller(click);
        let (find, own) = (Rc::downgrade(self), Rc::downgrade(self));
        let find = move |_, y: f64| -> drag::Spot {
            let Some(sidebar) = find.upgrade() else { return (None, None) };
            let row = sidebar.list.row_at_y(y as i32);
            let place = row.as_ref().and_then(|row| sidebar.item(row)).and_then(|item| item.place());
            (row.and_upcast(), place)
        };
        self.list.add_controller(drag::target(find, move |place| {
            if let Some(sidebar) = own.upgrade() {
                (sidebar.go)(place, How::Here);
            }
        }));
    }

    fn menu(self: &Rc<Self>, item: &Item, (x, y): (f64, f64)) {
        let spot = self.list.compute_point(&self.root, &gtk::graphene::Point::new(x as f32, y as f32));
        let (x, y) = spot.map_or((x, y), |spot| (spot.x().into(), spot.y().into()));
        let actions = gio::SimpleActionGroup::new();
        let model = gio::Menu::new();
        let add = |section: &gio::Menu, label: &str, run: Box<dyn Fn()>| {
            let name = format!("a{}", actions.list_actions().len());
            let action = gio::SimpleAction::new(&name, None);
            action.connect_activate(move |_, _| run());
            actions.add_action(&action);
            section.append(Some(label), Some(&format!("side.{name}")));
        };
        let opening = |how: fn() -> How| -> Box<dyn Fn()> {
            let (own, item): (Weak<Self>, Item) = (Rc::downgrade(self), item.clone());
            Box::new(move || own.upgrade().iter().for_each(|sidebar| sidebar.open(&item, how())))
        };
        let first = gio::Menu::new();
        add(&first, say!("Open"), opening(|| How::Here));
        if !matches!(item.what, What::Volume(_)) {
            add(&first, say!("Open in New Tab"), opening(|| How::Tab));
            add(&first, say!("Open in New Window"), opening(|| How::Window));
        }
        model.append_section(None, &first);
        let more = gio::Menu::new();
        match item.what.clone() {
            What::Mark(file) => {
                let (own, title, gone) = (self.root.clone(), item.title.clone(), file.clone());
                let area = gdk::Rectangle::new(x as i32, y as i32, 1, 1);
                add(
                    &more,
                    say!("Rename…"),
                    Box::new(move || forms::rename_mark(own.upcast_ref(), area, &file, &title)),
                );
                add(&more, say!("Remove"), Box::new(move || desk().mark(&gone, false)));
            }
            What::Mount(mount) => {
                let word = if mount.can_eject() { say!("Eject") } else { say!("Unmount") };
                add(&more, word, Box::new(move || drop(glib::spawn_future_local(eject(mount.clone())))));
            }
            What::Known(Place::Trash) => add(&more, say!("Empty Trash…"), Box::new(super::acts::empty_trash)),
            _ => {}
        }
        if more.n_items() > 0 {
            model.append_section(None, &more);
        }
        self.root.insert_action_group("side", Some(&actions));
        menus::show(self.root.upcast_ref(), model.upcast_ref(), (x, y));
    }

    fn row(item: &Item) -> gtk::ListBoxRow {
        let line = gtk::Box::builder().spacing(8).build();
        line.append(&match &item.what {
            What::Known(Place::Network) => drawn(NETWORK),
            _ => gtk::Image::from_gicon(&item.icon),
        });
        let name = gtk::Label::builder()
            .label(&item.title)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle);
        line.append(&name.build());
        if let What::Mount(mount) = &item.what
            && (mount.can_eject() || mount.can_unmount())
        {
            let word = if mount.can_eject() { say!("Eject") } else { say!("Unmount") };
            let out =
                gtk::Button::builder().icon_name("media-eject-symbolic").tooltip_text(word).valign(gtk::Align::Center);
            let out = out.css_classes(["flat", "eject"]).build();
            let mount = mount.clone();
            out.connect_clicked(move |_| drop(glib::spawn_future_local(eject(mount.clone()))));
            line.append(&out);
        }
        let tip = item.place().filter(|place| matches!(place, Place::Folder(_))).map(|place| place.address());
        let row = gtk::ListBoxRow::builder().child(&line).build();
        row.set_tooltip_text(tip.as_deref());
        row
    }

    fn fill(&self) {
        let quiet = self.items.borrow().is_empty();
        let mut old = self.items.take();
        let mut new = Vec::new();
        for item in items() {
            let row = match old.iter().position(|(kept, _)| kept.key == item.key) {
                Some(at) => old.remove(at).1,
                None => {
                    let row = Self::row(&item);
                    if !quiet {
                        fade::fade_in(&row);
                    }
                    row
                }
            };
            new.push((item, row));
        }
        for (_, row) in old {
            let (list, gone) = (self.list.clone(), row.clone());
            row.set_sensitive(false);
            fade::fade_out(&row, move || list.remove(&gone));
        }
        for (at, (_, row)) in new.iter().enumerate() {
            if row.index() != at as i32 {
                if row.parent().is_some() {
                    self.list.remove(row);
                }
                self.list.insert(row, at as i32);
            }
        }
        self.items.replace(new);
        self.list.invalidate_headers();
        self.show(None);
    }

    pub fn show(&self, place: Option<Option<Place>>) {
        if let Some(place) = place {
            self.now.replace(place);
        }
        let now = self.now.borrow().clone();
        let items = self.items.borrow();
        let row = items.iter().find(|(item, _)| now.is_some() && item.place() == now).map(|(_, row)| row);
        self.list.select_row(row);
    }
}

pub fn jobs_bar() -> gtk::Widget {
    jobs::panel()
}
