use super::{
    Words, ask,
    network::{self, table},
    words,
};

pub const PROFILE: &str = "niri-shell hotspot";
const LONGEST: usize = 32;

pub fn parse(saved: &str) -> Option<bool> {
    table(saved).find(|[_, name, _]| name == PROFILE).map(|[_, _, on]| on == "yes")
}

pub fn start(saved: bool, host: &str) -> Words {
    if saved {
        return network::join_known(PROFILE);
    }
    let host = host.trim();
    let mut name = String::new();
    for letter in host.chars() {
        if name.len() + letter.len_utf8() > LONGEST {
            break;
        }
        name.push(letter);
    }
    let name = if name.is_empty() { "linux" } else { &name };
    words(&["nmcli", "--wait", "25", "device", "wifi", "hotspot", "con-name", PROFILE, "ssid", name])
}

pub fn name() -> Option<String> {
    let said = ask(&["nmcli", "-e", "no", "-g", "802-11-wireless.ssid", "connection", "show", "id", PROFILE])?;
    Some(said.trim_end_matches('\n').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_never_made_from_off_and_on() {
        assert_eq!(parse("802-11-wireless:Hotspot:yes\n"), None);
        assert_eq!(parse("802-11-wireless:Nhà:yes\n802-11-wireless:niri-shell hotspot:no\n"), Some(false));
        assert_eq!(parse("802-11-wireless:niri-shell hotspot:yes\n"), Some(true));
    }

    #[test]
    fn made_once_then_only_turned_on() {
        let made = "nmcli --wait 25 device wifi hotspot con-name niri-shell hotspot ssid may-nha";
        assert_eq!(start(false, "may-nha\n").join(" "), made);
        assert_eq!(start(true, "may-nha").join(" "), "nmcli --wait 25 connection up id niri-shell hotspot");
    }

    #[test]
    fn a_long_name_is_cut_between_letters() {
        let order = start(false, &"ế".repeat(20));
        assert_eq!(order.last().unwrap().chars().count(), 10);
        assert_eq!(start(false, "").last().unwrap(), "linux");
    }
}
