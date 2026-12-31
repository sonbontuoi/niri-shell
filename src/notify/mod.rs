pub mod bubble;
pub mod card;
pub mod server;
pub mod talkers;

use chrono::{DateTime, Local};
use std::{sync::Arc, time::Duration};
use tiny_skia::Pixmap;

const MOST: usize = 100;
const USUAL: Duration = Duration::from_secs(6);
const SHORTEST: Duration = Duration::from_secs(3);
const LONGEST: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Urgency {
    Low,
    #[default]
    Normal,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Expired = 1,
    Dismissed = 2,
    Asked = 3,
    Lost = 4,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub entry: String,
    pub icon: String,
    pub picture: Option<Arc<Pixmap>>,
    pub look: Option<Arc<Pixmap>>,
    pub title: String,
    pub body: String,
    pub actions: Vec<(String, String)>,
    pub urgency: Urgency,
    pub passing: bool,
    pub stays: bool,
    pub hushed: bool,
    pub lasts: Option<Duration>,
    pub at: DateTime<Local>,
    pub seen: bool,
}

impl Note {
    pub fn buttons(&self) -> impl Iterator<Item = &(String, String)> {
        self.actions.iter().filter(|(key, label)| key != "default" && !label.is_empty())
    }

    pub fn opens(&self) -> bool {
        self.actions.iter().any(|(key, _)| key == "default")
    }
}

pub fn lasting(asked: i32, urgency: Urgency) -> Option<Duration> {
    match asked {
        0 => None,
        _ if urgency == Urgency::Critical => None,
        1.. => Some(Duration::from_millis(asked as u64).clamp(SHORTEST, LONGEST)),
        _ => Some(USUAL),
    }
}

pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['<', '&']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (said, used) = if rest.starts_with('<') { tag(rest) } else { entity(rest) }.unwrap_or((&rest[..1], 1));
        out.push_str(said);
        rest = &rest[used..];
    }
    out.push_str(rest);
    out.split('\n').map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n")
}

fn tag(text: &str) -> Option<(&'static str, usize)> {
    let inside = &text[1..text.find('>')?];
    let name = inside.trim_start_matches('/').split([' ', '/']).next()?;
    let known = ["b", "i", "u", "a", "img", "br", "p", "span"].contains(&name.to_lowercase().as_str());
    known.then(|| (if matches!(name, "br" | "p") { "\n" } else { "" }, inside.len() + 2))
}

fn entity(text: &str) -> Option<(&'static str, usize)> {
    let known = [("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&"), ("&quot;", "\""), ("&apos;", "'"), ("&#39;", "'")];
    known.into_iter().find(|(name, _)| text.starts_with(name)).map(|(name, said)| (said, name.len()))
}

fn shows(note: &Note, quiet: bool) -> bool {
    !quiet || note.urgency == Urgency::Critical
}

#[derive(Debug, Default)]
pub struct Book {
    notes: Vec<Note>,
    showing: Vec<u32>,
}

impl Book {
    pub fn rings(&self, note: &Note, quiet: bool) -> bool {
        shows(note, quiet) && !note.hushed && !self.showing.contains(&note.id)
    }

    pub fn take(&mut self, note: Note, quiet: bool) -> Vec<u32> {
        let id = note.id;
        let loud = shows(&note, quiet);
        self.forget(id);
        if !loud && note.passing {
            return vec![id];
        }
        self.notes.insert(0, note);
        if loud {
            self.showing.push(id);
        }
        let extra = self.notes.split_off(self.notes.len().min(MOST));
        let lost: Vec<u32> = extra.into_iter().map(|note| note.id).collect();
        self.showing.retain(|id| !lost.contains(id));
        lost
    }

    fn forget(&mut self, id: u32) -> bool {
        self.showing.retain(|known| *known != id);
        let before = self.notes.len();
        self.notes.retain(|note| note.id != id);
        self.notes.len() < before
    }

    pub fn hide(&mut self, id: u32) -> bool {
        self.showing.retain(|known| *known != id);
        self.note(id).is_some_and(|note| note.passing) && self.forget(id)
    }

    pub fn remove(&mut self, id: u32) -> bool {
        self.forget(id)
    }

    pub fn clear(&mut self) -> Vec<u32> {
        self.showing.clear();
        std::mem::take(&mut self.notes).into_iter().map(|note| note.id).collect()
    }

    pub fn note(&self, id: u32) -> Option<&Note> {
        self.notes.iter().find(|note| note.id == id)
    }

    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    pub fn showing(&self) -> impl Iterator<Item = &Note> {
        self.showing.iter().filter_map(|id| self.note(*id))
    }

    pub fn stack(&self) -> Vec<&Note> {
        let mut notes: Vec<&Note> = self.showing().collect();
        notes.reverse();
        notes.sort_by_key(|note| note.urgency != Urgency::Critical);
        notes
    }

    pub fn crowd(&self, most: usize) -> Vec<u32> {
        self.stack().into_iter().skip(most).map(|note| note.id).collect()
    }

    pub fn unread(&self) -> usize {
        self.notes.iter().filter(|note| !note.seen).count()
    }

    pub fn read_all(&mut self) {
        self.notes.iter_mut().for_each(|note| note.seen = true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: u32) -> Note {
        Note { id, title: format!("số {id}"), ..Note::default() }
    }

    fn ids(book: &Book) -> (Vec<u32>, Vec<u32>) {
        (book.notes().iter().map(|note| note.id).collect(), book.showing().map(|note| note.id).collect())
    }

    #[test]
    fn it_keeps_what_was_shown_and_replaces_in_place_of_the_old_one() {
        let mut book = Book::default();
        [1, 2, 3].into_iter().for_each(|id| assert!(book.take(note(id), false).is_empty()));
        assert_eq!((ids(&book), book.unread()), ((vec![3, 2, 1], vec![1, 2, 3]), 3));
        book.take(Note { title: "mới".into(), ..note(1) }, false);
        assert_eq!((ids(&book), book.note(1).unwrap().title.as_str()), ((vec![1, 3, 2], vec![2, 3, 1]), "mới"));
        assert!(!book.hide(2) && book.remove(3) && !book.remove(3));
        assert_eq!(ids(&book), (vec![1, 2], vec![1]));
        book.read_all();
        assert_eq!((book.unread(), book.clear(), book.notes().len()), (0, vec![1, 2], 0));
    }

    #[test]
    fn passing_ones_leave_nothing_and_old_ones_make_room() {
        let mut book = Book::default();
        book.take(Note { passing: true, ..note(1) }, false);
        assert!(book.hide(1) && book.notes().is_empty());
        for id in 1..=MOST as u32 {
            book.take(note(id), false);
        }
        assert_eq!(book.take(note(500), false), [1]);
        assert_eq!((book.notes().len(), book.note(1)), (MOST, None));
    }

    #[test]
    fn a_sound_goes_with_what_newly_appears() {
        let mut book = Book::default();
        assert!(book.rings(&note(1), false) && !book.rings(&note(1), true));
        assert!(book.rings(&Note { urgency: Urgency::Critical, ..note(1) }, true));
        assert!(!book.rings(&Note { hushed: true, ..note(1) }, false));
        book.take(note(1), false);
        assert!(!book.rings(&note(1), false));
        book.hide(1);
        assert!(book.rings(&note(1), false));
    }

    #[test]
    fn quiet_keeps_them_silent_but_for_urgent_ones() {
        let mut book = Book::default();
        book.take(note(1), true);
        book.take(Note { urgency: Urgency::Critical, ..note(2) }, true);
        assert_eq!(ids(&book), (vec![2, 1], vec![2]));
        assert_eq!(book.take(Note { passing: true, ..note(3) }, true), [3]);
        assert_eq!(ids(&book).0, [2, 1]);
    }

    #[test]
    fn time_on_screen_follows_the_app_within_reason() {
        let secs = |asked, urgency| lasting(asked, urgency).map(|time| time.as_secs());
        assert_eq!([secs(-1, Urgency::Normal), secs(0, Urgency::Normal)], [Some(6), None]);
        assert_eq!([secs(500, Urgency::Low), secs(90_000, Urgency::Normal)], [Some(3), Some(20)]);
        assert_eq!(secs(5000, Urgency::Critical), None);
    }

    #[test]
    fn markup_is_dropped_and_words_stay() {
        assert_eq!(plain("<b>Lan</b>: đi &lt;đâu&gt; <a href=\"https://a.b/?c=1\">đây</a>"), "Lan: đi <đâu> đây");
        assert_eq!(plain("a < b && c > d"), "a < b && c > d");
        assert_eq!(plain("một<br/>hai\n\n  ba <3"), "một\nhai\nba <3");
        assert_eq!(plain("ảnh <img src=\"x.png\" alt=\"y\"/>đẹp &amp; to"), "ảnh đẹp & to");
    }

    #[test]
    fn the_default_action_is_not_a_button() {
        let actions = [("default", "Open"), ("reply", "Reply"), ("x", "")];
        let actions = actions.map(|(key, label)| (key.to_owned(), label.to_owned())).to_vec();
        let note = Note { actions, ..note(1) };
        assert!(note.opens() && note.buttons().map(|(key, _)| key.as_str()).eq(["reply"]));
    }

    #[test]
    fn urgent_ones_stay_on_top_and_the_oldest_make_room() {
        let mut book = Book::default();
        for (id, urgency) in [(1, Urgency::Critical), (2, Urgency::Normal), (3, Urgency::Normal), (4, Urgency::Normal)]
        {
            book.take(Note { id, urgency, ..Note::default() }, false);
        }
        assert_eq!(book.crowd(3), [2]);
        book.hide(2);
        assert_eq!(book.stack().iter().map(|note| note.id).collect::<Vec<_>>(), [1, 4, 3]);
        assert!(book.crowd(3).is_empty() && book.note(2).is_some());
    }
}
