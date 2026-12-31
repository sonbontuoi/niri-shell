use crate::{
    anim::Spring,
    render::{self, BLUE, CLEAR, Painter, TEXT, WHITE, rgba},
    view::Rect,
};
use smithay_client_toolkit::seat::keyboard::Keysym;
use tiny_skia::PixmapMut;

pub const SEARCH: &str = "system-search-symbolic";
pub const HEIGHT: f32 = 40.0;
const SIZE: f32 = 14.5;

#[derive(Debug)]
pub struct Field {
    text: String,
    picked: bool,
    light: Spring,
}

impl Default for Field {
    fn default() -> Self {
        Self { text: String::new(), picked: false, light: Spring::new(0.0, 26.0) }
    }
}

impl Field {
    pub fn words(&self) -> &str {
        &self.text
    }

    pub fn picked(&self) -> Option<&str> {
        self.picked.then_some(&self.text)
    }

    pub fn write(&mut self, text: &str) -> bool {
        let typed: String = text.chars().filter(|c| !c.is_control()).collect();
        if typed.is_empty() {
            return false;
        }
        if self.let_go() {
            self.text.clear();
        }
        self.text.push_str(&typed);
        true
    }

    pub fn erase(&mut self) -> bool {
        if self.picked { self.wipe() } else { self.text.pop().is_some() }
    }

    pub fn erase_word(&mut self) -> bool {
        let kept = self.text.trim_end().rfind(' ').map_or(0, |space| space + 1);
        let kept = if self.let_go() { 0 } else { kept };
        let had = self.text.len() > kept;
        self.text.truncate(kept);
        had
    }

    pub fn pick_all(&mut self) {
        self.picked = !self.text.is_empty();
        self.light.to(f32::from(self.picked));
    }

    pub fn let_go(&mut self) -> bool {
        self.light.to(0.0);
        std::mem::take(&mut self.picked)
    }

    pub fn wipe(&mut self) -> bool {
        self.let_go();
        !std::mem::take(&mut self.text).is_empty()
    }

    pub fn press(&mut self, key: Keysym, ctrl: bool, text: &str) -> bool {
        match key {
            Keysym::BackSpace | Keysym::w | Keysym::W if ctrl => self.erase_word(),
            Keysym::u | Keysym::U if ctrl => self.wipe(),
            Keysym::BackSpace => self.erase(),
            Keysym::a | Keysym::A if ctrl => {
                self.pick_all();
                false
            }
            _ => self.write(text),
        }
    }

    pub fn step(&mut self, dt: f32, motion: bool) -> bool {
        if !motion {
            self.light.snap();
        }
        self.light.step(dt)
    }

    pub fn at_rest(&self) -> bool {
        self.light.resting()
    }

    pub fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, at: Rect, hint: &str, scale: f32) {
        render::pane(canvas, at, at.h / 2.0, CLEAR, 1.0, scale);
        let icon = Rect { x: at.x + 14.0, y: at.y + 12.0, w: 16.0, h: 16.0 };
        painter.glyph(canvas, SEARCH, icon, 0.8, scale);
        let (x, line) = (at.x + 40.0, at.y + 25.5);
        let mut shown = self.text.as_str();
        while painter.measure(shown, SIZE) > at.w - 60.0 {
            shown = &shown[shown.chars().next().map_or(0, char::len_utf8)..];
        }
        let (words, inset, seen) = if self.text.is_empty() { (hint, 6.0, 0.5) } else { (shown, 0.0, 1.0) };
        let light = self.light.value.clamp(0.0, 1.0);
        let long = painter.measure(shown, SIZE);
        let picked = Rect { x: x - 3.0, y: at.y + 9.0, w: long + 6.0, h: 22.0 };
        render::fill(canvas, picked, 6.0, rgba(BLUE, 0.85 * light), scale);
        painter.text(canvas, words, (x + inset, line), SIZE, (TEXT, seen), scale);
        let caret = Rect { x: x + long + 1.0, y: at.y + 11.0, w: 1.6, h: 18.0 };
        render::fill(canvas, caret, 0.8, rgba(WHITE, 0.85 * (1.0 - light)), scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_the_text_can_be_picked_then_replaced_or_erased() {
        let mut field = Field::default();
        field.pick_all();
        assert!(field.picked().is_none() && !field.erase());
        assert!(field.write("files") && !field.write("\u{8}\r"));
        field.pick_all();
        assert_eq!(field.picked(), Some("files"));
        field.write("c");
        assert_eq!((field.words(), field.picked()), ("c", None));
        field.pick_all();
        assert!(field.erase() && field.words().is_empty());
        field.write("one two");
        assert!(field.erase_word() && field.words() == "one ");
        assert!(field.erase_word() && !field.erase_word());
    }

    #[test]
    fn keys_do_what_they_do_everywhere() {
        let mut field = Field::default();
        assert!(field.press(Keysym::a, false, "a") && field.press(Keysym::b, false, "b"));
        assert!(!field.press(Keysym::a, true, "\u{1}") && field.picked().is_some());
        assert!(field.press(Keysym::BackSpace, false, "\u{8}") && field.words().is_empty());
        assert!(!field.press(Keysym::u, true, "\u{15}"));
    }
}
