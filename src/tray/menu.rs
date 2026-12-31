use super::{Facts, told};
use zbus::OwnedVariant;

pub type Node = (i32, Facts, Vec<OwnedVariant>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Check(bool),
    Dot(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Line,
    Item { id: i32, label: String, on: bool, mark: Option<Mark>, inside: Option<Vec<Entry>> },
}

pub fn label(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        out.extend(if letter == '_' { letters.next() } else { Some(letter) });
    }
    out.replace(['\n', '\t'], " ")
}

pub fn entries((_, _, children): Node) -> Vec<Entry> {
    let mut list: Vec<Entry> = Vec::new();
    for child in children.into_iter().filter_map(|child| Node::try_from(child).ok()) {
        let Some(entry) = entry(child) else { continue };
        if entry != Entry::Line || list.last().is_some_and(|last| *last != Entry::Line) {
            list.push(entry);
        }
    }
    if list.last() == Some(&Entry::Line) {
        list.pop();
    }
    list
}

fn entry(node: Node) -> Option<Entry> {
    let facts = &node.1;
    let words = |key: &str| told::<String>(facts, key).unwrap_or_default();
    if !told(facts, "visible").unwrap_or(true) {
        return None;
    }
    if words("type") == "separator" {
        return Some(Entry::Line);
    }
    let on = told::<i32>(facts, "toggle-state") == Some(1);
    let mark = match words("toggle-type").as_str() {
        "checkmark" => Some(Mark::Check(on)),
        "radio" => Some(Mark::Dot(on)),
        _ => None,
    };
    let (id, label, enabled) = (node.0, label(&words("label")), told(facts, "enabled").unwrap_or(true));
    let deep = words("children-display") == "submenu" || !node.2.is_empty();
    let inside = deep.then(|| entries(node));
    (!label.trim().is_empty()).then_some(Entry::Item { id, label, on: enabled, mark, inside })
}

pub fn opens(label: &str) -> bool {
    let label = label.to_lowercase();
    ["open", "show", "restore", "mở", "hiện"].iter().any(|word| label.starts_with(word))
}

pub fn within<'a>(entries: &'a [Entry], way: &[i32]) -> Option<(&'a str, &'a [Entry])> {
    let (first, rest) = way.split_first()?;
    let (label, inside) = entries.iter().find_map(|entry| match entry {
        Entry::Item { id, label, inside: Some(inside), .. } if id == first => Some((label.as_str(), inside.as_slice())),
        _ => None,
    })?;
    if rest.is_empty() { Some((label, inside)) } else { within(inside, rest) }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::facts, *};
    use zbus::Variant;

    fn node(id: i32, list: &[(&str, Variant<'static>)], children: Vec<Node>) -> Node {
        let children = children.into_iter().map(|child| Variant::from(child).try_to_owned().unwrap()).collect();
        (id, facts(list), children)
    }

    fn line(id: i32) -> Node {
        node(id, &[("type", "separator".into())], vec![])
    }

    fn named(id: i32, label: &'static str) -> Node {
        node(id, &[("label", label.into())], vec![])
    }

    #[test]
    fn letters_marked_for_the_keyboard_read_as_plain_words() {
        assert_eq!(
            [label("_Quit"), label("Save _As"), label("a__b"), label("end_")],
            ["Quit", "Save As", "a_b", "end"]
        );
    }

    #[test]
    fn a_row_that_brings_up_the_window_is_recognised() {
        assert!(opens("Show Telegram") && opens("Open") && opens("Mở Zalo"));
        assert!(!opens("Quit") && !opens("Mute sounds"));
    }

    #[test]
    fn hidden_rows_go_and_lines_never_double_up() {
        let hidden = node(3, &[("label", "Secret".into()), ("visible", false.into())], vec![]);
        let root = node(0, &[], vec![line(1), named(2, "Open"), line(4), hidden, line(5), named(6, "Quit"), line(7)]);
        let labels: Vec<String> = entries(root)
            .iter()
            .map(|entry| if let Entry::Item { label, .. } = entry { label.clone() } else { "-".into() })
            .collect();
        assert_eq!(labels, ["Open", "-", "Quit"]);
    }

    #[test]
    fn rows_know_their_marks_and_what_is_inside() {
        let ticked = node(
            2,
            &[("label", "Mute".into()), ("toggle-type", "checkmark".into()), ("toggle-state", 1i32.into())],
            vec![],
        );
        let off = node(3, &[("label", "Later".into()), ("enabled", false.into())], vec![]);
        let deep =
            node(4, &[("label", "Status".into()), ("children-display", "submenu".into())], vec![named(5, "Away")]);
        let list = entries(node(0, &[], vec![ticked, off, deep]));
        assert!(matches!(&list[0], Entry::Item { mark: Some(Mark::Check(true)), on: true, inside: None, .. }));
        assert!(matches!(&list[1], Entry::Item { mark: None, on: false, .. }));
        let (title, inside) = within(&list, &[4]).unwrap();
        assert!(title == "Status" && matches!(&inside[0], Entry::Item { id: 5, .. }));
        assert!(within(&list, &[]).is_none() && within(&list, &[2]).is_none() && within(&list, &[4, 5]).is_none());
    }
}
