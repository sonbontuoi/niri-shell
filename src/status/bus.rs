use super::{Battery, Blue, Cable, Link, Net, News};
use crate::{
    ears::{Ears, look, went_silent},
    system::power::{self, Mode},
};
use std::{collections::HashMap, thread::sleep, time::Duration};
use zbus::{
    Connection, MatchRule, Message, OwnedObjectPath, OwnedVariant, Proxy, connection::Builder, fdo::DBusProxy,
    message::Type,
};

const NETWORK: &str = "org.freedesktop.NetworkManager";
const NETWORK_PATH: &str = "/org/freedesktop/NetworkManager";
const POWER: &str = "org.freedesktop.UPower";
const POWER_PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const KEYS_PATH: &str = "/org/freedesktop/UPower/KbdBacklight";
const KEYS: &str = "org.freedesktop.UPower.KbdBacklight";
const WIRELESS: &str = "802-11-wireless";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const NOTHING: Net = Net { link: Link::Offline, wifi: None, spot: None, cable: None };
const BLUEZ: &str = "org.bluez";
const AGAIN: Duration = Duration::from_secs(10);
const PATIENCE: Duration = Duration::from_secs(5);

type Tell<'a> = &'a dyn Fn(News) -> bool;
type Managed = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedVariant>>>;

pub fn listen(tell: Tell) {
    loop {
        match zbus::block_on(follow(tell)) {
            Ok(()) => return,
            Err(error) => eprintln!("lost the system bus: {error}"),
        }
        sleep(AGAIN);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum About {
    Network,
    Power,
    Bluetooth,
    Mode,
}

const ALL: [About; 4] = [About::Network, About::Power, About::Bluetooth, About::Mode];

impl About {
    fn of(path: &str) -> Option<Self> {
        let places = [
            (NETWORK_PATH, Self::Network),
            (POWER_PATH, Self::Power),
            ("/org/bluez", Self::Bluetooth),
            (power::PATH, Self::Mode),
        ];
        places.into_iter().find(|(place, _)| path.starts_with(place)).map(|(_, about)| about)
    }

    async fn read(self, bus: &Connection) -> zbus::Result<News> {
        let read = match self {
            Self::Network => network(bus).await.map(News::Net),
            Self::Power => battery(bus).await.map(News::Battery),
            Self::Bluetooth => bluetooth(bus).await.map(News::Blue),
            Self::Mode => mode(bus).await.map(News::Mode),
        };
        match read {
            Err(error) if went_silent(&error) => Err(error),
            read => Ok(read.unwrap_or_else(|_| self.nothing())),
        }
    }

    fn nothing(self) -> News {
        match self {
            Self::Network => News::Net(NOTHING),
            Self::Power => News::Battery(None),
            Self::Bluetooth => News::Blue(None),
            Self::Mode => News::Mode(None),
        }
    }
}

async fn follow(tell: Tell<'_>) -> zbus::Result<()> {
    let changes = || MatchRule::builder().msg_type(Type::Signal).interface("org.freedesktop.DBus.Properties");
    let mut rules = Vec::new();
    for path in [NETWORK_PATH, POWER_PATH, power::PATH] {
        rules.push(changes().path(path).build()?);
    }
    for path in ["/org/freedesktop/NetworkManager/AccessPoint", "/org/bluez"] {
        rules.push(changes().path_namespace(path).build()?);
    }
    rules.push(changes().path_namespace("/org/freedesktop/NetworkManager/Devices").arg(0, DEVICE).build()?);
    let pressed = MatchRule::builder().msg_type(Type::Signal).interface(KEYS).member("BrightnessChangedWithSource");
    rules.push(pressed.path_namespace(KEYS_PATH).build()?);
    let mut ears = Ears::open(|| Builder::system().method_timeout(PATIENCE), rules).await?;

    let mut last: [Option<News>; ALL.len()] = Default::default();
    let mut stale = [true; ALL.len()];
    loop {
        for about in ALL.into_iter().filter(|about| stale[*about as usize]) {
            let news = Some(about.read(&ears.ask).await?);
            let old = &mut last[about as usize];
            if *old != news {
                old.clone_from(&news);
                if news.is_some_and(|news| !tell(news)) {
                    return Ok(());
                }
            }
        }
        let heard = ears.news().await?;
        stale = [false; ALL.len()];
        for message in &heard {
            if let Some(about) = message.header().path().and_then(|path| About::of(path.as_str())) {
                stale[about as usize] = true;
            }
        }
        if let Some(level) = heard.iter().rev().find_map(pressed_to)
            && let Ok(percent) = keys(&ears.ask, level).await
            && !tell(News::Keys(percent))
        {
            return Ok(());
        }
    }
}

fn pressed_to(message: &Message) -> Option<i32> {
    message.header().interface().filter(|name| *name == KEYS)?;
    let (level, source) = message.body().deserialize::<(i32, String)>().ok()?;
    (source == "internal").then_some(level)
}

async fn keys(bus: &Connection, level: i32) -> zbus::Result<u32> {
    let most: i32 = look(bus, POWER, KEYS_PATH, KEYS).await?.call("GetMaxBrightness", &()).await?;
    Ok((level.max(0) * 100 / most.max(1)).min(100) as u32)
}

async fn network(bus: &Connection) -> zbus::Result<Net> {
    let manager = look(bus, NETWORK, NETWORK_PATH, NETWORK).await?;
    let kind: String = manager.get_property("PrimaryConnectionType").await?;
    let connectivity: u32 = manager.get_property("Connectivity").await?;
    let strength = if kind == WIRELESS { strength(bus, &manager).await.ok() } else { None };
    let on: bool = manager.get_property("WirelessEnabled").await?;
    let spot = if on { spot(bus, &manager).await.unwrap_or(None) } else { None };
    let link = Link::of(&kind, connectivity, strength);
    Ok(Net { link, wifi: has_wifi().then_some(on), spot, cable: cable(bus, &manager).await.unwrap_or(None) })
}

async fn cable(bus: &Connection, manager: &Proxy<'_>) -> zbus::Result<Option<Cable>> {
    let mut ports = Vec::new();
    for path in manager.get_property::<Vec<OwnedObjectPath>>("Devices").await? {
        let port = look(bus, NETWORK, path.as_str(), DEVICE).await?;
        let kind: u32 = port.get_property("DeviceType").await?;
        ports.push((kind, port.get_property("State").await?, port.get_property("Interface").await?));
    }
    Ok(Cable::among(ports))
}

fn has_wifi() -> bool {
    let cards = std::fs::read_dir("/sys/class/net").into_iter().flatten().flatten();
    cards.into_iter().any(|card| card.path().join("wireless").exists())
}

async fn spot(bus: &Connection, manager: &Proxy<'_>) -> zbus::Result<Option<String>> {
    let active: Vec<OwnedObjectPath> = manager.get_property("ActiveConnections").await?;
    for path in active {
        let one = look(bus, NETWORK, path.as_str(), ACTIVE).await?;
        if one.get_property::<String>("Type").await? == WIRELESS {
            return Ok(Some(one.get_property("Id").await?));
        }
    }
    Ok(None)
}

async fn mode(bus: &Connection) -> zbus::Result<Option<Mode>> {
    if !DBusProxy::new(bus).await?.name_has_owner(power::SERVICE.try_into()?).await? {
        return Ok(None);
    }
    let platform = look(bus, power::SERVICE, power::PATH, power::INTERFACE).await?;
    Ok(Mode::of(platform.get_property("PlatformProfile").await?))
}

async fn strength(bus: &Connection, manager: &Proxy<'_>) -> zbus::Result<u8> {
    let active: OwnedObjectPath = manager.get_property("PrimaryConnection").await?;
    let active = look(bus, NETWORK, active.as_str(), ACTIVE).await?;
    let spot: OwnedObjectPath = active.get_property("SpecificObject").await?;
    let spot = look(bus, NETWORK, spot.as_str(), "org.freedesktop.NetworkManager.AccessPoint").await?;
    spot.get_property("Strength").await
}

async fn battery(bus: &Connection) -> zbus::Result<Option<Battery>> {
    let device = look(bus, POWER, POWER_PATH, "org.freedesktop.UPower.Device").await?;
    let present: bool = device.get_property("IsPresent").await?;
    let percent: f64 = device.get_property("Percentage").await?;
    Ok(Battery::of(present, percent, device.get_property("State").await?))
}

async fn bluetooth(bus: &Connection) -> zbus::Result<Option<Blue>> {
    if !DBusProxy::new(bus).await?.name_has_owner(BLUEZ.try_into()?).await? {
        return Ok(None);
    }
    let objects = look(bus, BLUEZ, "/", "org.freedesktop.DBus.ObjectManager").await?;
    let managed: Managed = objects.call("GetManagedObjects", &()).await?;
    let is = |facts: &HashMap<String, OwnedVariant>, name: &str| {
        facts.get(name).is_some_and(|value| bool::try_from(value.clone()).unwrap_or(false))
    };
    let mut radios = managed.values().filter_map(|facts| facts.get("org.bluez.Adapter1")).peekable();
    if radios.peek().is_none() {
        return Ok(None);
    }
    let on = radios.any(|radio| is(radio, "Powered"));
    let devices = managed.values().filter_map(|facts| facts.get("org.bluez.Device1"));
    let name = |device: &HashMap<String, OwnedVariant>| String::try_from(device.get("Alias")?.clone()).ok();
    let mut connected: Vec<String> = devices.filter(|device| is(device, "Connected")).filter_map(name).collect();
    connected.sort();
    Ok(Some(Blue { on, connected }))
}
