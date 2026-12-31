use gtk::{gio, prelude::*};

#[derive(Clone, Debug)]
pub struct Mark {
    pub file: gio::File,
    pub label: Option<String>,
}

pub fn parse(text: &str) -> Vec<Mark> {
    let lines = text.lines().map(str::trim).filter(|line| line.split(' ').next().is_some_and(|uri| uri.contains(":/")));
    let marks = lines.map(|line| {
        let (uri, label) = line.split_once(' ').unwrap_or((line, ""));
        Mark { file: gio::File::for_uri(uri), label: (!label.is_empty()).then(|| label.to_owned()) }
    });
    marks.collect()
}

pub fn write(marks: &[Mark]) -> String {
    let line = |mark: &Mark| match &mark.label {
        Some(label) => format!("{} {label}\n", mark.file.uri()),
        None => format!("{}\n", mark.file.uri()),
    };
    marks.iter().map(line).collect()
}

impl Mark {
    pub fn title(&self) -> String {
        let name = || self.file.basename().map(|name| name.to_string_lossy().into_owned());
        self.label.clone().or_else(name).unwrap_or_else(|| self.file.uri().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmarks_round_trip_with_and_without_labels() {
        let text = "file:///home/a/Projects Work\nfile:///home/a/B%20c\nsftp://box/srv My server\n";
        let marks = parse(text);
        assert_eq!(marks.len(), 3);
        assert_eq!(marks[0].label.as_deref(), Some("Work"));
        assert_eq!(marks.iter().map(Mark::title).collect::<Vec<_>>(), ["Work", "B c", "My server"]);
        assert_eq!(write(&marks), text);
    }

    #[test]
    fn broken_lines_are_skipped() {
        assert!(parse("\n   \nnot a uri\n").is_empty());
    }
}
