use crate::{
    columns,
    fade::Stage,
    live::{Items, Live},
    night, rows,
    store::Store,
};
use adw::prelude::*;
use gtk::{cairo, gio};
use niri_shell::{
    config::Output,
    displays::{self, Mode},
    message::Message,
    system::brightness::{self, Light},
};
use niri_shell_tongue::say;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    f64::consts::PI,
    rc::Rc,
};

const SCALES: [f64; 7] = [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

type Boxes = BTreeMap<String, [f64; 4]>;

struct Page {
    store: Rc<Store>,
    selected: RefCell<String>,
    canvas: gtk::DrawingArea,
    way: adw::ToggleGroup,
    shelf: gtk::Revealer,
    boxes: RefCell<Boxes>,
    grabbed: Cell<Option<[f64; 4]>>,
    motion: RefCell<Option<adw::TimedAnimation>>,
    source: Stage,
    details: Stage,
    title: RefCell<Option<adw::PreferencesGroup>>,
}

pub fn page(store: &Rc<Store>) -> gtk::Widget {
    let monitors = store.monitors();
    let Some(first) = monitors.iter().find(|m| m.live.on).or(monitors.first()) else {
        let group = rows::group(say!("Displays"), &[]);
        group.set_description(Some(say!("niri does not answer about the displays")));
        return columns::page(&[group.upcast()], &[]);
    };
    let selected = RefCell::new(first.name.clone());
    let canvas = gtk::DrawingArea::builder().content_height(170).hexpand(true).css_classes(["card"]).build();
    let details = Stage::replacing();
    details.stack.add_css_class("roomy");
    let source = Stage::replacing();
    source.stack.add_css_class("roomy");
    source.stack.set_visible(false);
    let way = adw::ToggleGroup::builder().halign(gtk::Align::Center).margin_bottom(12).build();
    way.add(adw::Toggle::builder().name("join").label(say!("Join")).tooltip(say!("One wide desktop")).build());
    way.add(
        adw::Toggle::builder()
            .name("mirror")
            .label(say!("Mirror"))
            .tooltip(say!("Same picture on all displays"))
            .build(),
    );
    let shelf = gtk::Revealer::builder().child(&way).build();
    let page = Rc::new(Page {
        store: store.clone(),
        selected,
        canvas: canvas.clone(),
        way: way.clone(),
        shelf: shelf.clone(),
        boxes: RefCell::default(),
        grabbed: Cell::new(None),
        motion: RefCell::default(),
        source: source.clone(),
        details: details.clone(),
        title: RefCell::default(),
    });

    let drawn = page.clone();
    canvas.set_draw_func(move |_, cairo, _, _| drawn.draw(cairo));
    let resized = page.clone();
    canvas.connect_resize(move |_, _, _| {
        *resized.boxes.borrow_mut() = resized.layout();
    });

    let tabs = adw::ToggleGroup::builder().halign(gtk::Align::Center).margin_top(12).margin_bottom(12).build();
    for monitor in monitors {
        let label = if monitor.name.starts_with("eDP") { &monitor.label } else { &monitor.name };
        tabs.add(adw::Toggle::builder().name(&monitor.name).label(label).build());
    }
    tabs.set_active_name(Some(&page.selected.borrow()));
    let switched = page.clone();
    tabs.connect_active_name_notify(move |tabs| {
        if let Some(name) = tabs.active_name() {
            *switched.selected.borrow_mut() = name.to_string();
            switched.canvas.queue_draw();
            switched.show_details();
        }
    });
    page.clone().connect_drag(&tabs);
    page.show_way();
    let turned = page.clone();
    way.connect_active_name_notify(move |way| turned.set_way(way.active_name().as_deref() == Some("mirror")));
    let reset = page.clone();
    store.on_reset(move || {
        reset.show_way();
        reset.glide();
        reset.show_details();
    });
    page.show_details();

    let desk = gtk::Box::new(gtk::Orientation::Vertical, 0);
    desk.append(&shelf);
    desk.append(&canvas);
    desk.append(&tabs);
    let arrange = rows::group(say!("Arrangement"), &[desk.upcast(), source.stack.clone().upcast()]);
    arrange.set_description(Some(say!("Drag each display to where it stands on your desk")));
    let options = adw::PreferencesGroup::new();
    options.add(&details.stack);
    page.title.replace(Some(options.clone()));
    page.show_title();
    let night = rows::renewing(store, night::group);
    let (lights, start) = lights(store);
    let page = columns::page(&[lights.upcast(), arrange.upcast()], &[options.upcast(), night]);
    start(&page);
    page
}

fn lights(store: &Rc<Store>) -> (adw::PreferencesGroup, impl FnOnce(&gtk::Widget)) {
    let live = Live::once(store, brightness::read);
    let dimming = live.clone();
    let labels: BTreeMap<String, String> =
        store.monitors().iter().map(|monitor| (monitor.name.clone(), monitor.label.clone())).collect();
    let items = Items::new(
        |light: &Light| light.output.clone(),
        move |light| {
            let way = light.way.clone();
            let output = light.output.clone();
            let scale = rows::dial(&dimming, (0.0, 100.0, 5.0), move |percent| {
                let (way, output) = (way.clone(), output.clone());
                move || {
                    brightness::put(&way, percent)?;
                    let _ = Message::Shone { output, percent }.send();
                    Ok(())
                }
            });
            let label = labels.get(&light.output).map_or("", String::as_str);
            let row = adw::ActionRow::builder().title(&light.output).subtitle(label).use_markup(false).build();
            row.add_prefix(&gtk::Image::from_icon_name("display-brightness-symbolic"));
            row.add_suffix(&rows::with_number(&scale, "%"));
            (row.upcast(), Box::new(move |light: &Light| scale.set_value(light.percent.into())))
        },
    );
    let group = rows::group(say!("Brightness"), &[items.stage.stack.clone().upcast()]);
    let on: Vec<String> = store.monitors().iter().filter(|m| m.live.on).map(|m| m.name.clone()).collect();
    let start = move |page: &gtk::Widget| {
        follow_notices(&live, page);
        live.start(page, move |found| {
            let mut lights = found.cloned().unwrap_or_default();
            lights.retain(|light| on.contains(&light.output));
            items.show(&lights, say!("These displays do not allow brightness control"));
        });
    };
    (group, start)
}

fn follow_notices(live: &Rc<Live<Vec<Light>>>, page: &gtk::Widget) {
    let notice = gio::File::for_path(brightness::notice());
    let Ok(watch) = notice.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) else { return };
    let live = live.clone();
    watch.connect_changed(move |_, _, _, _| {
        if let Ok(text) = std::fs::read_to_string(brightness::notice()) {
            live.learn(|lights| brightness::with_notice(lights, &text));
        }
    });
    page.connect_destroy(move |_| {
        watch.cancel();
    });
}

fn between(from: &Boxes, to: &Boxes, amount: f64) -> Boxes {
    let shrunk = |b: &[f64; 4]| [b[0] + b[2] / 2.0, b[1] + b[3] / 2.0, 0.0, 0.0];
    let names = from.keys().chain(to.keys().filter(|name| !from.contains_key(*name)));
    names
        .map(|name| {
            let (a, b) = (from.get(name), to.get(name));
            let start = a.copied().or(b.map(shrunk)).unwrap_or_default();
            let end = b.copied().or(a.map(shrunk)).unwrap_or_default();
            (name.clone(), std::array::from_fn(|i| start[i] + (end[i] - start[i]) * amount))
        })
        .collect()
}

impl Page {
    fn current(&self) -> Option<Output> {
        let selected = self.selected.borrow();
        self.store.outputs().into_iter().find(|o| o.name == *selected)
    }

    fn mirrored(&self) -> Option<String> {
        self.store.config().mirrored().filter(|_| self.connected().len() > 1).map(str::to_owned)
    }

    fn show_way(&self) {
        let way = if self.mirrored().is_some() { "mirror" } else { "join" };
        self.way.set_active_name(Some(way));
        self.shelf.set_reveal_child(self.connected().len() > 1);
    }

    fn set_way(self: &Rc<Self>, mirror: bool) {
        let on = self.connected();
        if mirror == self.mirrored().is_some() || on.len() < 2 {
            return;
        }
        let source = on.iter().find(|o| o.main).unwrap_or(&on[0]).name.clone();
        let outputs = self.store.outputs();
        self.store.arrange(outputs.clone());
        self.store.change(|config| {
            config.mirror = mirror.then_some(source);
            if mirror {
                config.outputs = outputs;
            }
        });
        self.glide();
    }

    fn connected(&self) -> Vec<Output> {
        self.present(self.store.outputs())
    }

    fn present(&self, outputs: Vec<Output>) -> Vec<Output> {
        let plugged = |o: &Output| self.store.monitors().iter().any(|m| m.name == o.name);
        outputs.into_iter().filter(|o| o.on && plugged(o)).collect()
    }

    fn layout(&self) -> Boxes {
        let on = self.connected();
        let mut places: Vec<_> = on.iter().map(displays::place).collect();
        if let Some(at) = self.mirrored().and_then(|source| on.iter().position(|o| o.name == source)) {
            let source = places[at];
            for (index, place) in places.iter_mut().filter(|place| **place != source).enumerate() {
                let aside = source.w / 12 * (index as i32 + 1);
                (place.x, place.y) = (source.x + aside, source.y + aside);
            }
        }
        let frame = displays::frame(&places, self.canvas.width().into(), self.canvas.height().into());
        let spot = |at: i32, start: f64| start + f64::from(at) * frame.zoom;
        on.iter()
            .zip(&places)
            .map(|(o, p)| {
                let size = [f64::from(p.w) * frame.zoom, f64::from(p.h) * frame.zoom];
                (o.name.clone(), [spot(p.x, frame.x), spot(p.y, frame.y), size[0], size[1]])
            })
            .collect()
    }

    fn glide(self: &Rc<Self>) {
        let (from, to) = (self.boxes.borrow().clone(), self.layout());
        let page = self.clone();
        let target = adw::CallbackAnimationTarget::new(move |amount| {
            *page.boxes.borrow_mut() = between(&from, &to, amount);
            page.canvas.queue_draw();
        });
        let animation = adw::TimedAnimation::new(&self.canvas, 0.0, 1.0, 260, target);
        animation.set_easing(adw::Easing::EaseOutCubic);
        animation.play();
        if let Some(old) = self.motion.replace(Some(animation)) {
            old.pause();
        }
    }

    fn draw(&self, cairo: &cairo::Context) {
        let selected = self.selected.borrow();
        let accent = adw::StyleManager::default().accent_color_rgba();
        let ink = self.canvas.color();
        for (name, [x, y, w, h]) in self.boxes.borrow().iter() {
            let chosen = *name == *selected;
            let (x, y, w, h) = (x + 3.0, y + 3.0, w - 6.0, h - 6.0);
            if w < 4.0 || h < 4.0 {
                continue;
            }
            let r = 10_f64.min(w / 2.0).min(h / 2.0);
            cairo.new_sub_path();
            for (cx, cy, turn) in
                [(x + w - r, y + r, -0.5), (x + w - r, y + h - r, 0.0), (x + r, y + h - r, 0.5), (x + r, y + r, 1.0)]
            {
                cairo.arc(cx, cy, r, turn * PI, (turn + 0.5) * PI);
            }
            cairo.close_path();
            let color = if chosen { accent } else { ink };
            let depth = if chosen { 0.35 } else { 0.12 };
            cairo.set_source_rgba(color.red().into(), color.green().into(), color.blue().into(), depth);
            let _ = cairo.fill_preserve();
            cairo.set_source_rgba(color.red().into(), color.green().into(), color.blue().into(), 0.9);
            cairo.set_line_width(if chosen { 2.0 } else { 1.0 });
            let _ = cairo.stroke();

            cairo.select_font_face("sans-serif", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            cairo.set_font_size(14.0);
            let label = self.store.monitors().iter().find(|m| m.name == *name).map_or(name.as_str(), |m| &m.name);
            if let Ok(size) = cairo.text_extents(label)
                && size.width() < w - 8.0
            {
                cairo.set_source_rgba(ink.red().into(), ink.green().into(), ink.blue().into(), 1.0);
                cairo.move_to(x + (w - size.width()) / 2.0, y + (h + size.height()) / 2.0);
                let _ = cairo.show_text(label);
            }
        }
    }

    fn connect_drag(self: Rc<Self>, tabs: &adw::ToggleGroup) {
        let drag = gtk::GestureDrag::new();
        let (page, tabs) = (self.clone(), tabs.clone());
        drag.connect_drag_begin(move |_, x, y| {
            let hit = page.boxes.borrow().iter().find_map(|(name, b)| {
                (x >= b[0] && x < b[0] + b[2] && y >= b[1] && y < b[1] + b[3]).then(|| (name.clone(), *b))
            });
            let free = page.mirrored().is_none();
            page.grabbed.set(hit.as_ref().filter(|_| free).map(|(_, b)| *b));
            if let Some((name, _)) = hit {
                tabs.set_active_name(Some(&name));
            }
        });
        let page = self.clone();
        drag.connect_drag_update(move |_, dx, dy| {
            let Some(start) = page.grabbed.get() else { return };
            let name = page.selected.borrow().clone();
            page.boxes.borrow_mut().insert(name, [start[0] + dx, start[1] + dy, start[2], start[3]]);
            page.canvas.queue_draw();
        });
        let page = self.clone();
        drag.connect_drag_end(move |_, dx, dy| {
            let Some(start) = page.grabbed.take() else { return };
            if dx.hypot(dy) > 4.0 {
                page.dropped(start, dx, dy);
            } else {
                page.glide();
            }
        });
        self.canvas.add_controller(drag);
    }

    fn dropped(self: &Rc<Self>, start: [f64; 4], dx: f64, dy: f64) {
        let Some(moved) = self.current() else { return };
        let zoom = start[2] / f64::from(displays::place(&moved).w.max(1));
        let mut on = self.connected();
        for output in on.iter_mut().filter(|o| o.name == moved.name) {
            output.x += (dx / zoom).round() as i32;
            output.y += (dy / zoom).round() as i32;
        }
        displays::repack(&mut on, Some(&moved.name));
        let mut next = self.store.outputs();
        for output in &mut next {
            if let Some(placed) = on.iter().find(|o| o.name == output.name) {
                *output = placed.clone();
            }
        }
        self.propose(next);
    }

    fn edit(self: &Rc<Self>, change: impl Fn(&mut Output)) {
        let selected = self.selected.borrow().clone();
        let mut next = self.store.outputs();
        next.iter_mut().filter(|o| o.name == selected).for_each(change);
        self.settle(next, &selected);
    }

    fn light_up(self: &Rc<Self>, names: &[String]) {
        let mut next = self.store.outputs();
        let plugged = |o: &Output| self.store.monitors().iter().any(|m| m.name == o.name);
        next.iter_mut().filter(|o| plugged(o)).for_each(|o| o.on = names.contains(&o.name));
        self.settle(next, &names[0]);
    }

    fn settle(self: &Rc<Self>, mut next: Vec<Output>, held: &str) {
        let mut on = self.present(next.clone());
        displays::repack(&mut on, Some(held));
        for output in &mut next {
            if let Some(placed) = on.iter().find(|o| o.name == output.name) {
                *output = placed.clone();
            }
        }
        self.propose(next);
    }

    fn propose(self: &Rc<Self>, next: Vec<Output>) {
        let rows = |outputs: &[Output]| -> Vec<_> { outputs.iter().map(|o| (o.on, o.main, o.mode.clone())).collect() };
        let redo = rows(&self.store.outputs()) != rows(&next);
        self.store.arrange(next);
        self.show_way();
        self.glide();
        if redo {
            self.show_details();
        }
    }

    fn show_title(&self) {
        if let Some(group) = &*self.title.borrow() {
            group.set_title(&self.selected.borrow());
        }
    }

    fn show_details(self: &Rc<Self>) {
        self.show_title();
        self.details.show(&self.details_of_selected());
        let on: Vec<String> = self.connected().into_iter().map(|o| o.name).collect();
        let choices = displays::choices(self.store.monitors(), &on);
        let Some(at) = choices.iter().position(|choice| choice.names == on) else { return };
        let labels: Vec<String> = choices.iter().map(|choice| choice.label.clone()).collect();
        let (page, list) = (self.clone(), rows::list());
        list.append(&rows::choice(say!("Show picture on"), &labels, at, move |at| page.light_up(&choices[at].names)));
        self.source.stack.set_visible(true);
        self.source.show(&list);
    }

    fn details_of_selected(self: &Rc<Self>) -> gtk::Widget {
        let list = rows::list();
        let name = self.selected.borrow().clone();
        let monitor = self.store.monitors().iter().find(|m| m.name == name);
        let (Some(output), Some(monitor)) = (self.current(), monitor) else { return list.upcast() };

        let page = self.clone();
        let power =
            rows::switch(say!("Use this display"), &monitor.label, output.on, move |on| page.edit(|o| o.on = on));
        power.set_sensitive(!output.on || displays::may_turn_off(&self.store.outputs(), self.store.monitors(), &name));
        list.append(&power);
        if !output.on {
            return list.upcast();
        }

        let page = self.clone();
        let main = rows::switch(say!("Main display"), say!("Start here after signing in"), output.main, move |_| {
            let mut next = page.store.outputs();
            next.iter_mut().for_each(|o| o.main = o.name == *page.selected.borrow());
            page.propose(next);
        });
        main.set_sensitive(!output.main);
        list.append(&main);

        let now = monitor.modes.iter().find(|m| m.id() == output.mode).copied();
        let mut sizes: Vec<(i32, i32)> = monitor.modes.iter().map(|m| (m.width, m.height)).collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        sizes.dedup();
        let size = now.map(|m| (m.width, m.height)).unwrap_or(sizes[0]);
        let rates_of = |size: (i32, i32)| {
            let mut rates: Vec<Mode> = monitor.modes.iter().filter(|m| (m.width, m.height) == size).copied().collect();
            rates.sort_unstable_by_key(|m| std::cmp::Reverse(m.refresh));
            rates.dedup_by_key(|m| m.refresh);
            rates
        };

        let names: Vec<String> = sizes.iter().map(|(w, h)| format!("{w} × {h}")).collect();
        let best: Vec<String> = sizes.iter().map(|size| rates_of(*size)[0].id()).collect();
        let at = sizes.iter().position(|s| *s == size).unwrap_or(0);
        let page = self.clone();
        list.append(&rows::choice(say!("Resolution"), &names, at, move |i| page.edit(|o| o.mode = best[i].clone())));

        let rates = rates_of(size);
        let names: Vec<String> = rates.iter().map(|m| format!("{:.2} Hz", f64::from(m.refresh) / 1000.0)).collect();
        let at = rates.iter().position(|m| m.id() == output.mode).unwrap_or(0);
        let page = self.clone();
        list.append(&rows::choice(say!("Refresh rate"), &names, at, move |i| page.edit(|o| o.mode = rates[i].id())));

        let mut scales = SCALES.to_vec();
        if !scales.contains(&output.scale) {
            scales.push(output.scale);
            scales.sort_by(f64::total_cmp);
        }
        let names: Vec<String> = scales.iter().map(|s| format!("{:.0}%", s * 100.0)).collect();
        let at = scales.iter().position(|s| *s == output.scale).unwrap_or(0);
        let page = self.clone();
        list.append(&rows::choice(say!("Scale"), &names, at, move |i| page.edit(|o| o.scale = scales[i])));

        if monitor.vrr_supported {
            let page = self.clone();
            let vrr = rows::switch(
                say!("Variable refresh rate"),
                say!("Less tearing in games, some displays may flicker"),
                output.vrr,
                move |on| page.edit(|o| o.vrr = on),
            );
            list.append(&vrr);
        }
        list.upcast()
    }
}
