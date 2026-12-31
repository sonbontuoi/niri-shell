use adw::{prelude::*, subclass::prelude::*};
use gtk::{gio, glib};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct App;

    #[glib::object_subclass]
    impl ObjectSubclass for App {
        const NAME: &'static str = "NiriShellApp";
        type Type = super::App;
        type ParentType = adw::Application;
    }

    impl ObjectImpl for App {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().set_resource_base_path(None);
        }
    }

    impl ApplicationImpl for App {
        fn startup(&self) {
            if let Err(error) = adw::init() {
                eprintln!("{error}");
            }
            self.parent_startup();
        }
    }

    impl GtkApplicationImpl for App {}
    impl AdwApplicationImpl for App {}
}

glib::wrapper! {
    pub struct App(ObjectSubclass<imp::App>)
        @extends adw::Application, gtk::Application, gio::Application,
        @implements gio::ActionGroup, gio::ActionMap;
}

pub fn app(id: &str, flags: gio::ApplicationFlags) -> adw::Application {
    glib::Object::builder::<App>().property("application-id", id).property("flags", flags).build().upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_adds_no_icon_path_that_would_make_gtk_read_every_icon_again() {
        let app = app("dev.NiriShell.Thu", gio::ApplicationFlags::empty());
        assert_eq!(app.resource_base_path(), None);
    }
}
