use super::paint::{Button, Shape};
use crate::{
    anim::Spring,
    render::{self, BLUE, Painter, WHITE, pane},
    view::Rect,
};
use niri_shell_tongue::say;
use std::time::Duration;
use tiny_skia::PixmapMut;

const SIZE: f32 = 38.0;
const GAP: f32 = 10.0;
const TEXT: f32 = 14.0;
const LAPSE: Duration = Duration::from_secs(4);
const TOO_SOON: Duration = Duration::from_millis(350);

pub(super) const AREA: (f32, f32) = (440.0, SIZE);

struct Part {
    button: Button,
    icon: &'static str,
    label: &'static str,
    long: f32,
    open: Spring,
}

pub(super) struct Corner {
    parts: Vec<Part>,
    armed: Option<Button>,
    waited: Duration,
}

impl Corner {
    pub fn new(shape: Shape, measure: impl Fn(&str, f32) -> f32) -> Self {
        let part = |button, icon, label: &'static str| {
            let long = (measure(label, TEXT) + 14.0).min(AREA.0 - 3.0 * SIZE - 2.0 * GAP);
            Part { button, icon, label, long, open: Spring::new(0.0, 22.0) }
        };
        let suspend = part(Button::Suspend, "moon", say!("Click again to suspend"));
        let parts = match shape {
            Shape::Ask => Vec::new(),
            Shape::Lock => vec![suspend],
            Shape::Login { .. } => vec![
                suspend,
                part(Button::Restart, "restart", say!("Click again to restart")),
                part(Button::PowerOff, "power", say!("Click again to power off")),
            ],
        };
        Self { parts, armed: None, waited: Duration::ZERO }
    }

    fn places(&self) -> impl Iterator<Item = (&Part, Rect)> {
        let mut right = AREA.0;
        self.parts.iter().rev().map(move |part| {
            let w = SIZE + part.long * part.open.value;
            right -= w;
            let at = Rect { x: right, y: 0.0, w, h: SIZE };
            right -= GAP;
            (part, at)
        })
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Button> {
        self.places().find(|(_, at)| at.has(x, y)).map(|(part, _)| part.button)
    }

    pub fn confirm(&mut self, button: Button) -> bool {
        let asked = self.armed == Some(button);
        if asked && self.waited < TOO_SOON {
            return false;
        }
        self.armed = (!asked).then_some(button);
        self.waited = Duration::ZERO;
        asked
    }

    pub fn calm(&mut self) {
        self.armed = None;
    }

    pub fn rest(&mut self, gone: Duration) {
        self.waited = (self.waited + gone).min(LAPSE);
        if self.waited == LAPSE {
            self.calm();
        }
    }

    pub fn turn(&self) -> Duration {
        self.armed.map_or(Duration::MAX, |_| LAPSE - self.waited)
    }

    pub fn step(&mut self, dt: f32, motion: bool) -> bool {
        let mut moving = false;
        for part in &mut self.parts {
            part.open.to(f32::from(self.armed == Some(part.button)));
            if !motion {
                part.open.snap();
            }
            moving |= part.open.step(dt);
        }
        moving
    }

    pub fn paint(&self, canvas: &mut PixmapMut, font: &Painter, hover: &[Spring], scale: f32) {
        for (part, at) in self.places() {
            let (over, open) = (hover[part.button as usize].value, part.open.value);
            let shade = (render::mix([24, 30, 44], BLUE, open), 0.34 + 0.3 * over.max(open));
            pane(canvas, at, SIZE / 2.0, shade, 1.0, scale);
            let icon = Rect { x: at.x + 11.0, y: 11.0, w: 16.0, h: 16.0 };
            font.glyph(canvas, part.icon, icon, 0.7 + 0.3 * over.max(open), scale);
            let seen = (2.0 * open - 1.0).max(0.0);
            font.text(canvas, part.label, (at.x + SIZE - 4.0, 24.0), TEXT, (WHITE, seen), scale);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAIT: Duration = Duration::from_millis(500);

    fn corner(shape: Shape) -> Corner {
        Corner::new(shape, |text, size| text.len() as f32 * size * 0.5)
    }

    fn login() -> Corner {
        corner(Shape::Login { people: false, sessions: false })
    }

    #[test]
    fn one_click_only_asks_and_the_next_one_does_it() {
        let mut corner = corner(Shape::Lock);
        assert!(!corner.confirm(Button::Suspend));
        assert!(!corner.confirm(Button::Suspend), "bấm đúp không được tính là đồng ý");
        corner.rest(WAIT);
        assert!(corner.confirm(Button::Suspend));
        assert!(!corner.confirm(Button::Suspend));
    }

    #[test]
    fn the_question_goes_away_by_itself_or_when_something_else_is_done() {
        let mut corner = login();
        corner.confirm(Button::Suspend);
        corner.rest(WAIT);
        assert_eq!(corner.turn(), LAPSE - WAIT);
        corner.rest(LAPSE);
        assert_eq!(corner.turn(), Duration::MAX);
        assert!(!corner.confirm(Button::Suspend));
        corner.rest(WAIT);
        assert!(!corner.confirm(Button::PowerOff), "nút khác thì hỏi lại từ đầu");
        corner.rest(WAIT);
        corner.calm();
        assert!(!corner.confirm(Button::PowerOff));
    }

    #[test]
    fn it_opens_and_closes_smoothly_and_stays_in_its_place() {
        let mut corner = login();
        assert_eq!(corner.hit(AREA.0 - 5.0, 19.0), Some(Button::PowerOff));
        assert_eq!(corner.hit(AREA.0 - 53.0, 19.0), Some(Button::Restart));
        assert_eq!(corner.hit(AREA.0 - 101.0, 19.0), Some(Button::Suspend));
        assert_eq!(corner.hit(100.0, 19.0), None);
        corner.confirm(Button::PowerOff);
        let mut wide = 0.0;
        while corner.step(0.016, true) {
            let now = corner.places().next().unwrap().1.w;
            assert!(now > wide);
            wide = now;
            assert!(corner.places().all(|(_, at)| at.x >= 0.0));
        }
        assert_eq!(corner.hit(AREA.0 - 100.0, 19.0), Some(Button::PowerOff));
        corner.confirm(Button::Suspend);
        while corner.step(0.016, true) {
            assert!(corner.places().all(|(_, at)| at.x >= 0.0));
        }
        corner.calm();
        assert!(!corner.step(0.016, false));
        assert_eq!(corner.places().next().unwrap().1.w, SIZE);
    }

    #[test]
    fn a_permission_prompt_has_no_power_buttons() {
        let corner = corner(Shape::Ask);
        assert_eq!(corner.hit(AREA.0 - 5.0, 19.0), None);
    }
}
