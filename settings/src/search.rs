use crate::places;
use niri_shell_tongue::{both, fold};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub place: usize,
    pub text: &'static str,
}

pub fn find(query: &str) -> Vec<Found> {
    let query = fold(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for (at, (_, place)) in places::all().enumerate() {
        let page = both(place.title).map(fold);
        for (row, text) in std::iter::once(&place.title).chain(place.holds).enumerate() {
            let own = both(text).map(fold);
            if let Some(rank) = rank(&words, &own, &page, row == 0) {
                found.push((rank, Found { place: at, text }));
            }
        }
    }
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, found)| found).collect()
}

fn rank(words: &[&str], own: &[String; 2], page: &[String; 2], is_page: bool) -> Option<u8> {
    let place = |word: &str, text: &String| {
        let starts = || text.split(|c: char| !c.is_alphanumeric()).any(|part| part.starts_with(word));
        let near = if text.starts_with(word) { 0 } else { u8::from(!starts()) + 1 };
        text.contains(word).then_some(near)
    };
    let best = |word: &str| own.iter().filter_map(|text| place(word, text)).min();
    if words.iter().all(|word| best(word).is_none()) {
        return None;
    }
    let known = |word: &&str| best(word).is_some() || page.iter().any(|text| text.contains(*word));
    let near = words.iter().filter_map(|word| best(word)).max().unwrap_or(0);
    words.iter().all(known).then_some(near * 2 + u8::from(!is_page))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(query: &str) -> Vec<(&'static str, &'static str)> {
        let name = |place: usize| places::all().nth(place).unwrap().1.id;
        find(query).iter().map(|found| (name(found.place), found.text)).collect()
    }

    #[test]
    fn a_page_comes_before_the_rows_inside_pages() {
        assert_eq!(found("dock")[0], ("dock", "Dock"));
        assert_eq!(found("mouse")[0], ("chuot", "Mouse & Touchpad"));
    }

    #[test]
    fn it_answers_in_both_languages_with_or_without_marks() {
        assert!(found("corner radius").contains(&("dock", "Corner radius")));
        assert_eq!(found("bo góc"), found("bo goc"));
        assert!(found("bo goc").contains(&("thanh-tren", "Corner radius")));
        assert_eq!(found("ÂM THANH")[0].0, "am-thanh");
    }

    #[test]
    fn a_page_name_narrows_down_a_row() {
        assert_eq!(found("dock blur"), [("dock", "Blur what is behind")]);
        assert_eq!(found("text dock"), [("dock", "Text size")]);
    }

    #[test]
    fn a_word_start_beats_the_middle_of_a_word() {
        let rows = found("light");
        let place = |text| rows.iter().position(|row| row.1 == text).unwrap();
        assert!(place("Light") < place("Night Light"));
    }

    #[test]
    fn nothing_typed_and_nothing_known_find_nothing() {
        assert_eq!(found("  "), []);
        assert_eq!(found("qwertyuiop"), []);
    }
}
