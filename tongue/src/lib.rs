use std::{
    collections::HashMap,
    fmt::Display,
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
};

static VIETNAMESE: AtomicBool = AtomicBool::new(false);
static WORDS: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| pairs(include_str!("vi.txt")).collect());
static ACTIONS: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| pairs(include_str!("actions.txt")).collect());

const FAMILIES: [(char, &str); 7] = [
    ('a', "àáảãạăằắẳẵặâầấẩẫậ"),
    ('d', "đ"),
    ('e', "èéẻẽẹêềếểễệ"),
    ('i', "ìíỉĩị"),
    ('o', "òóỏõọôồốổỗộơờớởỡợ"),
    ('u', "ùúủũụưừứửữự"),
    ('y', "ỳýỷỹỵ"),
];

#[macro_export]
macro_rules! say {
    ($text:literal) => {
        $crate::say($text)
    };
    ($text:literal, $($part:expr),+ $(,)?) => {
        $crate::fill($crate::say($text), &[$(&$part as &dyn std::fmt::Display),+])
    };
}

#[macro_export]
macro_rules! word {
    ($text:literal) => {
        $text
    };
}

pub fn speak(vietnamese: bool) {
    VIETNAMESE.store(vietnamese, Ordering::Relaxed);
}

pub fn follow(choice: &str) {
    let system = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|key| std::env::var(key).ok());
    speak(decided(choice, system));
}

fn decided(choice: &str, mut system: impl Iterator<Item = String>) -> bool {
    match choice {
        "vietnamese" => true,
        "english" => false,
        _ => system.find(|value| !value.is_empty()).is_some_and(|value| value.starts_with("vi")),
    }
}

pub fn chosen(config: &str) -> &str {
    let mut top = config.lines().take_while(|line| !line.starts_with('['));
    let value = top.find_map(|line| line.strip_prefix("language = "));
    value.map_or("system", |value| value.trim_matches('"'))
}

pub fn vietnamese() -> bool {
    VIETNAMESE.load(Ordering::Relaxed)
}

pub fn say(english: &'static str) -> &'static str {
    if vietnamese() { told(english) } else { english }
}

fn told(english: &'static str) -> &'static str {
    WORDS.get(english).copied().unwrap_or(english)
}

pub fn both(english: &'static str) -> [&'static str; 2] {
    [english, told(english)]
}

pub fn fold(text: &str) -> String {
    let joined = |mark: &char| ('\u{300}'..='\u{36f}').contains(mark);
    text.chars().filter(|letter| !joined(letter)).flat_map(char::to_lowercase).map(bare).collect()
}

fn bare(letter: char) -> char {
    let family = FAMILIES.iter().find(|(_, marked)| !letter.is_ascii() && marked.contains(letter));
    family.map_or(letter, |(bare, _)| *bare)
}

fn pairs(list: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    list.lines().filter_map(|line| line.split_once(" => "))
}

pub fn action(english: String, value: Option<&str>) -> String {
    if vietnamese() { acted(&english, value).unwrap_or(english) } else { english }
}

fn acted(english: &str, value: Option<&str>) -> Option<String> {
    let named = |name: &str| ACTIONS.get(name).copied();
    match value {
        Some(value) => named(&english.replacen(value, "{}", 1)).map(|text| fill(text, &[&value])),
        None => named(english).map(str::to_owned),
    }
}

pub fn fill(text: &str, parts: &[&dyn Display]) -> String {
    let mut pieces = text.split('{');
    let mut whole = pieces.next().unwrap_or_default().to_owned();
    for (order, piece) in pieces.enumerate() {
        let Some((place, rest)) = piece.split_once('}') else { continue };
        let at = place.parse::<usize>().map_or(order, |place| place - 1);
        if let Some(part) = parts.get(at) {
            whole.push_str(&part.to_string());
        }
        whole.push_str(rest);
    }
    whole
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, fs, path::Path};

    #[test]
    fn a_known_text_is_told_in_vietnamese_and_an_unknown_one_stays() {
        assert_eq!(told("Area"), "Vùng");
        assert_eq!(told("Nobody translated this"), "Nobody translated this");
        assert_eq!(say("Area"), "Area");
    }

    #[test]
    fn folding_drops_case_and_every_vietnamese_mark() {
        assert_eq!(fold("Độ Mờ kính"), "do mo kinh");
        assert_eq!(fold("Đổi ƯU tiên, ngắn gọn"), "doi uu tien, ngan gon");
        assert_eq!(fold("Am\u{302} thanh"), "am thanh");
        assert_eq!(fold("Wi-Fi 6E"), "wi-fi 6e");
    }

    #[test]
    fn the_language_follows_the_system_unless_chosen() {
        let told = |choice, system: &[&str]| decided(choice, system.iter().map(|value| value.to_string()));
        assert!(told("system", &["vi_VN.UTF-8"]));
        assert!(!told("system", &["en_US.UTF-8", "vi_VN"]));
        assert!(told("system", &["", "vi_VN"]));
        assert!(!told("system", &[]));
        assert!(told("vietnamese", &["en_US.UTF-8"]));
        assert!(!told("english", &["vi_VN.UTF-8"]));
    }

    #[test]
    fn the_choice_is_read_from_the_top_of_the_settings_file() {
        assert_eq!(chosen("pinned = []\nlanguage = \"vietnamese\"\n\n[dock]\nicon = 3\n"), "vietnamese");
        assert_eq!(chosen("[other]\nlanguage = \"english\"\n"), "system");
        assert_eq!(chosen(""), "system");
    }

    #[test]
    fn niri_actions_have_vietnamese_names() {
        assert_eq!(acted("Focus column left", None).unwrap(), "Sang cột trái");
        assert_eq!(acted("Focus workspace 3", Some("3")).unwrap(), "Tới slide 3");
        assert_eq!(acted("Set column width +10%", Some("+10%")).unwrap(), "Chỉnh độ rộng cột +10%");
        assert_eq!(acted("My own title", None), None);
    }

    #[test]
    fn parts_go_in_order_or_where_the_text_says() {
        assert_eq!(fill("Only {}", &[&"DP-1"]), "Only DP-1");
        assert_eq!(fill("{} of {}", &[&1, &2]), "1 of 2");
        assert_eq!(fill("{2} có {1}", &[&1, &2]), "2 có 1");
        assert_eq!(fill("100% {}", &[&"{}"]), "100% {}");
    }

    fn walk(dir: &Path, found: &mut BTreeSet<String>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|kind| kind == "rs") {
                let code = fs::read_to_string(path).unwrap();
                for mark in ["say!(", "word!("] {
                    for (at, _) in code.match_indices(mark) {
                        let rest = code[at + mark.len()..].trim_start();
                        let Some(rest) = rest.strip_prefix('"') else { continue };
                        let end = rest.match_indices('"').find(|(i, _)| !rest[..*i].ends_with('\\')).unwrap().0;
                        found.insert(rest[..end].replace("\\u{2019}", "’").replace("\\\"", "\"").replace("\\n", " "));
                    }
                }
            }
        }
    }

    #[test]
    fn every_text_is_translated_once_and_none_is_left_over() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut used = BTreeSet::new();
        for dir in ["src", "settings/src", "files/src", "look/src"] {
            walk(&root.join(dir), &mut used);
        }
        let known: Vec<_> = pairs(include_str!("vi.txt")).map(|(english, _)| english.to_owned()).collect();
        let listed: BTreeSet<_> = known.iter().cloned().collect();
        let missing: Vec<_> = used.difference(&listed).collect();
        let unused: Vec<_> = listed.difference(&used).collect();
        assert!(missing.is_empty() && unused.is_empty(), "chưa dịch: {missing:#?}\nthừa: {unused:#?}");
        assert_eq!(known.len(), listed.len());
        for (english, vietnamese) in pairs(include_str!("vi.txt")) {
            let holes = |text: &str| text.matches('{').count();
            assert_eq!(holes(english), holes(vietnamese), "{english}");
        }
    }
}
