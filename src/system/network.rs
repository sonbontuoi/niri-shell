use super::{
    Words, ask, hotspot, tell, tied,
    vpn::{self, Tunnel},
    words,
};
use niri_shell_tongue::say;
use std::{
    cmp::Reverse,
    io::Write,
    process::{Command, Stdio},
};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Network {
    pub wifi: Option<Wifi>,
    pub wired: Vec<Wired>,
    pub tunnels: Vec<Tunnel>,
    pub hotspot: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wifi {
    pub on: bool,
    pub spots: Vec<Spot>,
    pub details: Details,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    pub name: String,
    pub bars: u8,
    pub lock: Lock,
    pub security: String,
    pub band: String,
    pub known: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lock {
    Open,
    Password,
    Company,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Wired {
    pub device: String,
    pub connected: bool,
    pub link: Option<u32>,
    pub details: Details,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Details {
    pub address: String,
    pub gateway: String,
    pub dns: String,
    pub address6: String,
    pub hardware: String,
    pub card: String,
    pub profile: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Habits {
    pub automatic: bool,
    pub metered: bool,
}

impl Habits {
    fn parse(said: &str) -> Option<Self> {
        let (automatic, metered) = said.trim().split_once('\n')?;
        Some(Self { automatic: automatic == "yes", metered: metered == "yes" })
    }

    pub fn of(name: &str) -> Option<Self> {
        let asked = ["-g", "connection.autoconnect,connection.metered", "connection", "show", "id", name];
        Self::parse(&ask(&[&["nmcli"], asked.as_slice()].concat())?)
    }
}

const DETAILS: &str =
    "GENERAL.DEVICE,GENERAL.HWADDR,GENERAL.PRODUCT,GENERAL.CONNECTION,IP4.ADDRESS,IP4.GATEWAY,IP4.DNS,IP6.ADDRESS";

pub fn read() -> Option<Network> {
    let list = |what: &[&str]| ask(&[&["nmcli", "-t"], what].concat());
    let spots = list(&["-f", "IN-USE,SIGNAL,SECURITY,BAND,SSID", "device", "wifi", "list", "--rescan", "auto"]);
    let devices = list(&["-f", "DEVICE,TYPE,STATE", "device"])?;
    let mut network = parse(
        &list(&["radio", "wifi"])?,
        &devices,
        &spots.unwrap_or_default(),
        &list(&["-f", "TYPE,NAME,ACTIVE", "connection", "show"])?,
    );
    let shown = list(&["-f", DETAILS, "device", "show"]).unwrap_or_default();
    let radio = table(&devices).find(|[_, kind, _]| kind == "wifi").map(|[name, ..]| name);
    if let (Some(wifi), Some(radio)) = (&mut network.wifi, radio) {
        wifi.details = details(&shown, &radio);
    }
    for wired in &mut network.wired {
        let speed = std::fs::read_to_string(format!("/sys/class/net/{}/speed", wired.device));
        wired.link = speed.ok().and_then(|speed| speed.trim().parse().ok()).filter(|_| wired.connected);
        wired.details = details(&shown, &wired.device);
    }
    Some(network)
}

fn fields(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut letters = line.chars();
    while let Some(letter) = letters.next() {
        match letter {
            ':' => fields.push(String::new()),
            '\\' => fields.last_mut().unwrap().extend(letters.next()),
            _ => fields.last_mut().unwrap().push(letter),
        }
    }
    fields
}

pub(super) fn table<const N: usize>(text: &str) -> impl Iterator<Item = [String; N]> + '_ {
    text.lines().filter_map(|line| fields(line).try_into().ok())
}

pub fn details(shown: &str, device: &str) -> Details {
    let mine =
        shown.split("\n\n").find(|block| block.lines().any(|l| l.strip_prefix("GENERAL.DEVICE:") == Some(device)));
    let all = |name: &str| -> Vec<&str> {
        let lines = mine.unwrap_or_default().lines().filter_map(|line| line.split_once(':'));
        lines.filter(|(key, _)| key.split('[').next() == Some(name)).map(|(_, value)| value).collect()
    };
    let first = |name: &str| all(name).first().map_or(String::new(), |value| value.to_string());
    let address = |name: &str| first(name).split('/').next().unwrap_or_default().to_owned();
    Details {
        address: address("IP4.ADDRESS"),
        gateway: first("IP4.GATEWAY"),
        dns: all("IP4.DNS").join(", "),
        address6: address("IP6.ADDRESS"),
        hardware: first("GENERAL.HWADDR"),
        card: first("GENERAL.PRODUCT"),
        profile: first("GENERAL.CONNECTION"),
    }
}

pub fn listen() -> Words {
    tied(&["nmcli", "monitor"])
}

pub fn rescan() -> Words {
    words(&["nmcli", "-t", "-f", "IN-USE", "device", "wifi", "list", "--rescan", "yes"])
}

pub fn parse(radio: &str, devices: &str, spots: &str, saved: &str) -> Network {
    let known: Vec<String> =
        table(saved).filter(|[kind, _, _]| kind == "802-11-wireless").map(|[_, name, _]| name).collect();
    let mut found: Vec<Spot> = Vec::new();
    for [used, signal, security, band, name] in table(spots) {
        if name.is_empty() {
            continue;
        }
        let bars = signal.parse::<u8>().unwrap_or(0).div_ceil(25).clamp(1, 4);
        let active = used == "*";
        if let Some(same) = found.iter_mut().find(|spot| spot.name == name) {
            same.bars = same.bars.max(bars);
            if active {
                (same.active, same.band, same.security) = (true, band, security);
            }
            continue;
        }
        let lock = match security.as_str() {
            "" | "--" => Lock::Open,
            kind if kind.contains("802.1X") => Lock::Company,
            _ => Lock::Password,
        };
        let security = if lock == Lock::Open { say!("None").to_owned() } else { security };
        found.push(Spot { known: known.contains(&name), name, bars, lock, security, band, active });
    }
    let hotspot = hotspot::parse(saved);
    found.retain(|spot| hotspot != Some(true) || !spot.active);
    found.sort_by_key(|spot| (!spot.active, !spot.known, Reverse(spot.bars), spot.name.clone()));

    let devices: Vec<[String; 3]> = table(devices).collect();
    let wired = devices.iter().filter(|[_, kind, _]| kind == "ethernet");
    Network {
        wired: wired
            .map(|[name, _, state]| Wired {
                device: name.clone(),
                connected: state == "connected",
                link: None,
                details: Details::default(),
            })
            .collect(),
        wifi: devices.iter().any(|[_, kind, _]| kind == "wifi").then(|| Wifi {
            on: radio.trim() == "enabled",
            spots: found,
            details: Details::default(),
        }),
        tunnels: vpn::parse(saved),
        hotspot,
    }
}

pub fn radio(on: bool) -> Words {
    words(&["nmcli", "radio", "wifi", if on { "on" } else { "off" }])
}

pub fn plug(port: &str, on: bool) -> Words {
    words(&["nmcli", "device", if on { "connect" } else { "disconnect" }, port])
}

pub fn join_known(name: &str) -> Words {
    words(&["nmcli", "--wait", "25", "connection", "up", "id", name])
}

pub fn leave(name: &str) -> Words {
    words(&["nmcli", "connection", "down", "id", name])
}

pub fn forget(name: &str) -> Words {
    words(&["nmcli", "connection", "delete", "id", name])
}

fn modify(name: &str, what: &str, value: &str) -> Words {
    words(&["nmcli", "connection", "modify", "id", name, what, value])
}

pub fn automatic(name: &str, on: bool) -> Words {
    modify(name, "connection.autoconnect", if on { "yes" } else { "no" })
}

pub fn metered(name: &str, on: bool) -> Words {
    modify(name, "connection.metered", if on { "yes" } else { "unknown" })
}

pub fn password(name: &str) -> Option<String> {
    let asked = ["-s", "-e", "no", "-g", "802-11-wireless-security.psk", "connection", "show", "id", name];
    let said = ask(&[&["nmcli"], asked.as_slice()].concat())?;
    Some(said.trim_end_matches('\n').to_owned()).filter(|password| !password.is_empty())
}

pub fn share(name: &str, password: Option<&str>) -> String {
    let safe = |text: &str| -> String {
        text.chars().flat_map(|c| r#"\;,:""#.contains(c).then_some('\\').into_iter().chain([c])).collect()
    };
    match password {
        Some(password) => format!("WIFI:T:WPA;S:{};P:{};;", safe(name), safe(password)),
        None => format!("WIFI:T:nopass;S:{};;", safe(name)),
    }
}

pub fn join_new(name: &str, password: &str, hidden: bool) -> Result<(), String> {
    let unseen: &[&str] = if hidden { &["hidden", "yes"] } else { &[] };
    let joining = Command::new("nmcli")
        .args(["--ask", "--wait", "25", "device", "wifi", "connect", name])
        .args(unseen)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let joined = joining.and_then(|mut child| {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = writeln!(stdin, "{password}");
        }
        child.wait()
    });
    match joined {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => {
            let _ = tell(&forget(name));
            Err(say!("Could not join {}. Check the password", name))
        }
        Err(error) => Err(format!("nmcli: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICES: &str = "enp4s0:ethernet:connected\ntailscale0:tun:connected (externally)\nlo:loopback:connected (externally)\nwlan0:wifi:disconnected\nwlan0-p2p:wifi-p2p:disconnected\n";
    const SPOTS: &str = " :40:WPA2:2.4 GHz:Quán cà phê\n :90:WPA2:2.4 GHz:Nhà\\: tầng 2\n*:55:WPA2 WPA3:5 GHz:Nhà\\: tầng 2\n :70::5 GHz:Mở cửa\n :99:WPA2 802.1X:5 GHz:Công ty\n :80:WPA2:5 GHz:\n";
    const KNOWN: &str =
        "802-11-wireless:Nhà\\: tầng 2:yes\n802-11-wireless:Quán cà phê:no\n802-3-ethernet:Mở cửa:no\nvpn:Công ty:no\n";

    fn spots() -> Vec<Spot> {
        parse("enabled\n", DEVICES, SPOTS, KNOWN).wifi.unwrap().spots
    }

    #[test]
    fn one_line_per_network_nearest_use_first() {
        let names: Vec<_> = spots().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["Nhà: tầng 2", "Quán cà phê", "Công ty", "Mở cửa"]);
    }

    #[test]
    fn keeps_what_matters_about_each() {
        let spots = spots();
        let state = |s: &Spot| (s.bars, s.lock, s.known, s.active);
        assert_eq!(state(&spots[0]), (4, Lock::Password, true, true));
        assert_eq!(state(&spots[1]), (2, Lock::Password, true, false));
        assert_eq!(state(&spots[2]), (4, Lock::Company, false, false));
        assert_eq!(state(&spots[3]), (3, Lock::Open, false, false));
    }

    #[test]
    fn tells_the_band_and_lock_in_use() {
        let told: Vec<_> = spots().into_iter().map(|s| (s.band, s.security)).collect();
        let pair = |band: &str, security: &str| (band.to_owned(), security.to_owned());
        assert_eq!(told[0], pair("5 GHz", "WPA2 WPA3"));
        assert_eq!(told[1], pair("2.4 GHz", "WPA2"));
        assert_eq!(told[3], pair("5 GHz", "None"));
    }

    #[test]
    fn reads_and_changes_how_a_saved_network_behaves() {
        let habits = |text| Habits::parse(text);
        assert_eq!(habits("yes\nunknown\n"), Some(Habits { automatic: true, metered: false }));
        assert_eq!(habits("no\nyes\n"), Some(Habits { automatic: false, metered: true }));
        assert_eq!(habits(""), None);
        assert_eq!(automatic("Nhà", false).join(" "), "nmcli connection modify id Nhà connection.autoconnect no");
        assert_eq!(metered("Nhà", true).join(" "), "nmcli connection modify id Nhà connection.metered yes");
        assert_eq!(metered("Nhà", false).join(" "), "nmcli connection modify id Nhà connection.metered unknown");
    }

    #[test]
    fn a_code_to_share_keeps_odd_letters_apart() {
        assert_eq!(share("Nhà; tầng", Some("a:b\\c")), "WIFI:T:WPA;S:Nhà\\; tầng;P:a\\:b\\\\c;;");
        assert_eq!(share("Mở", None), "WIFI:T:nopass;S:Mở;;");
    }

    #[test]
    fn the_hotspot_of_this_computer_is_not_a_network_to_join() {
        let saved = format!("{KNOWN}802-11-wireless:niri-shell hotspot:yes\n");
        let network = parse("enabled\n", DEVICES, SPOTS, &saved);
        assert_eq!(network.hotspot, Some(true));
        assert!(network.wifi.unwrap().spots.iter().all(|spot| !spot.active));
        assert_eq!(parse("enabled\n", DEVICES, SPOTS, KNOWN).hotspot, None);
    }

    #[test]
    fn saved_tunnels_come_along() {
        let network = parse("enabled\n", DEVICES, SPOTS, KNOWN);
        assert_eq!(network.tunnels, [Tunnel { name: "Công ty".into(), on: false }]);
    }

    #[test]
    fn wired_and_missing_wifi() {
        let network = parse("disabled\n", "enp4s0:ethernet:connected\neth1:ethernet:unavailable\n", "", "");
        assert_eq!(network.wifi, None);
        let wired: Vec<_> = network.wired.iter().map(|w| (w.device.as_str(), w.connected)).collect();
        assert_eq!(wired, [("enp4s0", true), ("eth1", false)]);
        assert!(!parse("disabled\n", DEVICES, "", "").wifi.unwrap().on);
    }

    #[test]
    fn details_belong_to_their_own_device() {
        let shown = "GENERAL.DEVICE:lo\nGENERAL.HWADDR:00:00:00:00:00:00\nIP4.ADDRESS[1]:127.0.0.1/8\n\nGENERAL.DEVICE:enp4s0\nGENERAL.CONNECTION:Dây 1\nGENERAL.PRODUCT:RTL8111 PCI Express\nGENERAL.HWADDR:AA:BB:CC:DD:EE:FF\nIP4.ADDRESS[1]:192.168.1.5/24\nIP4.ADDRESS[2]:10.0.0.2/8\nIP4.GATEWAY:192.168.1.1\nIP4.DNS[1]:1.1.1.1\nIP4.DNS[2]:8.8.8.8\nIP6.ADDRESS[1]:fe80::1/64\nIP6.GATEWAY:\n";
        let wanted = Details {
            address: "192.168.1.5".into(),
            gateway: "192.168.1.1".into(),
            dns: "1.1.1.1, 8.8.8.8".into(),
            address6: "fe80::1".into(),
            hardware: "AA:BB:CC:DD:EE:FF".into(),
            card: "RTL8111 PCI Express".into(),
            profile: "Dây 1".into(),
        };
        assert_eq!(details(shown, "enp4s0"), wanted);
        assert_eq!(details(shown, "eth9"), Details::default());
    }

    #[test]
    fn tells_nmcli() {
        assert_eq!(rescan().join(" "), "nmcli -t -f IN-USE device wifi list --rescan yes");
        assert_eq!(radio(true).join(" "), "nmcli radio wifi on");
        assert_eq!(join_known("Nhà").join(" "), "nmcli --wait 25 connection up id Nhà");
        assert_eq!(leave("Nhà").join(" "), "nmcli connection down id Nhà");
        assert_eq!(forget("Nhà").join(" "), "nmcli connection delete id Nhà");
    }
}
