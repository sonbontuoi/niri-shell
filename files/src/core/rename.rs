use super::names;
use std::collections::{HashMap, HashSet};

pub const ORIGINAL: &str = "[Original file name]";
pub const COUNTERS: [&str; 3] = ["[1, 2, 3]", "[01, 02, 03]", "[001, 002, 003]"];

#[derive(Clone, Debug)]
pub enum Rule {
    Template(String),
    Replace { find: String, with: String },
}

pub fn apply(rule: &Rule, names: &[(String, bool)]) -> Vec<String> {
    let all = names.iter().enumerate();
    all.map(|(at, (name, folder))| match rule {
        Rule::Replace { find, .. } if find.is_empty() => name.clone(),
        Rule::Replace { find, with } => name.replace(find.as_str(), with),
        Rule::Template(template) => {
            let (stem, end) = names::split(name, *folder);
            filled(template, stem, at + 1) + end
        }
    })
    .collect()
}

fn filled(template: &str, stem: &str, number: usize) -> String {
    let mut text = String::new();
    let mut rest = template;
    while let Some(next) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix(ORIGINAL) {
            text.push_str(stem);
            rest = after;
        } else if let Some((width, after)) =
            COUNTERS.iter().enumerate().find_map(|(at, token)| Some((at + 1, rest.strip_prefix(token)?)))
        {
            text.push_str(&format!("{number:0width$}"));
            rest = after;
        } else {
            text.push(next);
            rest = &rest[next.len_utf8()..];
        }
    }
    text
}

pub fn clashes(old: &[String], new: &[String], taken: impl Fn(&str) -> bool) -> Vec<usize> {
    let mut uses: HashMap<&str, u32> = HashMap::new();
    new.iter().for_each(|name| *uses.entry(name).or_default() += 1);
    let leaving: HashSet<&str> = old.iter().map(String::as_str).collect();
    let bad = |name: &String| {
        let odd = matches!(name.as_str(), "" | "." | "..") || name.contains('/') || name.len() > names::LONGEST;
        odd || uses[name.as_str()] > 1 || (!leaving.contains(name.as_str()) && taken(name))
    };
    new.iter().enumerate().filter(|(_, name)| bad(name)).map(|(at, _)| at).collect()
}

pub fn plan(pairs: &[(String, String)], spare: impl Fn(usize) -> String) -> Vec<(String, String)> {
    let mut moves = Vec::new();
    let mut waiting: Vec<(String, String)> = pairs.iter().filter(|(from, to)| from != to).cloned().collect();
    let mut parked = 0;
    while !waiting.is_empty() {
        let busy: HashSet<String> = waiting.iter().map(|(from, _)| from.clone()).collect();
        let (free, stuck): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|(_, to)| !busy.contains(to));
        waiting = stuck;
        if free.is_empty() {
            let aside = spare(parked);
            parked += 1;
            moves.push((waiting[0].0.clone(), aside.clone()));
            waiting[0].0 = aside;
        }
        moves.extend(free);
    }
    moves
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn files() -> Vec<(String, bool)> {
        vec![("trip.jpg".into(), false), ("day two.tar.gz".into(), false), ("Old.Stuff".into(), true)]
    }

    #[test]
    fn templates_keep_the_extension() {
        let named = |template: &str| apply(&Rule::Template(template.into()), &files());
        assert_eq!(named("[Original file name]"), ["trip.jpg", "day two.tar.gz", "Old.Stuff"]);
        assert_eq!(named("Hanoi [1, 2, 3]"), ["Hanoi 1.jpg", "Hanoi 2.tar.gz", "Hanoi 3"]);
        assert_eq!(named("[001, 002, 003] [Original file name]")[1], "002 day two.tar.gz");
    }

    #[test]
    fn a_name_that_looks_like_a_token_is_left_alone() {
        let odd = [("a [1, 2, 3].txt".to_owned(), false)];
        assert_eq!(apply(&Rule::Template("[Original file name] [01, 02, 03]".into()), &odd), ["a [1, 2, 3] 01.txt"]);
    }

    #[test]
    fn replacing_text_ignores_an_empty_search() {
        let swap = |find: &str, with: &str| apply(&Rule::Replace { find: find.into(), with: with.into() }, &files());
        assert_eq!(swap("day", "night"), ["trip.jpg", "night two.tar.gz", "Old.Stuff"]);
        assert_eq!(swap("", "x"), ["trip.jpg", "day two.tar.gz", "Old.Stuff"]);
    }

    #[test]
    fn finds_names_used_twice_or_already_there() {
        let old = ["a", "b", "c"].map(str::to_owned);
        let new = |names: [&str; 3]| names.map(str::to_owned);
        let taken = |name: &str| ["a", "b", "c", "other"].contains(&name);
        assert_eq!(clashes(&old, &new(["x", "x", "y"]), taken), [0, 1]);
        assert_eq!(clashes(&old, &new(["b", "c", "a"]), taken), [] as [usize; 0]);
        assert_eq!(clashes(&old, &new(["other", "b", "c"]), taken), [0]);
        assert_eq!(clashes(&old, &new(["", "b", "p/q"]), taken), [0, 2]);
    }

    #[test]
    fn chains_and_swaps_never_overwrite() {
        for pairs in [
            vec![("a", "b"), ("b", "c"), ("c", "d")],
            vec![("a", "b"), ("b", "a")],
            vec![("a", "b"), ("b", "c"), ("c", "a"), ("d", "e")],
            vec![("a", "a"), ("b", "x")],
        ] {
            let pairs: Vec<(String, String)> = pairs.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect();
            let mut disk: BTreeMap<String, String> =
                pairs.iter().map(|(from, _)| (from.clone(), from.clone())).collect();
            for (from, to) in plan(&pairs, |n| format!("tmp{n}")) {
                let file = disk.remove(&from).unwrap();
                assert!(disk.insert(to.clone(), file).is_none(), "{to} was overwritten in {pairs:?}");
            }
            for (from, to) in &pairs {
                assert_eq!(disk.get(to), Some(from), "{pairs:?}");
            }
        }
    }
}
