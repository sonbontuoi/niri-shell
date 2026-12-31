use super::{Words, ask, words};
use std::net::Ipv4Addr;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Address {
    pub manual: bool,
    pub address: String,
    pub gateway: String,
    pub dns: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Address,
    Gateway,
    Dns,
}

const ASKED: &str = "ipv4.method,ipv4.addresses,ipv4.gateway,ipv4.dns";
const USUAL: &str = "24";

fn is_address(text: &str) -> bool {
    text.parse::<Ipv4Addr>().is_ok()
}

impl Address {
    fn parse(said: &str) -> Option<Self> {
        let mut lines = said.lines();
        let manual = lines.next()? == "manual";
        let mut next = || lines.next().unwrap_or_default().trim().replace(',', ", ");
        let first = next().split(", ").next().unwrap_or_default().to_owned();
        Some(Self { manual, address: first, gateway: next(), dns: next() })
    }

    pub fn of(name: &str) -> Option<Self> {
        Self::parse(&ask(&["nmcli", "-g", ASKED, "connection", "show", "id", name])?)
    }

    fn with_mask(&self) -> (&str, &str) {
        self.address.trim().split_once('/').unwrap_or((self.address.trim(), USUAL))
    }

    fn servers(&self) -> impl Iterator<Item = &str> {
        self.dns.split([',', ' ']).filter(|server| !server.is_empty())
    }

    pub fn wrong(&self) -> Option<Part> {
        let (address, mask) = self.with_mask();
        let gateway = self.gateway.trim();
        if self.manual && !(is_address(address) && mask.parse().is_ok_and(|mask: u8| (1..=32).contains(&mask))) {
            return Some(Part::Address);
        }
        if self.manual && !gateway.is_empty() && !is_address(gateway) {
            return Some(Part::Gateway);
        }
        self.servers().any(|server| !is_address(server)).then_some(Part::Dns)
    }

    pub fn set(&self, name: &str) -> Words {
        let (address, mask) = self.with_mask();
        let dns = self.servers().collect::<Vec<_>>().join(",");
        let (method, address, gateway) = match self.manual {
            true => ("manual", format!("{address}/{mask}"), self.gateway.trim()),
            false => ("auto", String::new(), ""),
        };
        let own = if dns.is_empty() { "no" } else { "yes" };
        let how = ["ipv4.method", method, "ipv4.addresses", &address, "ipv4.gateway", gateway, "ipv4.dns", &dns];
        let last = ["ipv4.ignore-auto-dns", own];
        words(&[&["nmcli", "connection", "modify", "id", name], how.as_slice(), last.as_slice()].concat())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manual(address: &str, gateway: &str, dns: &str) -> Address {
        Address { manual: true, address: address.into(), gateway: gateway.into(), dns: dns.into() }
    }

    #[test]
    fn a_saved_profile_reads_back_as_people_write_it() {
        let told = "manual\n192.168.1.20/24\n192.168.1.1\n1.1.1.1,8.8.8.8\n";
        assert_eq!(Address::parse(told), Some(manual("192.168.1.20/24", "192.168.1.1", "1.1.1.1, 8.8.8.8")));
        assert_eq!(Address::parse("auto\n\n\n\n"), Some(Address::default()));
        assert_eq!(Address::parse(""), None);
    }

    #[test]
    fn mistakes_are_found_before_anything_changes() {
        assert_eq!(manual("192.168.1.20", "192.168.1.1", "").wrong(), None);
        assert_eq!(manual("192.168.1.20/24", "", " 1.1.1.1 ,8.8.8.8 ").wrong(), None);
        assert_eq!(manual("", "", "").wrong(), Some(Part::Address));
        assert_eq!(manual("192.168.1.300/24", "", "").wrong(), Some(Part::Address));
        assert_eq!(manual("192.168.1.20/40", "", "").wrong(), Some(Part::Address));
        assert_eq!(manual("192.168.1.20", "nhà", "").wrong(), Some(Part::Gateway));
        assert_eq!(manual("192.168.1.20", "", "1.1.1.1, x").wrong(), Some(Part::Dns));
        assert_eq!(Address { manual: false, ..manual("sai", "sai", "1.1.1.1") }.wrong(), None);
    }

    #[test]
    fn one_order_changes_everything_at_once() {
        let order = |address: &Address| address.set("Nhà").join(" ");
        assert_eq!(
            order(&manual("192.168.1.20", "192.168.1.1", "1.1.1.1, 8.8.8.8")),
            "nmcli connection modify id Nhà ipv4.method manual ipv4.addresses 192.168.1.20/24 ipv4.gateway 192.168.1.1 ipv4.dns 1.1.1.1,8.8.8.8 ipv4.ignore-auto-dns yes"
        );
        assert_eq!(
            order(&Address::default()),
            "nmcli connection modify id Nhà ipv4.method auto ipv4.addresses  ipv4.gateway  ipv4.dns  ipv4.ignore-auto-dns no"
        );
    }
}
