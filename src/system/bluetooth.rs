use super::{Words, ask, tell, tied, words};
use std::{thread::sleep, time::Duration};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bluetooth {
    pub on: bool,
    pub devices: Vec<Gadget>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gadget {
    pub address: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    pub battery: Option<u8>,
}

pub fn read() -> Option<Bluetooth> {
    let list = |what: &[&str]| ask(&[&["bluetoothctl"], what].concat()).unwrap_or_default();
    let mut now =
        parse(&list(&["show"]), &list(&["devices"]), &list(&["devices", "Paired"]), &list(&["devices", "Connected"]))?;
    for gadget in now.devices.iter_mut().filter(|g| g.connected) {
        gadget.battery = battery(&list(&["info", &gadget.address]));
    }
    Some(now)
}

fn table(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|line| line.strip_prefix("Device ")?.split_once(' '))
}

pub fn parse(show: &str, all: &str, paired: &str, connected: &str) -> Option<Bluetooth> {
    let on = show.lines().find_map(|line| line.trim().strip_prefix("Powered: "))? == "yes";
    let among = |list: &str, address: &str| table(list).any(|(a, _)| a == address);
    let mut devices: Vec<Gadget> = table(all)
        .filter(|(address, name)| address.replace(':', "-") != *name)
        .map(|(address, name)| Gadget {
            address: address.to_owned(),
            name: name.to_owned(),
            paired: among(paired, address),
            connected: among(connected, address),
            battery: None,
        })
        .collect();
    devices.sort_by_key(|g| (!g.connected, !g.paired, g.name.to_lowercase()));
    Some(Bluetooth { on, devices })
}

pub fn battery(info: &str) -> Option<u8> {
    let line = info.lines().find_map(|line| line.trim().strip_prefix("Battery Percentage: "))?;
    line.split(['(', ')']).nth(1)?.parse().ok()
}

pub fn listen() -> Words {
    tied(&["gdbus", "monitor", "--system", "--dest", "org.bluez"])
}

pub fn is_news(line: &str) -> bool {
    ["'Powered'", "'Paired'", "'Connected'", "'Percentage'", "InterfacesAdded", "InterfacesRemoved"]
        .iter()
        .any(|change| line.contains(change))
}

pub fn power(on: bool) -> Result<(), String> {
    if on {
        let _ = tell(&words(&["rfkill", "unblock", "bluetooth"]));
    }
    let order = words(&["bluetoothctl", "power", if on { "on" } else { "off" }]);
    let mut done = tell(&order);
    for _ in 0..6 {
        if done.is_ok() {
            break;
        }
        sleep(Duration::from_millis(300));
        done = tell(&order);
    }
    done
}

pub fn connect(address: &str, on: bool) -> Result<(), String> {
    tell(&words(&["bluetoothctl", "--timeout", "20", if on { "connect" } else { "disconnect" }, address]))
}

pub fn pair(address: &str) -> Result<(), String> {
    tell(&words(&["bluetoothctl", "--agent", "NoInputNoOutput", "--timeout", "30", "pair", address]))?;
    tell(&words(&["bluetoothctl", "trust", address]))?;
    connect(address, true)
}

pub fn forget(address: &str) -> Result<(), String> {
    tell(&words(&["bluetoothctl", "remove", address]))
}

pub fn search() {
    let _ = tell(&tied(&["bluetoothctl", "--timeout", "12", "scan", "on"]));
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOW: &str = "Controller AA:AA:AA:AA:AA:AA (public)\n\tName: pc\n\tPowered: yes\n\tPowerState: on\n";
    const ALL: &str = "Device 11:11:11:11:11:11 HW-BT\nDevice 22:22:22:22:22:22 X98 5.0\nDevice 33:33:33:33:33:33 33-33-33-33-33-33\nDevice 44:44:44:44:44:44 Loa bếp\n";

    #[test]
    fn signal_strength_is_no_news() {
        let line = |name: &str| {
            format!("/org/bluez/hci0/dev_1: PropertiesChanged ('org.bluez.Device1', {{'{name}': <1>}}, @as [])")
        };
        assert!(is_news(&line("Connected")) && is_news(&line("Powered")));
        assert!(!is_news(&line("RSSI")) && !is_news("Monitoring signals from all objects"));
    }

    #[test]
    fn connected_then_paired_then_new() {
        let now = parse(
            SHOW,
            ALL,
            "Device 11:11:11:11:11:11 HW-BT\nDevice 22:22:22:22:22:22 X98 5.0\n",
            "Device 22:22:22:22:22:22 X98 5.0\n",
        )
        .unwrap();
        assert!(now.on);
        let list: Vec<_> = now.devices.iter().map(|d| (d.name.as_str(), d.paired, d.connected)).collect();
        assert_eq!(list, [("X98 5.0", true, true), ("HW-BT", true, false), ("Loa bếp", false, false)]);
        assert_eq!(now.devices[0].address, "22:22:22:22:22:22");
    }

    #[test]
    fn off_or_missing() {
        assert!(!parse("Controller AA (public)\n\tPowered: no\n", "", "", "").unwrap().on);
        assert_eq!(parse("No default controller available\n", "", "", ""), None);
    }

    #[test]
    fn reads_battery() {
        assert_eq!(battery("\tConnected: yes\n\tBattery Percentage: 0x50 (80)\n"), Some(80));
        assert_eq!(battery("\tConnected: yes\n"), None);
    }
}
