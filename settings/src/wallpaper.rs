use crate::{columns, fade, rows, store::Store};
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use niri_shell::{
    shelf::{self, Shelf},
    wallpaper,
};
use niri_shell_tongue::say;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

const THUMB: (u32, u32) = (336, 190);
const LOADERS: usize = 3;

struct Tile {
    path: PathBuf,
    child: gtk::FlowBoxChild,
    tick: gtk::Revealer,
    picture: adw::Bin,
    ready: Cell<bool>,
}

struct Gallery {
    store: Rc<Store>,
    grid: gtk::FlowBox,
    dots: gtk::Box,
    tiles: RefCell<Vec<Rc<Tile>>>,
    queue: RefCell<VecDeque<Rc<Tile>>>,
}

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let grid = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(2)
        .max_children_per_line(6)
        .column_spacing(6)
        .row_spacing(6)
        .build();
    let dots = rows::waiting();
    let gallery = Rc::new(Gallery {
        store: store.clone(),
        grid: grid.clone(),
        dots: dots.clone(),
        tiles: RefCell::default(),
        queue: RefCell::default(),
    });

    let clicked = gallery.clone();
    grid.connect_child_activated(move |_, child| {
        let path = clicked.tiles.borrow().iter().find(|t| t.child == *child).map(|t| t.path.clone());
        if let Some(path) = path {
            clicked.choose(path);
        }
    });
    let reset = gallery.clone();
    store.on_reset(move || reset.mark());
    let filling = gallery.clone();
    glib::spawn_future_local(async move { filling.fill().await });

    let face = adw::ButtonContent::builder().icon_name("list-add-symbolic").label(say!("Add")).build();
    let browse = gtk::Button::builder().child(&face).css_classes(["pill-small"]).valign(gtk::Align::Center).build();
    browse.connect_clicked(move |button| {
        let (gallery, window) = (gallery.clone(), button.root().and_downcast::<gtk::Window>());
        glib::spawn_future_local(async move { gallery.browse(window).await });
    });
    let shelf = gtk::Box::new(gtk::Orientation::Vertical, 0);
    shelf.append(&grid);
    shelf.append(&dots);
    let group = rows::group(say!("Pictures"), &[columns::framed(&shelf)]);
    group.set_header_suffix(Some(&browse));
    columns::page(&[group.upcast()], &[])
}

fn folders() -> Vec<PathBuf> {
    let own = glib::user_data_dir().join("backgrounds");
    vec![own, "/usr/share/backgrounds".into(), "/usr/share/wallpapers".into()]
}

fn frame(inside: &impl IsA<gtk::Widget>) -> gtk::Overlay {
    let space = gtk::Box::builder().width_request(150).height_request(96).build();
    let overlay = gtk::Overlay::builder().child(&space).css_classes(["tile"]).overflow(gtk::Overflow::Hidden).build();
    overlay.add_overlay(inside);
    overlay
}

impl Tile {
    fn new(path: PathBuf) -> Rc<Self> {
        let picture = adw::Bin::new();
        let mark = gtk::Image::builder().icon_name("object-select-symbolic").css_classes(["tick"]).build();
        let tick = gtk::Revealer::builder()
            .child(&mark)
            .transition_type(gtk::RevealerTransitionType::Crossfade)
            .halign(gtk::Align::End)
            .valign(gtk::Align::End)
            .can_target(false)
            .build();
        let overlay = frame(&picture);
        overlay.add_overlay(&tick);
        let name = wallpaper::title(&path);
        let child = gtk::FlowBoxChild::builder().child(&overlay).tooltip_text(&name).css_classes(["wallpaper"]).build();
        child.update_property(&[gtk::accessible::Property::Label(&name)]);
        fade::hide(&child);
        Rc::new(Self { path, child, tick, picture, ready: Cell::default() })
    }

    fn mark(&self, chosen: bool) {
        self.tick.set_reveal_child(chosen);
        if chosen {
            self.child.add_css_class("chosen");
        } else {
            self.child.remove_css_class("chosen");
        }
    }

    fn show(&self, pixels: Result<Vec<u8>, String>) {
        let shown: gtk::Widget = match pixels {
            Ok(pixels) => {
                let (w, h) = (THUMB.0 as i32, THUMB.1 as i32);
                let bytes = glib::Bytes::from_owned(pixels);
                let texture = gdk::MemoryTexture::new(w, h, gdk::MemoryFormat::B8g8r8x8, &bytes, THUMB.0 as usize * 4);
                gtk::Picture::builder().paintable(&texture).content_fit(gtk::ContentFit::Cover).build().upcast()
            }
            Err(_) => gtk::Image::from_icon_name("image-missing-symbolic").upcast(),
        };
        self.picture.set_child(Some(&shown));
        self.ready.set(true);
    }
}

impl Gallery {
    async fn fill(self: Rc<Self>) {
        let mut paths = gio::spawn_blocking(|| wallpaper::list(&folders())).await.unwrap_or_default();
        if let Some(now) = self.store.config().wallpaper.clone().filter(|now| !paths.contains(now)) {
            paths.insert(0, now);
        }
        for (at, path) in paths.into_iter().enumerate() {
            self.add(path, at);
        }
        self.mark();
        self.reveal_ready();
        self.load();
    }

    fn add(&self, path: PathBuf, at: usize) {
        let tile = Tile::new(path);
        self.grid.insert(&tile.child, at as i32);
        self.queue.borrow_mut().push_back(tile.clone());
        self.tiles.borrow_mut().insert(at, tile);
    }

    fn reveal_ready(&self) {
        let tiles = self.tiles.borrow();
        tiles.iter().take_while(|tile| tile.ready.get()).for_each(|tile| fade::reveal(&tile.child, true));
        fade::reveal(&self.dots, tiles.iter().any(|tile| !tile.ready.get()));
    }

    fn load(self: &Rc<Self>) {
        let shelf = Arc::new(Shelf::new(glib::user_cache_dir().join("niri-shell/wallpapers"), THUMB));
        let working = Rc::new(Cell::new(LOADERS));
        for _ in 0..LOADERS {
            let (gallery, shelf, working) = (self.clone(), shelf.clone(), working.clone());
            glib::spawn_future_local(async move {
                loop {
                    let Some(tile) = gallery.queue.borrow_mut().pop_front() else { break };
                    let (path, shelf) = (tile.path.clone(), shelf.clone());
                    let pixels = gio::spawn_blocking(move || shelf.load(&path)).await;
                    tile.show(pixels.unwrap_or_else(|_| Err(say!("broken picture").into())));
                    gallery.reveal_ready();
                }
                working.set(working.get() - 1);
                if working.get() == 0 {
                    let shown: Vec<PathBuf> = gallery.tiles.borrow().iter().map(|tile| tile.path.clone()).collect();
                    let tidying = gio::spawn_blocking(move || {
                        shelf.tidy(&shown);
                        shelf::give_memory_back();
                    });
                    let _ = tidying.await;
                }
            });
        }
    }

    fn mark(&self) {
        let now = self.store.config().wallpaper.clone();
        for tile in self.tiles.borrow().iter() {
            tile.mark(now.as_deref() == Some(tile.path.as_path()));
        }
    }

    fn choose(&self, path: PathBuf) {
        self.store.change(|c| c.wallpaper = Some(path));
        self.mark();
    }

    fn has(&self, path: &Path) -> bool {
        self.tiles.borrow().iter().any(|t| t.path == path)
    }

    async fn browse(self: Rc<Self>, window: Option<gtk::Window>) {
        let images = gtk::FileFilter::new();
        images.set_name(Some(say!("Pictures")));
        for kind in ["image/jpeg", "image/png", "image/webp"] {
            images.add_mime_type(kind);
        }
        let dialog = gtk::FileDialog::builder().title(say!("Choose a Wallpaper")).default_filter(&images).build();
        let picked = dialog.open_future(window.as_ref()).await;
        if let Some(path) = picked.ok().and_then(|file| file.path()) {
            if !self.has(&path) {
                self.add(path.clone(), 0);
                self.load();
            }
            self.choose(path);
        }
    }
}
