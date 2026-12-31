use super::facts::Facts;
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Name,
    Size,
    Modified,
    Kind,
    Owner,
    Group,
    Mode,
    Accessed,
    Created,
    Stamp,
    Rank,
}

const WORDS: [(&str, By, bool); 22] = [
    ("name", By::Name, false),
    ("name-back", By::Name, true),
    ("newest", By::Modified, true),
    ("oldest", By::Modified, false),
    ("largest", By::Size, true),
    ("smallest", By::Size, false),
    ("type", By::Kind, false),
    ("type-back", By::Kind, true),
    ("owner", By::Owner, false),
    ("owner-back", By::Owner, true),
    ("group", By::Group, false),
    ("group-back", By::Group, true),
    ("permissions", By::Mode, false),
    ("permissions-back", By::Mode, true),
    ("accessed", By::Accessed, false),
    ("accessed-back", By::Accessed, true),
    ("created", By::Created, false),
    ("created-back", By::Created, true),
    ("latest", By::Stamp, true),
    ("earliest", By::Stamp, false),
    ("best", By::Rank, true),
    ("worst", By::Rank, false),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub by: By,
    pub back: bool,
    pub folders_first: bool,
}

impl Order {
    pub fn compare(&self, a: &Facts, b: &Facts) -> Ordering {
        if self.folders_first && a.folder != b.folder {
            return b.folder.cmp(&a.folder);
        }
        let main = match self.by {
            By::Name => a.key.cmp(&b.key),
            By::Size => (a.folder, a.count, a.size).cmp(&(b.folder, b.count, b.size)),
            By::Modified => a.modified.cmp(&b.modified),
            By::Kind => (!a.folder, &a.kind).cmp(&(!b.folder, &b.kind)),
            By::Owner => a.owner.cmp(&b.owner),
            By::Group => a.group.cmp(&b.group),
            By::Mode => a.mode.cmp(&b.mode),
            By::Accessed => a.accessed.cmp(&b.accessed),
            By::Created => a.created.cmp(&b.created),
            By::Stamp => a.stamp.cmp(&b.stamp),
            By::Rank => a.rank.cmp(&b.rank),
        };
        let main = if self.back { main.reverse() } else { main };
        main.then_with(|| a.key.cmp(&b.key))
    }

    pub fn word(&self) -> &'static str {
        WORDS.iter().find(|(_, by, back)| (*by, *back) == (self.by, self.back)).map_or("name", |(word, ..)| word)
    }

    pub fn parse(word: &str) -> Option<(By, bool)> {
        WORDS.iter().find(|(known, ..)| *known == word).map(|(_, by, back)| (*by, *back))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(by: By, back: bool, folders_first: bool) -> Vec<String> {
        let mut all = [
            Facts::sample("img10.png", false, 50, 30, "image/png"),
            Facts::sample("img9.png", false, 900, 10, "image/png"),
            Facts::sample("Zoo", true, 3, 40, "inode/directory"),
            Facts::sample("apple.txt", false, 50, 20, "text/plain"),
            Facts::sample("Attic", true, 12, 5, "inode/directory"),
        ];
        let order = Order { by, back, folders_first };
        all.sort_by(|a, b| order.compare(a, b));
        all.iter().map(|facts| facts.name.clone()).collect()
    }

    #[test]
    fn numbers_inside_names_count_as_numbers() {
        let names = sorted(By::Name, false, false);
        let place = |name: &str| names.iter().position(|n| n == name).unwrap();
        assert!(place("img9.png") < place("img10.png"), "{names:?}");
    }

    #[test]
    fn folders_stay_first_even_backwards() {
        assert_eq!(sorted(By::Name, false, true)[..2], ["Attic", "Zoo"]);
        assert_eq!(sorted(By::Name, true, true)[..2], ["Zoo", "Attic"]);
    }

    #[test]
    fn size_puts_folders_by_item_count_and_ties_by_name() {
        assert_eq!(sorted(By::Size, true, false), ["Attic", "Zoo", "img9.png", "apple.txt", "img10.png"]);
        assert_eq!(sorted(By::Size, false, false), ["apple.txt", "img10.png", "img9.png", "Zoo", "Attic"]);
    }

    #[test]
    fn newest_or_oldest_first() {
        assert_eq!(sorted(By::Modified, true, false), ["Zoo", "img10.png", "apple.txt", "img9.png", "Attic"]);
        assert_eq!(sorted(By::Modified, false, false)[0], "Attic");
    }

    #[test]
    fn words_round_trip() {
        for by in WORDS.map(|(_, by, _)| by) {
            for back in [false, true] {
                let word = Order { by, back, folders_first: false }.word();
                assert_eq!(Order::parse(word), Some((by, back)), "{word}");
            }
        }
        assert_eq!(Order::parse("lung-tung"), None);
    }
}
