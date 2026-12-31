use super::facts::{Facts, WANTED};
use gtk::{gio, glib, prelude::*};
use std::{
    collections::VecDeque,
    path::Path,
    time::{Duration, Instant},
};

const EVERY: Duration = Duration::from_millis(120);
const LARGEST: u64 = 4 << 20;
const NOT_FILES: [&str; 3] = ["/proc", "/sys", "/dev"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum What {
    #[default]
    Any,
    Folders,
    Documents,
    Images,
    Audio,
    Videos,
    Archives,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub words: String,
    pub what: What,
    pub since: Option<i64>,
    pub hidden: bool,
    pub deep: bool,
    pub inside: bool,
}

pub fn fold(text: &str) -> String {
    let plain = glib::normalize(text, glib::NormalizeMode::All);
    let letters = plain.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c));
    letters.flat_map(char::to_lowercase).map(|c| if c == 'đ' { 'd' } else { c }).collect()
}

pub fn like(pattern: &str, name: &str) -> bool {
    let (pattern, name): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut at, mut star, mut from) = (0, None, 0);
    let mut here = 0;
    while here < name.len() {
        match pattern.get(at) {
            Some('*') => {
                star = Some(at);
                from = here;
                at += 1;
            }
            Some(&sign) if sign == '?' || sign == name[here] => {
                at += 1;
                here += 1;
            }
            _ => {
                let Some(star) = star else { return false };
                from += 1;
                here = from;
                at = star + 1;
            }
        }
    }
    pattern[at..].iter().all(|sign| *sign == '*')
}

pub fn score(name: &str, words: &[String], depth: u32) -> Option<i64> {
    let name = fold(name);
    if !words.iter().all(|word| name.contains(word.as_str())) {
        return None;
    }
    let first = words.first().map_or("", String::as_str);
    let edge = name.split(|c: char| !c.is_alphanumeric()).any(|part| part.starts_with(first));
    let base = if name.starts_with(first) {
        300
    } else if edge {
        200
    } else {
        100
    };
    Some(base - i64::from(depth.min(9)) * 10)
}

fn readable(facts: &Facts) -> bool {
    let known = facts.vague() || gio::content_type_is_a(&facts.kind, "text/plain");
    known && !facts.folder && (1..=LARGEST).contains(&facts.size)
}

fn tells(facts: &Facts, words: &[String]) -> bool {
    let text = facts.file.path().and_then(|path| std::fs::read_to_string(path).ok());
    text.filter(|text| !text.contains('\0')).is_some_and(|text| {
        let text = if text.is_ascii() { text.to_ascii_lowercase() } else { fold(&text) };
        words.iter().all(|word| text.contains(word.as_str()))
    })
}

impl What {
    pub fn fits(self, folder: bool, kind: &str) -> bool {
        let any = |parts: &[&str]| parts.iter().any(|part| kind.contains(part));
        match self {
            Self::Any => true,
            Self::Folders => folder,
            Self::Documents => any(&[
                "text/",
                "/pdf",
                "msword",
                "officedocument",
                "opendocument",
                "ms-excel",
                "powerpoint",
                "/rtf",
                "epub",
            ]),
            Self::Images => kind.starts_with("image/"),
            Self::Audio => kind.starts_with("audio/"),
            Self::Videos => kind.starts_with("video/"),
            Self::Archives => super::archive::opens(kind),
        }
    }
}

pub fn walk(root: &gio::File, query: &Query, cancel: &gio::Cancellable, mut found: impl FnMut(Vec<Facts>)) {
    let words: Vec<String> = fold(&query.words).split_whitespace().map(str::to_owned).collect();
    let mut folders = VecDeque::from([(root.clone(), String::new(), 0)]);
    let mut ready = Vec::new();
    let mut last = Instant::now();
    while let Some((folder, place, depth)) = folders.pop_front() {
        let Ok(items) = folder.enumerate_children(WANTED, gio::FileQueryInfoFlags::NONE, Some(cancel)) else {
            if cancel.is_cancelled() {
                return;
            }
            continue;
        };
        for info in items.map_while(Result::ok) {
            if cancel.is_cancelled() {
                return;
            }
            let file = folder.child(info.name());
            let mut facts = Facts::read(file, &info);
            if facts.hidden && !query.hidden {
                continue;
            }
            let real = !facts.file.path().is_some_and(|path| NOT_FILES.iter().any(|not| path == Path::new(not)));
            if query.deep && facts.folder && !facts.link && real {
                let below = if place.is_empty() { facts.name.clone() } else { format!("{place}/{}", facts.name) };
                folders.push_back((facts.file.clone(), below, depth + 1));
            }
            let fresh = query.since.is_none_or(|since| facts.modified >= since);
            if !fresh || !query.what.fits(facts.folder, &facts.kind) {
                continue;
            }
            let named = score(&facts.name, &words, depth);
            let told = || (query.inside && readable(&facts) && tells(&facts, &words)).then_some(-i64::from(depth));
            if let Some(rank) = named.or_else(told) {
                facts.rank = rank;
                facts.place.clone_from(&place);
                ready.push(facts);
            }
        }
        if !ready.is_empty() && last.elapsed() > EVERY {
            found(std::mem::take(&mut ready));
            last = Instant::now();
        }
    }
    if !ready.is_empty() {
        found(ready);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scratch::Scratch;
    use std::os::unix::fs::symlink;

    #[test]
    fn patterns_match_whole_names() {
        for (pattern, name) in [
            ("*.png", "a.png"),
            ("file??.txt", "file01.txt"),
            ("*", ""),
            ("*a*b", "xaxbxb"),
            ("ảnh*", "ảnh 1"),
            ("a**", "a"),
        ] {
            assert!(like(pattern, name), "{pattern} {name}");
        }
        for (pattern, name) in
            [("*.png", "a.png.txt"), ("file??.txt", "file1.txt"), ("a", "ab"), ("?", ""), ("*a*b", "xaxbx")]
        {
            assert!(!like(pattern, name), "{pattern} {name}");
        }
    }

    fn names(scratch: &Scratch, query: Query) -> Vec<(String, String)> {
        let mut all = Vec::new();
        walk(&scratch.gio(""), &query, &gio::Cancellable::new(), |some| all.extend(some));
        all.sort_by_key(|facts| std::cmp::Reverse(facts.rank));
        all.into_iter().map(|facts| (facts.name, facts.place)).collect()
    }

    fn query(words: &str) -> Query {
        Query { words: words.into(), deep: true, ..Query::default() }
    }

    #[test]
    fn accents_and_case_do_not_matter() {
        assert_eq!(fold("Tiếng Việt Đẹp"), "tieng viet dep");
        assert!(score("Đề cương ôn tập.docx", &["cuong".into(), "de".into()], 0).is_some());
        assert!(score("notes.txt", &["note".into(), "xyz".into()], 0).is_none());
    }

    #[test]
    fn better_matches_rank_higher() {
        let rank = |name: &str, depth: u32| score(name, &["note".into()], depth).unwrap();
        assert!(rank("notes.txt", 0) > rank("my notes.txt", 0));
        assert!(rank("my notes.txt", 0) > rank("keynote.txt", 0));
        assert!(rank("notes.txt", 0) > rank("notes.txt", 2));
    }

    #[test]
    fn looks_into_subfolders_but_not_hidden_ones_or_links() {
        let scratch = Scratch::new();
        scratch.write("notes.txt", "x");
        scratch.write("a/b/my notes.md", "x");
        scratch.write(".secret/notes.txt", "x");
        symlink(scratch.at("a"), scratch.at("loop")).unwrap();
        symlink(scratch.at(""), scratch.at("a/up")).unwrap();
        let found = names(&scratch, query("NOTE"));
        assert_eq!(found, [("notes.txt".into(), String::new()), ("my notes.md".into(), "a/b".into())]);
        let all = names(&scratch, Query { hidden: true, ..query("note") });
        assert_eq!(all.len(), 3);
        assert_eq!(names(&scratch, Query { deep: false, ..query("note") }).len(), 1);
    }

    #[test]
    fn filters_by_kind_and_age() {
        let scratch = Scratch::new();
        scratch.write("report.pdf", "x");
        scratch.write("report.png", "x");
        scratch.folder("report");
        let only = |what| names(&scratch, Query { what, ..query("report") }).into_iter().map(|(name, _)| name);
        assert_eq!(only(What::Folders).collect::<Vec<_>>(), ["report"]);
        assert_eq!(only(What::Images).collect::<Vec<_>>(), ["report.png"]);
        assert_eq!(only(What::Documents).collect::<Vec<_>>(), ["report.pdf"]);
        let later = glib::DateTime::now_local().unwrap().to_unix() + 60;
        assert!(names(&scratch, Query { since: Some(later), ..query("report") }).is_empty());
    }

    #[test]
    fn text_inside_files_is_found_after_names() {
        let scratch = Scratch::new();
        scratch.write("a/hop.md", "Họp nhóm\nngày mai: Đặt phòng");
        scratch.write("LICENSE", "please DAT the PHONG");
        scratch.write("dat phong.txt", "");
        scratch.write("mot nua.txt", "đặt bàn");
        scratch.write("anh.png", "dat phong");
        std::fs::write(scratch.at("may.bin"), b"dat phong\0").unwrap();
        std::fs::write(scratch.at("to.txt"), "dat phong ".repeat(LARGEST as usize / 8)).unwrap();
        let inside = |words: &str| names(&scratch, Query { inside: true, ..query(words) });
        let found: Vec<String> = inside("đặt phòng").into_iter().map(|(name, _)| name).collect();
        assert_eq!(found, ["dat phong.txt", "LICENSE", "hop.md"]);
        assert_eq!(names(&scratch, query("đặt phòng")).len(), 1);
        assert_eq!(inside("").len(), names(&scratch, query("")).len());
    }

    #[test]
    fn stops_when_told() {
        let scratch = Scratch::new();
        scratch.write("a/notes.txt", "x");
        let cancel = gio::Cancellable::new();
        cancel.cancel();
        walk(&scratch.gio(""), &query("note"), &cancel, |_| panic!("kept going"));
    }
}
