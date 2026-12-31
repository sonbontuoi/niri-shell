use super::facts::Facts;
use gtk::{gio, glib};
use niri_shell_tongue::{fill, say};

pub fn items(count: u32) -> String {
    if count == 1 { say!("1 item").into() } else { say!("{} items", count) }
}

pub fn size(facts: &Facts) -> String {
    match (facts.folder, facts.count) {
        (false, _) => glib::format_size(facts.size).into(),
        (true, Some(count)) => items(count),
        (true, None) => "—".into(),
    }
}

pub fn when(time: i64, now: &glib::DateTime) -> String {
    let Some(date) = glib::DateTime::from_unix_local(time).ok().filter(|_| time > 0) else { return "—".into() };
    let day = |date: &glib::DateTime| date.ymd();
    let yesterday = now.add_days(-1).ok();
    let shape = if day(&date) == day(now) {
        say!("Today %-H:%M")
    } else if yesterday.is_some_and(|before| day(&date) == day(&before)) {
        say!("Yesterday %-H:%M")
    } else if date.year() == now.year() {
        say!("%-d %b")
    } else {
        say!("%-d %b %Y")
    };
    date.format(shape).map(|text| text.to_string()).unwrap_or_else(|_| "—".into())
}

pub fn exact(time: i64) -> String {
    let date = glib::DateTime::from_unix_local(time);
    date.and_then(|date| date.format("%X %x")).map(|text| text.to_string()).unwrap_or_else(|_| "—".into())
}

#[derive(Default)]
pub struct Tally {
    folders: usize,
    files: usize,
    inside: u32,
    unknown: bool,
    bytes: u64,
    name: String,
}

impl Tally {
    pub fn add(&mut self, facts: &Facts) {
        if self.folders + self.files == 0 {
            self.name.clone_from(&facts.name);
        }
        if facts.folder {
            self.folders += 1;
            self.inside += facts.count.unwrap_or_default();
            self.unknown |= facts.count.is_none();
        } else {
            self.files += 1;
            self.bytes += facts.size;
        }
    }

    pub fn words(&self) -> String {
        let bytes = glib::format_size(self.bytes);
        let inside = match self.folders {
            _ if self.unknown => String::new(),
            1 => say!(" (containing {})", items(self.inside)),
            _ => say!(" (containing a total of {})", items(self.inside)),
        };
        match (self.folders, self.files) {
            (0, 0) => String::new(),
            (1, 0) => say!("“{}” selected{}", self.name, inside),
            (0, 1) => say!("“{}” selected ({})", self.name, bytes),
            (many, 0) => say!("{} folders selected{}", many, inside),
            (0, many) => say!("{} items selected ({})", many, bytes),
            (some, rest) => {
                let folders = if some == 1 { say!("1 folder").to_owned() } else { say!("{} folders", some) };
                let others = if rest == 1 { say!("1 other item").to_owned() } else { say!("{} other items", rest) };
                say!("{} selected{}, {} selected ({})", folders, inside, others, bytes)
            }
        }
    }
}

pub fn left(seconds: u64) -> String {
    let (count, one, many) = match seconds {
        0..60 => (seconds.max(1), say!("1 second left"), say!("{} seconds left")),
        60..3600 => (seconds / 60, say!("1 minute left"), say!("{} minutes left")),
        _ => (seconds / 3600, say!("1 hour left"), say!("{} hours left")),
    };
    if count == 1 { one.into() } else { fill(many, &[&count]) }
}

pub fn kind(facts: &Facts) -> String {
    if facts.folder { say!("Folder").into() } else { gio::content_type_get_description(&facts.kind).into() }
}

pub fn rights(mode: Option<u32>, folder: bool) -> String {
    let Some(mode) = mode else { return "—".into() };
    let mut text = String::from(if folder { "d" } else { "-" });
    for (shift, special, letter) in [(6, 0o4000, 's'), (3, 0o2000, 's'), (0, 0o1000, 't')] {
        let own = mode >> shift;
        text.push(if own & 4 != 0 { 'r' } else { '-' });
        text.push(if own & 2 != 0 { 'w' } else { '-' });
        text.push(match (own & 1 != 0, mode & special != 0) {
            (true, true) => letter,
            (false, true) => letter.to_ascii_uppercase(),
            (true, false) => 'x',
            (false, false) => '-',
        });
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: u64) -> Facts {
        Facts::sample(name, false, size, 0, "text/plain")
    }

    fn folder(name: &str, count: u64) -> Facts {
        Facts::sample(name, true, count, 0, "inode/directory")
    }

    fn selected(all: &[Facts]) -> String {
        let mut tally = Tally::default();
        all.iter().for_each(|facts| tally.add(facts));
        tally.words()
    }

    #[test]
    fn rights_read_like_in_a_terminal() {
        assert_eq!(rights(Some(0o40755), true), "drwxr-xr-x");
        assert_eq!(rights(Some(0o100640), false), "-rw-r-----");
        assert_eq!(rights(Some(0o104755), false), "-rwsr-xr-x");
        assert_eq!(rights(Some(0o41777), true), "drwxrwxrwt");
        assert_eq!(rights(None, false), "—");
    }

    #[test]
    fn a_kind_is_told_in_words() {
        assert_eq!(kind(&Facts::sample("a", true, 1, 0, "inode/directory")), "Folder");
        assert_ne!(kind(&Facts::sample("a.png", false, 1, 0, "image/png")), "image/png");
    }

    #[test]
    fn counts_items_in_words() {
        assert_eq!((items(0), items(1), items(12)), ("0 items".into(), "1 item".into(), "12 items".into()));
        assert_eq!(size(&folder("a", 1)), "1 item");
        assert!(size(&file("a", 6)).starts_with("6"));
        assert_eq!(size(&Facts { count: None, ..folder("a", 1) }), "—");
    }

    #[test]
    fn near_dates_are_words_far_dates_are_dates() {
        let now = glib::DateTime::from_local(2026, 12, 30, 9, 5, 0.0).unwrap();
        let at = |y, m, d, h, min| glib::DateTime::from_local(y, m, d, h, min, 0.0).unwrap().to_unix();
        assert_eq!(when(at(2026, 12, 30, 4, 46), &now), "Today 4:46");
        assert_eq!(when(at(2026, 12, 29, 23, 9), &now), "Yesterday 23:09");
        assert!(when(at(2026, 3, 4, 1, 1), &now).starts_with("4 "));
        assert!(when(at(2024, 3, 4, 1, 1), &now).ends_with("2024"));
        assert!(when(at(2027, 1, 2, 1, 1), &now).ends_with("2027"));
        assert_eq!(when(0, &now), "—");
    }

    #[test]
    fn exact_dates_are_a_clock_and_a_short_date() {
        let date = glib::DateTime::from_local(2026, 12, 30, 4, 46, 22.0).unwrap();
        assert_eq!(exact(date.to_unix()), "04:46:22 12/30/26");
    }

    #[test]
    fn says_what_is_selected() {
        assert_eq!(selected(&[]), "");
        assert_eq!(selected(&[folder("Documents", 0)]), "“Documents” selected (containing 0 items)");
        assert!(selected(&[file("notes.txt", 6)]).starts_with("“notes.txt” selected (6"));
        assert!(selected(&[file("a", 1), file("b", 2)]).starts_with("2 items selected (3"));
        assert_eq!(selected(&[folder("a", 1), folder("b", 2)]), "2 folders selected (containing a total of 3 items)");
        let mixed = selected(&[folder("a", 1), file("b", 2), file("c", 2)]);
        assert!(mixed.starts_with("1 folder selected (containing 1 item), 2 other items selected (4"), "{mixed}");
    }

    #[test]
    fn time_left_is_rounded() {
        assert_eq!(left(1), "1 second left");
        assert_eq!(left(45), "45 seconds left");
        assert_eq!(left(60), "1 minute left");
        assert_eq!(left(200), "3 minutes left");
        assert_eq!(left(7300), "2 hours left");
    }
}
