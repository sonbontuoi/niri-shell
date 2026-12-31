use super::{Words, ask, tell, tied, words};
use niri_shell_tongue::say;
use serde::Deserialize;
use std::{collections::BTreeMap, thread::sleep, time::Duration};

const HDMI_PLUGS: [u32; 8] = [3, 7, 8, 9, 10, 11, 12, 13];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Output,
    Input,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Device {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub node: Option<String>,
    pub echo: Option<String>,
    pub volume: u32,
    pub muted: bool,
    pub chosen: bool,
    port: Option<String>,
    profile: Option<[String; 2]>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sound {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
}

type Facts = BTreeMap<String, String>;

#[derive(Deserialize)]
struct Info {
    default_sink_name: String,
    default_source_name: String,
}

#[derive(Deserialize)]
struct Node {
    name: String,
    description: String,
    mute: bool,
    volume: BTreeMap<String, Level>,
    active_port: Option<String>,
    #[serde(default)]
    ports: Vec<NodePort>,
    #[serde(default)]
    monitor_source: String,
    #[serde(default)]
    properties: Facts,
}

#[derive(Deserialize)]
struct Level {
    value_percent: String,
}

#[derive(Deserialize)]
struct NodePort {
    name: String,
}

#[derive(Deserialize)]
struct Card {
    index: u32,
    name: String,
    properties: Facts,
    profiles: BTreeMap<String, Profile>,
    ports: BTreeMap<String, Port>,
}

#[derive(Deserialize)]
struct Profile {
    priority: u32,
    available: bool,
}

#[derive(Deserialize)]
struct Port {
    description: String,
    #[serde(rename = "type")]
    kind: String,
    availability: String,
    properties: Facts,
    profiles: Vec<String>,
}

pub fn read() -> Option<Sound> {
    let list = |what: &[&str]| ask(&[&["pactl", "-f", "json"], what].concat());
    let cards = list(&["list", "cards"]).unwrap_or_default();
    parse(&list(&["info"])?, &list(&["list", "sinks"])?, &list(&["list", "sources"])?, &cards, plug)
}

fn plug(card: &str, port: &str) -> Option<&'static str> {
    let device = HDMI_PLUGS.get(port.strip_prefix("hdmi-output-")?.parse::<usize>().ok()?)?;
    connector(&ask(&["amixer", "-c", card, "cget", &format!("iface=PCM,name=ELD,device={device}")])?)
}

pub fn connector(eld: &str) -> Option<&'static str> {
    let kind = eld.split_once(": values=")?.1.split(',').nth(5)?;
    let kind = u8::from_str_radix(kind.trim().strip_prefix("0x")?, 16).ok()?;
    match kind >> 2 & 3 {
        0 => Some("HDMI"),
        1 => Some("DisplayPort"),
        _ => None,
    }
}

type Plug = fn(&str, &str) -> Option<&'static str>;

pub fn parse(info: &str, sinks: &str, sources: &str, cards: &str, plug: Plug) -> Option<Sound> {
    let info: Info = serde_json::from_str(info).ok()?;
    let sinks: Vec<Node> = serde_json::from_str(sinks).ok()?;
    let mut sources: Vec<Node> = serde_json::from_str(sources).ok()?;
    sources.retain(|source| sinks.iter().all(|sink| sink.monitor_source != source.name));
    let mut cards: Vec<Card> = serde_json::from_str(cards).unwrap_or_default();
    cards.sort_by_key(|card| card.index);
    Some(Sound {
        outputs: devices(Kind::Output, &sinks, &cards, &info.default_sink_name, plug),
        inputs: devices(Kind::Input, &sources, &cards, &info.default_source_name, plug),
    })
}

fn devices(kind: Kind, nodes: &[Node], cards: &[Card], default: &str, plug: Plug) -> Vec<Device> {
    let mut list = Vec::new();
    let mut plugged = Vec::new();
    for card in cards {
        for (name, port) in card.ports.iter().filter(|(name, _)| name.contains("input") == (kind == Kind::Input)) {
            let node = nodes.iter().find(|node| node.has(card, name));
            let active = node.is_some_and(|node| node.active_port.as_ref() == Some(name));
            plugged.extend(node.map(|node| node.name.as_str()));
            let profile = card.best_profile(port);
            let reachable = node.is_some() || profile.is_some();
            if !active && (port.availability == "not available" || !reachable) {
                continue;
            }
            let (title, detail) = card.describe(name, port, plug);
            let blank = Device {
                port: Some(name.clone()),
                profile: profile.map(|profile| [card.name.clone(), profile.clone()]),
                ..Device::named(format!("{}/{name}", card.name), title, detail)
            };
            list.push(match node {
                Some(node) => node.fill(blank, active && node.name == default),
                None => blank,
            });
        }
    }
    for node in nodes.iter().filter(|node| !plugged.contains(&node.name.as_str())) {
        let blank = Device::named(node.name.clone(), node.description.clone(), String::new());
        list.push(node.fill(blank, node.name == default));
    }
    list
}

impl Device {
    fn named(id: String, title: String, detail: String) -> Self {
        Self { id, title, detail, ..Self::default() }
    }
}

impl Node {
    fn has(&self, card: &Card, port: &str) -> bool {
        self.properties.get("device.id") == card.properties.get("object.id")
            && self.ports.iter().any(|p| p.name == port)
    }

    fn fill(&self, device: Device, chosen: bool) -> Device {
        let levels = self.volume.values().filter_map(|level| level.value_percent.trim_end_matches('%').parse().ok());
        let echo = if self.monitor_source.is_empty() { &self.name } else { &self.monitor_source };
        Device {
            node: Some(self.name.clone()),
            echo: Some(echo.clone()),
            volume: levels.max().unwrap_or(0),
            muted: self.mute,
            chosen,
            ..device
        }
    }
}

impl Card {
    fn best_profile<'a>(&self, port: &'a Port) -> Option<&'a String> {
        let usable = port.profiles.iter().filter_map(|name| Some((name, self.profiles.get(name)?)));
        usable
            .filter(|(_, profile)| profile.available)
            .max_by_key(|(_, profile)| profile.priority)
            .map(|(name, _)| name)
    }

    fn describe(&self, name: &str, port: &Port, plug: Plug) -> (String, String) {
        let fact = |key: &str| self.properties.get(key).cloned().unwrap_or_default();
        let (card, place) = (fact("device.description"), port.description.clone());
        if port.kind == "HDMI" {
            let screen = port.properties.get("device.product.name").cloned();
            let wire = plug(&fact("alsa.card"), name).map(str::to_owned);
            return (screen.unwrap_or_else(|| say!("Display").into()), wire.unwrap_or(place));
        }
        if fact("device.bus") == "pci" { (place, card) } else { (card, place) }
    }
}

pub fn listen() -> Words {
    tied(&["pactl", "subscribe"])
}

pub fn is_news(line: &str) -> bool {
    [" on sink #", " on source #", " on card #", " on server"].iter().any(|place| line.contains(place))
}

pub fn level(source: &str) -> Words {
    let shape = [
        "setpriv",
        "--pdeathsig",
        "TERM",
        "parec",
        "--raw",
        "--format=s16le",
        "--rate=8000",
        "--channels=1",
        "--latency-msec=30",
    ];
    words(&[&shape[..], &["--property=stream.monitor=true", &format!("--device={source}")]].concat())
}

impl Kind {
    fn order(self, what: &str, rest: &[&str]) -> Words {
        let kind = if self == Kind::Output { "sink" } else { "source" };
        words(&[&["pactl", &what.replace('_', kind)], rest].concat())
    }
}

pub fn choose(kind: Kind, device: &Device) -> Result<(), String> {
    let node = match (&device.node, &device.profile) {
        (None, Some([card, profile])) => {
            tell(&words(&["pactl", "set-card-profile", card, profile]))?;
            wait_for(kind, &device.id)
        }
        (node, _) => node.clone(),
    };
    let node = node.ok_or_else(|| say!("{} did not turn on", device.title))?;
    orders(kind, &node, device.port.as_deref()).iter().try_for_each(|order| tell(order))
}

fn wait_for(kind: Kind, id: &str) -> Option<String> {
    (0..20).find_map(|_| {
        sleep(Duration::from_millis(50));
        let now = read()?;
        let list = if kind == Kind::Output { now.outputs } else { now.inputs };
        list.into_iter().find(|device| device.id == id)?.node
    })
}

fn orders(kind: Kind, node: &str, port: Option<&str>) -> Vec<Words> {
    let port = port.map(|port| kind.order("set-_-port", &[node, port]));
    port.into_iter().chain([kind.order("set-default-_", &[node])]).collect()
}

pub fn set_volume(kind: Kind, id: &str, percent: u32) -> Words {
    kind.order("set-_-volume", &[id, &format!("{}%", percent.min(100))])
}

pub fn set_muted(kind: Kind, id: &str, muted: bool) -> Words {
    kind.order("set-_-mute", &[id, if muted { "1" } else { "0" }])
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = r#"{"default_sink_name":"pch-out","default_source_name":"pch-in"}"#;
    const CARDS: &str = r#"[
        {"index":44,"name":"pch","properties":{"device.bus":"pci","object.id":"44","device.description":"Built-in Audio"},
         "profiles":{"off":{"priority":0,"available":true},"duplex":{"priority":65,"available":true}},
         "ports":{
          "analog-output-speaker":{"description":"Speakers","type":"Speaker","availability":"availability unknown","properties":{},"profiles":["duplex"]},
          "analog-output-headphones":{"description":"Headphones","type":"Headphones","availability":"availability unknown","properties":{},"profiles":["duplex"]},
          "analog-input-internal-mic":{"description":"Internal Microphone","type":"Mic","availability":"availability unknown","properties":{},"profiles":["duplex"]},
          "hdmi-output-0":{"description":"HDMI","type":"HDMI","availability":"not available","properties":{},"profiles":["x"]}}},
        {"index":43,"name":"gpu","properties":{"device.bus":"pci","object.id":"43","alsa.card":"1","device.description":"TU117"},
         "profiles":{"stereo":{"priority":59,"available":true},"surround":{"priority":99,"available":false},"extra1":{"priority":57,"available":true},"pro":{"priority":1,"available":true}},
         "ports":{
          "hdmi-output-0":{"description":"HDMI / DisplayPort","type":"HDMI","availability":"available","properties":{"device.product.name":"LG"},"profiles":["pro","stereo","surround"]},
          "hdmi-output-1":{"description":"HDMI / DisplayPort 2","type":"HDMI","availability":"available","properties":{"device.product.name":"LG"},"profiles":["extra1"]}}},
        {"index":90,"name":"usb","properties":{"device.bus":"usb","object.id":"71","device.description":"USB DAC"},
         "profiles":{"on":{"priority":1,"available":true}},
         "ports":{"analog-output":{"description":"Analog Output","type":"Analog","availability":"availability unknown","properties":{},"profiles":["on"]}}}]"#;
    const SINKS: &str = r#"[
        {"name":"gpu-out","monitor_source":"gpu-out.monitor","description":"TU117 HDMI 2","mute":true,"volume":{"l":{"value_percent":"80%"},"r":{"value_percent":"70%"}},
         "active_port":"hdmi-output-1","ports":[{"name":"hdmi-output-1"}],"properties":{"device.id":"43"}},
        {"name":"pch-out","monitor_source":"pch-out.monitor","description":"Built-in Audio","mute":false,"volume":{"l":{"value_percent":"63%"}},
         "active_port":"analog-output-headphones","ports":[{"name":"analog-output-speaker"},{"name":"analog-output-headphones"}],"properties":{"device.id":"44"}},
        {"name":"usb-out","monitor_source":"usb-out.monitor","description":"USB DAC Analog","mute":false,"volume":{"l":{"value_percent":"9%"}},
         "active_port":"analog-output","ports":[{"name":"analog-output"}],"properties":{"device.id":"71"}},
        {"name":"virtual","monitor_source":"virtual.monitor","description":"Virtual","mute":false,"volume":{},"active_port":null,"ports":[]}]"#;
    const SOURCES: &str = r#"[
        {"name":"pch-out.monitor","description":"Monitor","monitor_source":"pch-out","mute":false,"volume":{},"active_port":null,"ports":[]},
        {"name":"pch-in","description":"Built-in Audio","monitor_source":"","mute":false,"volume":{"m":{"value_percent":"100%"}},
         "active_port":"analog-input-internal-mic","ports":[{"name":"analog-input-internal-mic"}],"properties":{"device.id":"44"}}]"#;

    fn sound() -> Sound {
        let plug = |_: &str, port: &str| Some(if port.ends_with('0') { "DisplayPort" } else { "HDMI" });
        parse(INFO, SINKS, SOURCES, CARDS, plug).unwrap()
    }

    fn output(title: &str, detail: &str) -> Device {
        sound().outputs.into_iter().find(|d| d.title == title && d.detail == detail).unwrap()
    }

    #[test]
    fn every_plug_that_works_is_a_choice() {
        let names = |list: &[Device]| -> Vec<_> { list.iter().map(|d| format!("{}|{}", d.title, d.detail)).collect() };
        assert_eq!(
            names(&sound().outputs),
            [
                "LG|DisplayPort",
                "LG|HDMI",
                "Headphones|Built-in Audio",
                "Speakers|Built-in Audio",
                "USB DAC|Analog Output",
                "Virtual|"
            ]
        );
        assert_eq!(names(&sound().inputs), ["Internal Microphone|Built-in Audio"]);
    }

    #[test]
    fn only_the_plug_in_use_is_chosen() {
        let chosen: Vec<_> = sound().outputs.into_iter().filter(|d| d.chosen).map(|d| (d.title, d.volume)).collect();
        assert_eq!(chosen, [("Headphones".to_owned(), 63)]);
        assert!(sound().inputs[0].chosen);
        let hdmi = output("LG", "HDMI");
        assert_eq!((hdmi.volume, hdmi.muted, hdmi.echo.as_deref()), (80, true, Some("gpu-out.monitor")));
        assert_eq!(sound().inputs[0].echo.as_deref(), Some("pch-in"));
    }

    #[test]
    fn plug_that_is_off_knows_the_best_way_to_turn_on() {
        let off = output("LG", "DisplayPort");
        assert_eq!((off.node, off.profile), (None, Some(["gpu".to_owned(), "stereo".to_owned()])));
        assert_eq!(output("LG", "HDMI").node.as_deref(), Some("gpu-out"));
    }

    #[test]
    fn broken_answer_is_no_answer() {
        assert_eq!(parse("", SINKS, SOURCES, CARDS, |_, _| None), None);
        let plain = parse(INFO, SINKS, SOURCES, "", |_, _| None).unwrap();
        assert_eq!((plain.outputs.len(), plain.inputs.len()), (4, 1));
        assert!(plain.outputs[1].chosen);
    }

    #[test]
    fn tells_displayport_from_hdmi() {
        let eld = |kind: &str| {
            format!(
                "numid=1\n  ; type=BYTES,access=r--v----,values=128\n  : values=0x10,0x00,0x08,0x00,0x6c,{kind},0x00\n"
            )
        };
        assert_eq!(connector(&eld("0x14")), Some("DisplayPort"));
        assert_eq!(connector(&eld("0x12")), Some("HDMI"));
        assert_eq!(connector("  ; values=0\n  : values=\n"), None);
    }

    #[test]
    fn only_devices_are_news() {
        let news = [
            "Event 'change' on sink #54",
            "Event 'new' on source #55",
            "Event 'change' on server",
            "Event 'remove' on card #3",
        ];
        assert!(news.into_iter().all(is_news));
        let noise =
            ["Event 'new' on client #80", "Event 'change' on sink-input #70", "Event 'new' on source-output #9", ""];
        assert!(!noise.into_iter().any(is_news));
    }

    #[test]
    fn tells_pactl() {
        let said = |kind, port| -> Vec<_> { orders(kind, "x", port).iter().map(|words| words.join(" ")).collect() };
        assert_eq!(said(Kind::Output, Some("p")), ["pactl set-sink-port x p", "pactl set-default-sink x"]);
        assert_eq!(said(Kind::Input, None), ["pactl set-default-source x"]);
        assert_eq!(set_volume(Kind::Output, "loa", 40).join(" "), "pactl set-sink-volume loa 40%");
        assert_eq!(set_volume(Kind::Input, "mic", 400).join(" "), "pactl set-source-volume mic 100%");
        assert_eq!(set_muted(Kind::Output, "loa", true).join(" "), "pactl set-sink-mute loa 1");
        assert!(level("loa.monitor").join(" ").contains("--property=stream.monitor=true --device=loa.monitor"));
    }
}
