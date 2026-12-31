use adw::prelude::*;
use gtk::{glib, graphene::Rect};
use std::{fmt::Write, fs, path::PathBuf, time::Duration};

const LOOK: Duration = Duration::from_millis(30);
const SLACK: f32 = 1.5;

pub fn when_asked(window: &impl IsA<gtk::Window>, lost: impl Fn() -> Vec<String> + 'static) {
    let Some(path) = std::env::var_os("SO_DO").map(PathBuf::from) else { return };
    let (window, asked) = (window.as_ref().downgrade(), path.with_extension("hoi"));
    glib::timeout_add_local(LOOK, move || {
        let Some(window) = window.upgrade() else { return glib::ControlFlow::Break };
        if fs::remove_file(&asked).is_ok() {
            let mut map = Map { window: window.upcast(), lines: String::new() };
            map.walk(&map.window.clone(), "", false);
            lost().iter().for_each(|title| map.line("thiếu", title, "", &Rect::zero()));
            let draft = path.with_extension("nhap");
            let _ = fs::write(&draft, map.lines).and_then(|()| fs::rename(&draft, &path));
        }
        glib::ControlFlow::Continue
    });
}

struct Map {
    window: gtk::Widget,
    lines: String,
}

impl Map {
    fn walk(&mut self, widget: &gtk::Widget, row: &str, slides: bool) {
        let Some(place) = widget.compute_bounds(&self.window).filter(|_| widget.is_mapped()) else { return };
        let titled = widget.downcast_ref::<adw::PreferencesRow>().map(|row| row.title().to_string());
        let row = titled.as_deref().unwrap_or(row);
        if let Some((kind, name)) = name(widget) {
            self.line(kind, &name, row, &place);
            if let Some(over) = matches!(kind, "nút" | "chỉnh" | "thẻ").then(|| self.cover(widget, &place)).flatten()
            {
                self.line("che", &format!("{name} < {over}"), row, &place);
            }
        }
        if let Some(value) = value(widget) {
            self.line("trị", &value, row, &place);
        }
        if widget.has_css_class("found") {
            self.line("sáng", &name(widget).map_or_else(|| words(widget), |(_, title)| title), row, &place);
        }
        if let Some(label) = widget.downcast_ref::<gtk::Label>().filter(|_| widget.has_css_class("dim-label")) {
            self.line("chữ", &label.text(), row, &place);
        }
        let label = widget.downcast_ref::<gtk::Label>().filter(|label| !label.text().is_empty());
        if let Some(label) = label.filter(|label| label.layout().is_ellipsized()) {
            self.line("cụt", &label.text(), row, &place);
        }
        let past = place.x() < -SLACK || place.x() + place.width() > self.window.width() as f32 + SLACK;
        if past && !slides && widget.first_child().is_none() {
            self.line("tràn", widget.css_name().as_str(), row, &place);
        }
        if widget.is::<gtk::Scrollbar>() {
            return;
        }
        let room = widget.downcast_ref::<gtk::ScrolledWindow>();
        let slides = slides || room.is_some_and(|room| room.policy().0 != gtk::PolicyType::Never);
        let mut child = widget.first_child();
        while let Some(here) = child {
            self.walk(&here, row, slides);
            child = here.next_sibling();
        }
    }

    fn cover(&self, widget: &gtk::Widget, place: &Rect) -> Option<String> {
        let (x, y) = (place.x() + place.width() / 2.0, place.y() + place.height() / 2.0);
        let over = self.window.pick(x.into(), y.into(), gtk::PickFlags::INSENSITIVE)?;
        let ours = over == *widget || over.is_ancestor(widget);
        (!ours).then(|| format!("{}.{}", over.css_name(), over.css_classes().join(".")))
    }

    fn line(&mut self, kind: &str, name: &str, row: &str, place: &Rect) {
        let [name, row] = [name, row].map(|text| text.replace(['\n', '\t'], " "));
        let (x, y, w, h) = (place.x(), place.y(), place.width(), place.height());
        let _ = writeln!(self.lines, "{kind}\t{name}\t{row}\t{x:.0}\t{y:.0}\t{w:.0}\t{h:.0}");
    }
}

fn name(widget: &gtk::Widget) -> Option<(&'static str, String)> {
    let tip = || widget.tooltip_text().map(String::from).unwrap_or_default();
    if let Some(row) = widget.downcast_ref::<adw::PreferencesRow>() {
        return Some(("dòng", row.title().into()));
    }
    if widget.is::<adw::Dialog>() {
        return Some(("hộp", String::new()));
    }
    if let Some(field) = widget.downcast_ref::<gtk::SearchEntry>() {
        return Some(("gõ", field.placeholder_text().map(String::from).unwrap_or_default()));
    }
    if let Some(group) = widget.downcast_ref::<adw::PreferencesGroup>() {
        return Some(("khối", group.title().into()));
    }
    if let Some(room) = widget.downcast_ref::<gtk::ScrolledWindow>() {
        let tall = room.vadjustment();
        let kind = if room.has_css_class("page") || room.parent().is_some_and(|p| p.css_name() == "preferencespage") {
            "trang"
        } else {
            "khung"
        };
        return Some((kind, format!("{:.0} {:.0}", tall.upper(), tall.page_size())));
    }
    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
        let name = button.label().map_or_else(tip, String::from);
        return Some(("nút", if name.is_empty() { words(widget) } else { name }));
    }
    match widget.css_name().as_str() {
        "switch" | "scale" | "checkbutton" | "dropdown" => Some(("chỉnh", tip())),
        "toggle" => Some(("thẻ", words(widget))),
        "row" => Some(("mục", words(widget))),
        "flowboxchild" => Some(("ô", tip())),
        _ => None,
    }
}

fn value(widget: &gtk::Widget) -> Option<String> {
    if let Some(switch) = widget.downcast_ref::<gtk::Switch>() {
        return Some(if switch.is_active() { "bật" } else { "tắt" }.into());
    }
    if let Some(scale) = widget.downcast_ref::<gtk::Scale>() {
        return Some(format!("{:.0}", scale.value()));
    }
    if let Some(choice) = widget.downcast_ref::<adw::ComboRow>() {
        return choice.selected_item().and_downcast::<gtk::StringObject>().map(|text| text.string().into());
    }
    let chosen = widget.css_name() == "toggle" && widget.state_flags().contains(gtk::StateFlags::CHECKED);
    chosen.then(|| words(widget))
}

fn words(widget: &gtk::Widget) -> String {
    let own = widget.downcast_ref::<gtk::Label>().map(|label| label.text().to_string());
    let mut parts: Vec<String> = own.into_iter().filter(|text| !text.is_empty()).collect();
    let mut child = widget.first_child();
    while let Some(here) = child {
        parts.push(words(&here));
        child = here.next_sibling();
    }
    parts.retain(|part| !part.is_empty());
    parts.join(" ")
}
