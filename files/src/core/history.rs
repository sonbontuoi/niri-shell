use super::trash::Kept;
use gtk::{gio, prelude::*};

#[derive(Clone, Debug)]
pub enum Step {
    Moved { from: gio::File, to: gio::File },
    Present(gio::File),
    Absent { file: gio::File, kept: Kept },
}

impl PartialEq for Step {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Moved { from, to }, Self::Moved { from: start, to: end }) => from.equal(start) && to.equal(end),
            (Self::Present(own), Self::Present(other)) => own.equal(other),
            (Self::Absent { kept, .. }, Self::Absent { kept: other, .. }) => kept == other,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Deed {
    pub label: String,
    pub steps: Vec<Step>,
}

#[derive(Clone, Default)]
pub struct History {
    past: Vec<Deed>,
    future: Vec<Deed>,
}

impl History {
    pub fn add(&mut self, deed: Deed) {
        if !deed.steps.is_empty() {
            self.past.push(deed);
            self.future.clear();
        }
    }

    pub fn undo(&mut self) -> Option<Deed> {
        self.past.pop()
    }

    pub fn redo(&mut self) -> Option<Deed> {
        self.future.pop()
    }

    pub fn undone(&mut self, deed: Deed) {
        if !deed.steps.is_empty() {
            self.future.push(deed);
        }
    }

    pub fn redone(&mut self, deed: Deed) {
        if !deed.steps.is_empty() {
            self.past.push(deed);
        }
    }

    pub fn labels(&self) -> (Option<&str>, Option<&str>) {
        (self.past.last().map(|deed| deed.label.as_str()), self.future.last().map(|deed| deed.label.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deed(label: &str) -> Deed {
        Deed { label: label.into(), steps: vec![Step::Present(gio::File::for_path("/khong-co/a"))] }
    }

    #[test]
    fn walks_back_and_forward() {
        let mut history = History::default();
        history.add(deed("copy"));
        history.add(deed("rename"));
        assert_eq!(history.labels(), (Some("rename"), None));
        let back = history.undo().unwrap();
        assert_eq!(back.label, "rename");
        history.undone(back);
        assert_eq!(history.labels(), (Some("copy"), Some("rename")));
        let again = history.redo().unwrap();
        history.redone(again);
        assert_eq!(history.labels(), (Some("rename"), None));
    }

    #[test]
    fn a_new_deed_forgets_the_future() {
        let mut history = History::default();
        history.add(deed("copy"));
        let back = history.undo().unwrap();
        history.undone(back);
        history.add(deed("trash"));
        assert_eq!(history.labels(), (Some("trash"), None));
        assert!(history.redo().is_none());
    }

    #[test]
    fn nothing_done_means_nothing_kept() {
        let mut history = History::default();
        history.add(Deed { label: "copy".into(), steps: vec![] });
        assert_eq!(history.labels(), (None, None));
        assert!(history.undo().is_none());
    }
}
