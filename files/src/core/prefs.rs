use super::{
    columns::{self, Column},
    order::{By, Order},
    save,
};
use gtk::glib;
use std::path::Path;

const GROUP: &str = "files";
pub const GRID_SIZES: [i32; 5] = [48, 64, 96, 168, 256];
pub const LIST_SIZES: [i32; 4] = [16, 32, 48, 64];

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub grid: bool,
    pub grid_zoom: usize,
    pub list_zoom: usize,
    pub hidden: bool,
    pub folders_first: bool,
    pub single_click: bool,
    pub thumbnails: bool,
    pub deep_search: bool,
    pub link: bool,
    pub delete: bool,
    pub by: By,
    pub back: bool,
    pub columns: Vec<Column>,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            grid: true,
            grid_zoom: 1,
            list_zoom: 1,
            hidden: false,
            folders_first: false,
            single_click: false,
            thumbnails: true,
            deep_search: true,
            link: false,
            delete: false,
            by: By::Name,
            back: false,
            columns: columns::USUAL.to_vec(),
            width: 890,
            height: 550,
            maximized: false,
        }
    }
}

impl Prefs {
    pub fn load(path: &Path) -> Self {
        let file = glib::KeyFile::new();
        let _ = file.load_from_file(path, glib::KeyFileFlags::NONE);
        let usual = Self::default();
        let flag = |key, usual| file.boolean(GROUP, key).unwrap_or(usual);
        let within = |key, range: std::ops::Range<i32>, usual| {
            file.integer(GROUP, key).ok().filter(|value| range.contains(value)).unwrap_or(usual)
        };
        let zoom = |key, sizes: usize, usual: usize| within(key, 0..sizes as i32, usual as i32) as usize;
        let sort = file.string(GROUP, "sort").ok().and_then(|word| Order::parse(&word));
        let (by, back) = sort.unwrap_or((usual.by, usual.back));
        Self {
            grid: flag("grid", usual.grid),
            grid_zoom: zoom("grid_zoom", GRID_SIZES.len(), usual.grid_zoom),
            list_zoom: zoom("list_zoom", LIST_SIZES.len(), usual.list_zoom),
            hidden: flag("hidden", usual.hidden),
            folders_first: flag("folders_first", usual.folders_first),
            single_click: flag("single_click", usual.single_click),
            thumbnails: flag("thumbnails", usual.thumbnails),
            deep_search: flag("deep_search", usual.deep_search),
            link: flag("link", usual.link),
            delete: flag("delete", usual.delete),
            by,
            back,
            columns: file.string(GROUP, "columns").map_or(usual.columns, |text| columns::read(&text)),
            width: within("width", 360..20000, usual.width),
            height: within("height", 200..20000, usual.height),
            maximized: flag("maximized", usual.maximized),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), glib::Error> {
        let file = glib::KeyFile::new();
        let flags = [
            ("grid", self.grid),
            ("hidden", self.hidden),
            ("folders_first", self.folders_first),
            ("single_click", self.single_click),
            ("thumbnails", self.thumbnails),
            ("deep_search", self.deep_search),
            ("link", self.link),
            ("delete", self.delete),
            ("maximized", self.maximized),
        ];
        flags.iter().for_each(|(key, on)| file.set_boolean(GROUP, key, *on));
        let numbers = [
            ("grid_zoom", self.grid_zoom as i32),
            ("list_zoom", self.list_zoom as i32),
            ("width", self.width),
            ("height", self.height),
        ];
        numbers.iter().for_each(|(key, value)| file.set_integer(GROUP, key, *value));
        file.set_string(GROUP, "sort", self.order().word());
        file.set_string(GROUP, "columns", &columns::write(&self.columns));
        save(path, &file.to_data())
    }

    pub fn order(&self) -> Order {
        Order { by: self.by, back: self.back, folders_first: self.folders_first }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scratch::Scratch;

    #[test]
    fn saves_and_loads_everything() {
        let scratch = Scratch::new();
        let path = scratch.at("config/niri-shell/files.ini");
        assert_eq!(Prefs::load(&path), Prefs::default());
        let mine = Prefs {
            grid: false,
            grid_zoom: 3,
            list_zoom: 0,
            hidden: true,
            folders_first: true,
            single_click: true,
            thumbnails: false,
            deep_search: false,
            link: true,
            delete: true,
            by: By::Modified,
            back: true,
            columns: vec![Column::Kind],
            width: 1200,
            height: 700,
            maximized: true,
        };
        mine.save(&path).unwrap();
        assert_eq!(Prefs::load(&path), mine);
    }

    #[test]
    fn nonsense_falls_back_to_defaults() {
        let scratch = Scratch::new();
        scratch.write("files.ini", "[files]\ngrid_zoom=99\nwidth=-5\nsort=lung-tung\ngrid=maybe\n");
        assert_eq!(Prefs::load(&scratch.at("files.ini")), Prefs::default());
    }
}
