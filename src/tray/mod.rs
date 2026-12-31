pub mod bus;
pub mod look;
pub mod menu;

use menu::Entry;
use std::{collections::HashMap, sync::Arc};
use tiny_skia::Pixmap;
use zbus::OwnedVariant;

pub type Facts = HashMap<String, OwnedVariant>;

const ITEM_PATH: &str = "/StatusNotifierItem";
const FCITX: &str = "Fcitx";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub owner: String,
    pub path: String,
}

impl Address {
    pub fn of(service: &str, sender: &str) -> Self {
        let (owner, path) = match service.find('/') {
            Some(0) => (sender, service),
            Some(place) => service.split_at(place),
            None => (service, ITEM_PATH),
        };
        Self { owner: owner.to_owned(), path: path.to_owned() }
    }

    pub fn key(&self) -> String {
        format!("{}{}", self.owner, self.path)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Guest {
    pub key: String,
    pub name: String,
    pub title: String,
    pub look: Option<Arc<Pixmap>>,
    pub calls: bool,
    pub only_menu: bool,
    pub menu: Option<String>,
}

pub(crate) fn told<T: TryFrom<OwnedVariant>>(facts: &Facts, key: &str) -> Option<T> {
    T::try_from(facts.get(key)?.clone()).ok()
}

impl Guest {
    pub fn of(key: &str, facts: &Facts) -> Option<Self> {
        let words = |key: &str| told::<String>(facts, key).unwrap_or_default();
        let status = words("Status");
        let path =
            told::<zbus::OwnedObjectPath>(facts, "Menu").map(|path| path.to_string()).or_else(|| told(facts, "Menu"));
        (status != "Passive").then(|| Self {
            key: key.to_owned(),
            name: words("Id"),
            title: words("Title"),
            look: None,
            calls: status == "NeedsAttention",
            only_menu: told(facts, "ItemIsMenu").unwrap_or(false),
            menu: path.filter(|path| path.len() > 1 && path != "/NO_DBUSMENU"),
        })
    }

    pub fn is_typing(&self) -> bool {
        self.name == FCITX
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub key: String,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Main,
    Second,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    Dress { shown: bool, theme: String },
    Press(String, Press),
    Turn(String, i32),
    Menu(String, i32),
    Choose { key: String, id: i32, opens: bool },
    Closed(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::Variant;

    pub fn facts(list: &[(&str, Variant<'static>)]) -> Facts {
        list.iter().map(|(key, value)| ((*key).to_owned(), value.try_to_owned().unwrap())).collect()
    }

    #[test]
    fn an_app_may_give_its_name_its_path_or_both() {
        let address = |service| Address::of(service, ":1.9").key();
        assert_eq!(address("org.kde.StatusNotifierItem-7-1"), "org.kde.StatusNotifierItem-7-1/StatusNotifierItem");
        assert_eq!(address("/org/ayatana/NotificationItem/a"), ":1.9/org/ayatana/NotificationItem/a");
        assert_eq!(address(":1.4/Item"), ":1.4/Item");
        let key = address("/org/ayatana/NotificationItem/a");
        assert_eq!(Address::of(&key, "").key(), key);
    }

    #[test]
    fn an_app_that_rests_is_not_shown_and_one_that_calls_is_marked() {
        let guest = |status: &'static str| {
            Guest::of(":1.9/a", &facts(&[("Id", "chat".into()), ("Status", status.into()), ("Menu", "/menu".into())]))
        };
        assert_eq!(guest("Passive"), None);
        let calling = guest("NeedsAttention").unwrap();
        assert!(calling.calls && !calling.only_menu && calling.name == "chat");
        assert_eq!(calling.menu.as_deref(), Some("/menu"));
        assert!(!guest("Active").unwrap().calls);
    }

    #[test]
    fn a_menu_that_is_not_there_is_not_offered() {
        let menu = |path: &'static str| Guest::of("a/b", &facts(&[("Menu", path.into())])).unwrap().menu;
        assert_eq!([menu("/"), menu("/NO_DBUSMENU"), menu("")], [None, None, None]);
        assert!(menu("/MenuBar").is_some());
    }
}
