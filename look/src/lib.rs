mod app;
mod pill;
mod window;

pub use app::app;
pub use window::Window;

use gtk::gdk;

pub fn dress(css: &str) {
    let Some(display) = gdk::Display::default() else { return };
    for css in [include_str!("style.css"), css] {
        let styles = gtk::CssProvider::new();
        styles.load_from_string(css);
        gtk::style_context_add_provider_for_display(&display, &styles, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}
