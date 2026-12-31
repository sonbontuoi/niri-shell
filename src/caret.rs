use crate::anim::Spring;
use std::time::Duration;

const HALF: Duration = Duration::from_millis(600);
const BLINKS: u32 = 16;

pub struct Caret {
    seen: Spring,
    place: Spring,
    quiet: Duration,
    blinking: bool,
}

impl Default for Caret {
    fn default() -> Self {
        Self { seen: Spring::new(0.0, 30.0), place: Spring::new(0.0, 32.0), quiet: Duration::ZERO, blinking: false }
    }
}

impl Caret {
    pub fn touch(&mut self) {
        self.quiet = Duration::ZERO;
    }

    pub fn rest(&mut self, gone: Duration) {
        self.quiet = (self.quiet + gone).min(HALF * BLINKS);
    }

    pub fn step(&mut self, dt: f32, on: bool, place: f32, motion: bool) -> bool {
        self.blinking = on && motion && self.quiet < HALF * BLINKS;
        let lit = !self.blinking || (self.quiet.as_millis() / HALF.as_millis()).is_multiple_of(2);
        self.seen.to(f32::from(on && lit));
        self.place.to(place);
        if !motion {
            self.seen.snap();
            self.place.snap();
        }
        self.seen.step(dt) | self.place.step(dt)
    }

    pub fn seen(&self) -> f32 {
        self.seen.value
    }

    pub fn place(&self) -> f32 {
        self.place.value
    }

    pub fn turn(&self) -> Duration {
        if !self.blinking {
            return Duration::MAX;
        }
        HALF - Duration::from_nanos((self.quiet.as_nanos() % HALF.as_nanos()) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(caret: &mut Caret, seconds: f32, motion: bool) -> f32 {
        caret.rest(Duration::from_secs_f32(seconds));
        for _ in 0..30 {
            caret.step(0.02, true, 0.0, motion);
        }
        caret.seen()
    }

    #[test]
    fn it_blinks_while_waiting_then_stays_lit_without_drawing_again() {
        let mut caret = Caret::default();
        assert_eq!(after(&mut caret, 0.0, true), 1.0);
        assert!(caret.turn() <= Duration::from_millis(600));
        assert_eq!(after(&mut caret, 0.7, true), 0.0);
        assert_eq!(after(&mut caret, 0.6, true), 1.0);
        assert_eq!(after(&mut caret, 20.0, true), 1.0);
        assert_eq!(caret.turn(), Duration::MAX);
        assert_eq!(after(&mut caret, 0.7, true), 1.0);
    }

    #[test]
    fn typing_keeps_it_lit() {
        let mut caret = Caret::default();
        assert_eq!(after(&mut caret, 0.7, true), 0.0);
        caret.touch();
        assert_eq!(after(&mut caret, 0.0, true), 1.0);
    }

    #[test]
    fn it_glides_after_the_text_and_leaves_with_the_focus() {
        let mut caret = Caret::default();
        assert!(caret.step(0.05, true, 3.0, true));
        assert!(caret.place() > 0.0 && caret.place() < 3.0, "{}", caret.place());
        assert!(caret.seen() > 0.0 && caret.seen() < 1.0, "{}", caret.seen());
        caret.step(1.0, true, 3.0, true);
        assert_eq!((caret.place(), caret.seen()), (3.0, 1.0));
        assert!(caret.step(0.05, false, 3.0, true));
        caret.step(1.0, false, 3.0, true);
        assert_eq!((caret.seen(), caret.turn()), (0.0, Duration::MAX));
    }

    #[test]
    fn without_animations_it_is_simply_there() {
        let mut caret = Caret::default();
        assert!(!caret.step(0.01, true, 4.0, false));
        assert_eq!((caret.place(), caret.seen(), caret.turn()), (4.0, 1.0, Duration::MAX));
        assert_eq!(after(&mut caret, 0.7, false), 1.0);
    }
}
