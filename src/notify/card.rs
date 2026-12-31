use super::{Note, Urgency};
use crate::{
    anim::clear,
    render::{self, CLEAR, Painter, RED, TEXT, WHITE, rgba},
    view::Rect,
};
use chrono::{DateTime, Local};
use niri_shell_tongue::say;
use std::sync::Arc;
use tiny_skia::{Pixmap, PixmapMut};

pub const TALLEST: f32 = PAD * 2.0 + 15.0 + 18.0 + MOST_LINES as f32 * LINE + BUTTON + 9.0;
const PAD: f32 = 12.0;
const ICON: f32 = 40.0;
const INDENT: f32 = PAD + ICON + 12.0;
const BADGE: f32 = 18.0;
const BUTTON: f32 = 30.0;
const CLOSE: f32 = 24.0;
const LINE: f32 = 16.5;
const MOST_LINES: usize = 3;
const MOST_BUTTONS: usize = 3;
pub const CLOSE_ICON: &str = "window-close-symbolic";
pub const BELL: &str = "preferences-system-notifications-symbolic";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Close,
    Button(usize),
    Body,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub id: u32,
    app: String,
    title: String,
    lines: Vec<String>,
    buttons: Vec<String>,
    picture: Option<Arc<Pixmap>>,
    look: Option<Arc<Pixmap>>,
    at: DateTime<Local>,
    urgent: bool,
    pub width: f32,
}

pub fn wrap(measure: &dyn Fn(&str) -> f32, text: &str, room: f32, most: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for part in text.lines() {
        let mut line = String::new();
        for word in part.split_whitespace() {
            let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if measure(&longer) <= room {
                line = longer;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            for letter in word.chars() {
                if !line.is_empty() && measure(&format!("{line}{letter}")) > room {
                    lines.push(std::mem::take(&mut line));
                }
                line.push(letter);
            }
        }
        lines.push(line);
        if lines.len() > most {
            break;
        }
    }
    if lines.len() > most {
        lines.truncate(most);
        if let Some(last) = lines.last_mut() {
            while !last.is_empty() && measure(&format!("{last}…")) > room {
                last.pop();
            }
            *last = format!("{}…", last.trim_end());
        }
    }
    lines
}

pub fn age(at: DateTime<Local>, now: DateTime<Local>) -> String {
    let minutes = (now - at).num_minutes();
    match minutes {
        ..1 => say!("now").into(),
        1..60 => say!("{}m", minutes),
        60..1440 => say!("{}h", minutes / 60),
        _ => crate::calendar::written(|form| at.format(form).to_string(), "%b %-d", "%-d/%-m"),
    }
}

impl Card {
    pub fn new(note: &Note, width: f32, painter: &Painter) -> Self {
        let room = width - INDENT - PAD;
        Self {
            id: note.id,
            app: render::shortened(painter, &note.app, 10.5, room - 50.0),
            title: render::shortened(painter, &note.title, 13.5, room),
            lines: wrap(&|text| painter.measure(text, 12.5), &note.body, room, MOST_LINES),
            buttons: note.buttons().take(MOST_BUTTONS).map(|(_, label)| label.clone()).collect(),
            picture: note.picture.clone(),
            look: note.look.clone(),
            at: note.at,
            urgent: note.urgency == Urgency::Critical,
            width,
        }
    }

    fn words_height(&self) -> f32 {
        let title = if self.title.is_empty() { 0.0 } else { 18.0 };
        (15.0 + title + self.lines.len() as f32 * LINE).max(ICON)
    }

    pub fn height(&self) -> f32 {
        let buttons = if self.buttons.is_empty() { 0.0 } else { BUTTON + 9.0 };
        (PAD * 2.0 + self.words_height() + buttons).ceil()
    }

    pub fn place(&self, at: Rect, part: Part) -> Rect {
        match part {
            Part::Body => at,
            Part::Close => Rect { x: at.x + at.w - CLOSE - 7.0, y: at.y + 6.0, w: CLOSE, h: CLOSE },
            Part::Button(index) => {
                let count = self.buttons.len().max(1) as f32;
                let w = (at.w - INDENT - PAD - 6.0 * (count - 1.0)) / count;
                let x = at.x + INDENT + (w + 6.0) * index as f32;
                Rect { x, y: at.y + PAD + self.words_height() + 9.0, w, h: BUTTON }
            }
        }
    }

    pub fn parts(&self, at: Rect) -> Vec<(Part, Rect)> {
        let small = (0..self.buttons.len()).map(Part::Button).chain([Part::Close]);
        small.chain([Part::Body]).map(|part| (part, self.place(at, part))).collect()
    }

    pub fn part(&self, at: Rect, x: f32, y: f32) -> Option<Part> {
        self.parts(at).into_iter().find(|(_, spot)| spot.has(x, y)).map(|(part, _)| part)
    }

    pub fn spot(&self, at: Rect, part: Part) -> Option<(Rect, f32)> {
        let radius = match part {
            Part::Body => return None,
            Part::Close => CLOSE / 2.0,
            Part::Button(_) => 10.0,
        };
        Some((self.place(at, part), radius))
    }

    pub fn paint_ground(&self, canvas: &mut PixmapMut, at: Rect, seen: f32, scale: f32) {
        for index in 0..self.buttons.len() {
            render::pane(canvas, self.place(at, Part::Button(index)), 10.0, CLEAR, seen, scale);
        }
    }

    pub fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, at: Rect, (seen, over): (f32, f32), scale: f32) {
        let icon = Rect { x: at.x + PAD, y: at.y + PAD, w: ICON, h: ICON };
        let badge = Rect { x: icon.x + ICON - BADGE + 4.0, y: icon.y + ICON - BADGE + 4.0, w: BADGE, h: BADGE };
        match (&self.picture, &self.look) {
            (Some(picture), look) => {
                render::picture(canvas, picture, icon, 11.0, seen, scale);
                if let Some(look) = look {
                    render::picture(canvas, look, badge, 0.0, seen, scale);
                }
            }
            (None, Some(look)) => render::picture(canvas, look, icon, 0.0, seen, scale),
            (None, None) => {
                render::fill(canvas, icon, ICON / 2.0, rgba(WHITE, 0.1 * seen), scale);
                let bell = Rect { x: icon.x + 12.0, y: icon.y + 12.0, w: 16.0, h: 16.0 };
                painter.glyph(canvas, BELL, bell, 0.85 * seen, scale);
            }
        }

        let x = at.x + INDENT;
        let color = if self.urgent { RED } else { TEXT };
        painter.text(canvas, &self.app, (x, at.y + PAD + 9.5), 10.5, (color, 0.6 * seen), scale);
        let age = age(self.at, Local::now());
        let age_at = (at.x + at.w - PAD - painter.measure(&age, 10.5), at.y + PAD + 9.5);
        painter.text(canvas, &age, age_at, 10.5, (TEXT, 0.5 * seen * clear(over)), scale);
        let close = self.place(at, Part::Close);
        let cross = Rect { x: close.x + 5.0, y: close.y + 5.0, w: 14.0, h: 14.0 };
        painter.glyph(canvas, CLOSE_ICON, cross, 0.85 * seen * clear(1.0 - over), scale);

        let mut line = at.y + PAD + 28.0;
        if !self.title.is_empty() {
            painter.text(canvas, &self.title, (x, line), 13.5, (TEXT, seen), scale);
            line += 17.5;
        }
        for text in &self.lines {
            painter.text(canvas, text, (x, line), 12.5, (TEXT, 0.72 * seen), scale);
            line += LINE;
        }
        for (index, label) in self.buttons.iter().enumerate() {
            let r = self.place(at, Part::Button(index));
            let label = render::shortened(painter, label, 12.0, r.w - 12.0);
            let label_at = (r.x + (r.w - painter.measure(&label, 12.0)) / 2.0, r.y + 19.5);
            painter.text(canvas, &label, label_at, 12.0, (TEXT, seen), scale);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letters(text: &str) -> f32 {
        text.chars().count() as f32
    }

    fn card(buttons: &[&str]) -> Card {
        let actions = buttons.iter().map(|name| (name.to_string(), name.to_string())).collect();
        let note = Note { id: 4, title: "Lan".into(), body: "đi\nđâu".into(), actions, ..Note::default() };
        Card::new(&note, 360.0, &Painter::default())
    }

    #[test]
    fn long_words_break_and_the_last_line_says_there_is_more() {
        assert_eq!(wrap(&letters, "một hai ba bốn", 7.0, 3), ["một hai", "ba bốn"]);
        assert_eq!(wrap(&letters, "https://dài", 5.0, 9), ["https", "://dà", "i"]);
        assert_eq!(wrap(&letters, "một hai ba bốn năm", 7.0, 2), ["một hai", "ba bốn…"]);
        assert_eq!(wrap(&letters, "a\nb\nc", 7.0, 2), ["a", "b…"]);
        assert!(wrap(&letters, "", 7.0, 2).is_empty());
    }

    #[test]
    fn the_time_is_short() {
        let now = Local::now();
        let ago = |minutes| age(now - chrono::TimeDelta::minutes(minutes), now);
        assert_eq!([ago(0), ago(5), ago(125)], ["now", "5m", "2h"]);
        assert!(ago(5000).contains(' '));
    }

    #[test]
    fn every_part_lies_inside_and_is_hit_where_it_is_drawn() {
        for buttons in [&[][..], &["Trả lời"], &["a", "b", "c", "d"]] {
            let card = card(buttons);
            let at = Rect { x: 12.0, y: 30.0, w: 360.0, h: card.height() };
            let parts: Vec<Part> = (0..buttons.len().min(3)).map(Part::Button).chain([Part::Close]).collect();
            for part in parts {
                let (r, _) = card.spot(at, part).unwrap();
                assert!(r.x >= at.x && r.x + r.w <= at.x + at.w && r.y >= at.y && r.y + r.h <= at.y + at.h);
                assert_eq!(card.part(at, r.x + r.w / 2.0, r.y + r.h / 2.0), Some(part));
            }
            assert_eq!(card.part(at, at.x + 20.0, at.y + 20.0), Some(Part::Body));
            assert_eq!(card.part(at, at.x - 2.0, at.y), None);
        }
        assert!(card(&["a"]).height() > card(&[]).height());
    }
}
