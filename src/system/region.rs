use super::{Words, ask, words};

const FORMATS: [&str; 9] = [
    "LC_NUMERIC",
    "LC_TIME",
    "LC_MONETARY",
    "LC_PAPER",
    "LC_NAME",
    "LC_ADDRESS",
    "LC_TELEPHONE",
    "LC_MEASUREMENT",
    "LC_IDENTIFICATION",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Region {
    pub language: String,
    pub formats: String,
    pub sample: String,
    pub known: Vec<(String, String)>,
}

pub fn read() -> Option<Region> {
    let region = parse(&ask(&["localectl", "status"])?)?;
    Some(Region { sample: sample(&region.formats), known: known(), ..region })
}

fn known() -> Vec<(String, String)> {
    let codes = ask(&["localectl", "list-locales"]).unwrap_or_default();
    let real = codes.lines().filter(|code| code.contains('_') || !code.starts_with('C'));
    let mut known: Vec<_> = real
        .map(|code| {
            let about = std::fs::read(format!("/usr/share/i18n/locales/{}", bare(code))).unwrap_or_default();
            (code.to_owned(), named(code, &String::from_utf8_lossy(&about)))
        })
        .collect();
    known.sort_by(|one, other| one.1.cmp(&other.1));
    known
}

pub fn same(one: &str, other: &str) -> bool {
    bare(one) == bare(other)
}

pub fn set(language: &str, formats: &str) -> Words {
    let mut order = words(&["localectl", "set-locale"]);
    order.push(format!("LANG={language}"));
    order.extend(FORMATS.map(|part| format!("{part}={formats}")));
    order
}

fn bare(code: &str) -> String {
    let (name, rest) = code.split_once('.').unwrap_or((code, ""));
    match rest.split_once('@') {
        Some((_, kind)) => format!("{name}@{kind}"),
        None => name.to_owned(),
    }
}

fn sample(formats: &str) -> String {
    let speak = format!("LC_ALL={formats}");
    let date = ask(&["env", &speak, "date", "--date", "15:30", "+%A, %x, %X"]).unwrap_or_default();
    let keys = ["decimal_point", "thousands_sep", "currency_symbol", "p_cs_precedes", "p_sep_by_space"];
    let said = ask(&[&["env", &speak, "locale"], &keys[..]].concat()).unwrap_or_default();
    [Some(date.trim().to_owned()), money(&said)].into_iter().flatten().collect::<Vec<_>>().join(", ")
}

fn parse(said: &str) -> Option<Region> {
    let value = |key: &str| said.split_whitespace().find_map(|word| word.strip_prefix(key)?.strip_prefix('='));
    let language = value("LANG")?.to_owned();
    let formats = value("LC_TIME").unwrap_or(&language).to_owned();
    Some(Region { language, formats, ..Region::default() })
}

fn named(code: &str, about: &str) -> String {
    let told = |key: &str| {
        let line = about.lines().find_map(|line| line.strip_prefix(key))?;
        Some(line.trim().trim_matches('"')).filter(|name| !name.is_empty())
    };
    let language = told("language").map(|name| if name.ends_with(" English") { "English" } else { name });
    match (language, told("territory")) {
        (Some(language), Some(country)) => format!("{language} ({country})"),
        (Some(language), None) => language.to_owned(),
        _ => bare(code),
    }
}

fn money(said: &str) -> Option<String> {
    let [point, comma, sign, before, apart] = said.lines().collect::<Vec<_>>().try_into().ok()?;
    let (amount, gap) = (format!("1{comma}234{point}50"), if apart == "0" { "" } else { " " });
    Some(if before == "1" { format!("{sign}{gap}{amount}") } else { format!("{amount}{gap}{sign}") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localectl_is_understood() {
        let said = "System Locale: LANG=en_US.UTF-8\n               LC_NUMERIC=vi_VN\n               LC_TIME=vi_VN\n    VC Keymap: us\n   X11 Layout: us\n";
        let region = parse(said).unwrap();
        assert_eq!((region.language.as_str(), region.formats.as_str()), ("en_US.UTF-8", "vi_VN"));
        assert_eq!(parse("System Locale: LANG=en_US.UTF-8\n").unwrap().formats, "en_US.UTF-8");
        assert_eq!(parse("System Locale: n/a\n"), None);
    }

    #[test]
    fn a_locale_is_the_same_with_or_without_its_encoding() {
        assert!(same("vi_VN", "vi_VN.UTF-8"));
        assert!(same("vi_VN.utf8", "vi_VN.UTF-8"));
        assert!(!same("en_US.UTF-8", "en_GB.UTF-8"));
        assert!(!same("sr_RS.UTF-8@latin", "sr_RS.UTF-8"));
    }

    #[test]
    fn a_locale_is_called_by_its_language_and_country() {
        let about = "% comment\nlanguage   \"Vietnamese\"\nterritory  \"Vietnam\"\n";
        assert_eq!(named("vi_VN.UTF-8", about), "Vietnamese (Vietnam)");
        assert_eq!(named("eo.UTF-8", "language \"Esperanto\"\nterritory \"\"\n"), "Esperanto");
        assert_eq!(named("xx_YY.UTF-8", ""), "xx_YY");
        let about = "language \"American English\"\nterritory \"United States\"\n";
        assert_eq!(named("en_US.UTF-8", about), "English (United States)");
    }

    #[test]
    fn both_choices_are_always_written_together() {
        let order = set("en_US.UTF-8", "vi_VN.UTF-8");
        assert_eq!(order[..3], words(&["localectl", "set-locale", "LANG=en_US.UTF-8"]));
        assert_eq!(order.len(), 12);
        assert!(order[3..].iter().all(|word| word.starts_with("LC_") && word.ends_with("=vi_VN.UTF-8")));
    }

    #[test]
    fn money_is_written_the_local_way() {
        assert_eq!(money(",\n.\n₫\n0\n1\n").unwrap(), "1.234,50 ₫");
        assert_eq!(money(".\n,\n$\n1\n0\n").unwrap(), "$1,234.50");
        assert_eq!(money(""), None);
    }
}
