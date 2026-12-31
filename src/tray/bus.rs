use super::{
    Address, Facts, Guest, Menu, Order, Press,
    look::Shelf,
    menu::{self, Node},
};
use crate::{
    ears::{Ears, look, went_silent},
    line::Line,
    status::News,
};
use std::{
    future::poll_fn,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    task::Poll,
    thread::sleep,
    time::Duration,
};
use zbus::{
    Connection, MatchRule, Message, Proxy, Variant, connection::Builder, fdo::DBusProxy, interface, message::Type,
    object_server::SignalEmitter,
};

pub const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const PATIENCE: Duration = Duration::from_millis(1500);
const AGAIN: Duration = Duration::from_secs(10);

type Tell<'a> = &'a dyn Fn(News) -> bool;

#[derive(Clone, Default)]
struct Watcher {
    keys: Arc<Mutex<Vec<String>>>,
    shown: Arc<AtomicBool>,
}

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    fn register_status_notifier_item(&self, _service: &str) {}

    fn register_status_notifier_host(&self, _service: &str) {}

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.keys.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        self.shown.load(Ordering::Relaxed)
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(emitter: &SignalEmitter<'_>, key: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(emitter: &SignalEmitter<'_>, key: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

struct Held {
    address: Address,
    sender: String,
    guest: Option<Guest>,
}

struct Desk<'a> {
    bus: Connection,
    emitter: SignalEmitter<'a>,
    watcher: Watcher,
    shelf: &'a mut Shelf,
    held: Vec<Held>,
    open: Option<String>,
    tell: Tell<'a>,
}

enum Wake {
    Order(Order),
    News(Vec<Message>),
}

pub fn listen(orders: &Line<Order>, mut shelf: Shelf, tell: Tell) {
    let watcher = Watcher::default();
    loop {
        match zbus::block_on(serve(orders, &watcher, &mut shelf, tell)) {
            Ok(()) => return,
            Err(error) => eprintln!("lost the tray: {error}"),
        }
        sleep(AGAIN);
    }
}

async fn serve(orders: &Line<Order>, watcher: &Watcher, shelf: &mut Shelf, tell: Tell<'_>) -> zbus::Result<()> {
    let signals = || MatchRule::builder().msg_type(Type::Signal);
    let gone = signals().interface("org.freedesktop.DBus").member("NameOwnerChanged").arg(2, "");
    let rules = vec![gone.build()?, signals().interface(ITEM).build()?, signals().interface(MENU).build()?];
    let mut ears = Ears::open(|| Builder::session().method_timeout(PATIENCE), rules).await?;
    ears.hear.object_server().at(WATCHER_PATH, watcher.clone()).await?;
    ears.hear.request_name(WATCHER).await?;

    let emitter = SignalEmitter::new(&ears.hear, WATCHER_PATH)?.into_owned();
    let (bus, watcher) = (ears.ask.clone(), watcher.clone());
    let mut desk = Desk { bus, emitter, watcher, shelf, held: Vec::new(), open: None, tell };
    let mut last = Vec::new();
    loop {
        let on = match wake(orders, &mut ears).await? {
            Wake::Order(order) => desk.obey(order).await?,
            Wake::News(heard) => {
                let mut on = true;
                for message in &heard {
                    on &= desk.hear(message).await?;
                }
                on
            }
        };
        let now = desk.guests();
        if !on || (now != last && !tell(News::Tray(now.clone()))) {
            return Ok(());
        }
        last = now;
    }
}

async fn wake(orders: &Line<Order>, ears: &mut Ears) -> zbus::Result<Wake> {
    poll_fn(|cx| match orders.poll(cx) {
        Poll::Ready(order) => Poll::Ready(Ok(Wake::Order(order))),
        Poll::Pending => ears.poll(cx).map(|heard| heard.map(Wake::News)),
    })
    .await
}

fn cannot(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::MethodError(..) | zbus::Error::FDO(_)) && !went_silent(error)
}

impl Desk<'_> {
    fn guests(&self) -> Vec<Guest> {
        let shown = self.watcher.shown.load(Ordering::Relaxed);
        self.held.iter().filter(|_| shown).filter_map(|held| held.guest.clone()).collect()
    }

    fn known(&self, key: &str) -> Option<&Held> {
        self.held.iter().find(|held| held.address.key() == key)
    }

    fn write_keys(&self) {
        let keys = self.held.iter().map(|held| held.address.key()).collect();
        *self.watcher.keys.lock().unwrap_or_else(PoisonError::into_inner) = keys;
    }

    async fn hear(&mut self, message: &Message) -> zbus::Result<bool> {
        let header = message.header();
        let (Some(member), Some(sender)) = (header.member(), header.sender()) else { return Ok(true) };
        let from = header.interface().map_or("", |name| name.as_str());
        match (from, member.as_str()) {
            (WATCHER, "RegisterStatusNotifierItem") => {
                if let Ok(service) = message.body().deserialize::<&str>() {
                    self.welcome(service, sender.as_str()).await?;
                }
            }
            (_, "NameOwnerChanged") => {
                if let Ok((name, _, "")) = message.body().deserialize::<(&str, &str, &str)>() {
                    self.see_off(name).await?;
                }
            }
            (ITEM, _) => {
                for place in 0..self.held.len() {
                    if self.held[place].sender == sender.as_str() {
                        self.held[place].guest = self.read(&self.held[place].address).await;
                    }
                }
            }
            (MENU, _) => {
                let open = self.open.as_deref().and_then(|key| self.known(key));
                if let Some(held) = open.filter(|held| held.sender == sender.as_str()) {
                    return Ok(self.show_menu(&held.address.key(), None).await);
                }
            }
            _ => {}
        }
        Ok(true)
    }

    async fn welcome(&mut self, service: &str, sender: &str) -> zbus::Result<()> {
        let address = Address::of(service, sender);
        let key = address.key();
        let guest = self.read(&address).await;
        self.held.retain(|held| held.address != address);
        self.held.push(Held { address, sender: sender.to_owned(), guest });
        self.write_keys();
        Watcher::status_notifier_item_registered(&self.emitter, &key).await
    }

    async fn see_off(&mut self, name: &str) -> zbus::Result<()> {
        let leaves = |held: &Held| held.sender == name || held.address.owner == name;
        let gone: Vec<String> = self.held.iter().filter(|held| leaves(held)).map(|held| held.address.key()).collect();
        self.held.retain(|held| !leaves(held));
        self.write_keys();
        for key in gone {
            Watcher::status_notifier_item_unregistered(&self.emitter, &key).await?;
        }
        Ok(())
    }

    async fn read(&self, address: &Address) -> Option<Guest> {
        let (owner, path) = (address.owner.as_str(), address.path.as_str());
        let item = look(&self.bus, owner, path, "org.freedesktop.DBus.Properties").await.ok()?;
        let facts: Facts = item.call("GetAll", &(ITEM,)).await.ok()?;
        let mut guest = Guest::of(&address.key(), &facts)?;
        guest.look = self.shelf.look(&facts, guest.calls).map(Arc::new);
        Some(guest)
    }

    async fn obey(&mut self, order: Order) -> zbus::Result<bool> {
        match order {
            Order::Dress { shown, theme } => self.dress(shown, theme).await.map(|()| true),
            Order::Press(key, press) => Ok(self.press(&key, press).await),
            Order::Turn(key, distance) => {
                if let Some(item) = self.item(&key).await {
                    let _ = item.call_method("Scroll", &(distance, "vertical")).await;
                }
                Ok(true)
            }
            Order::Menu(key, node) => Ok(self.show_menu(&key, Some(node)).await),
            Order::Choose { key, id, opens } => {
                self.tell_menu(&key, id, "clicked").await;
                Ok(!opens || self.called(&key).await)
            }
            Order::Closed(key) => {
                self.open = None;
                self.tell_menu(&key, 0, "closed").await;
                Ok(true)
            }
        }
    }

    async fn dress(&mut self, shown: bool, theme: String) -> zbus::Result<()> {
        self.shelf.theme = theme;
        for place in 0..self.held.len() {
            self.held[place].guest = self.read(&self.held[place].address).await;
        }
        if self.watcher.shown.swap(shown, Ordering::Relaxed) != shown {
            self.watcher.is_status_notifier_host_registered_changed(&self.emitter).await?;
            if shown {
                Watcher::status_notifier_host_registered(&self.emitter).await?;
            }
        }
        Ok(())
    }

    async fn item(&self, key: &str) -> Option<Proxy<'_>> {
        let address = &self.known(key)?.address;
        look(&self.bus, address.owner.as_str(), address.path.as_str(), ITEM).await.ok()
    }

    async fn menu(&self, key: &str) -> Option<Proxy<'_>> {
        let held = self.known(key)?;
        let path = held.guest.as_ref()?.menu.as_deref()?;
        look(&self.bus, held.address.owner.as_str(), path, MENU).await.ok()
    }

    async fn press(&mut self, key: &str, press: Press) -> bool {
        let Some(item) = self.item(key).await else { return true };
        let name = if press == Press::Main { "Activate" } else { "SecondaryActivate" };
        let done = item.call_method(name, &(0i32, 0i32)).await;
        match (press, done) {
            (Press::Main, Ok(_)) => self.called(key).await,
            (Press::Main, Err(error)) if cannot(&error) => self.show_menu(key, Some(0)).await,
            _ => true,
        }
    }

    async fn called(&self, key: &str) -> bool {
        let Some(held) = self.known(key) else { return true };
        let pid = match (DBusProxy::new(&self.bus).await, held.sender.as_str().try_into()) {
            (Ok(daemon), Ok(name)) => daemon.get_connection_unix_process_id(name).await.ok(),
            _ => None,
        };
        (self.tell)(News::Called { key: key.to_owned(), pid })
    }

    async fn tell_menu(&self, key: &str, id: i32, what: &str) {
        if let Some(menu) = self.menu(key).await {
            let _ = menu.call_method("Event", &(id, what, Variant::from(0i32), 0u32)).await;
        }
    }

    async fn show_menu(&mut self, key: &str, node: Option<i32>) -> bool {
        let entries = match self.menu(key).await {
            Some(menu) => {
                if let Some(node) = node {
                    let _ = menu.call_method("AboutToShow", &(node,)).await;
                }
                let layout = menu.call::<_, _, (u32, Node)>("GetLayout", &(0i32, -1i32, Vec::<&str>::new())).await;
                layout.map(|(_, root)| menu::entries(root)).unwrap_or_default()
            }
            None => Vec::new(),
        };
        if let Some(node) = node.filter(|_| !entries.is_empty()) {
            self.open = Some(key.to_owned());
            self.tell_menu(key, node, "opened").await;
        }
        (self.tell)(News::Menu(Menu { key: key.to_owned(), entries }))
    }
}
