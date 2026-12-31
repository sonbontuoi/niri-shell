pub(crate) const PACE: f32 = 4.6;

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    from: f32,
    target: f32,
    time: f32,
    length: f32,
}

impl Spring {
    pub fn new(value: f32, speed: f32) -> Self {
        Self { value, from: value, target: value, time: 0.0, length: PACE / speed }
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn resting(&self) -> bool {
        self.value == self.target
    }

    pub fn to(&mut self, target: f32) {
        if target != self.target {
            self.target = target;
            self.begin();
        }
    }

    pub fn shift(&mut self, distance: f32) {
        self.value += distance;
        self.begin();
    }

    fn begin(&mut self) {
        self.from = self.value;
        self.time = 0.0;
    }

    pub fn snap(&mut self) {
        self.value = self.target;
    }

    pub fn step(&mut self, dt: f32) -> bool {
        self.time += dt;
        let left = (1.0 - self.time / self.length).max(0.0);
        if left == 0.0 || self.resting() {
            self.snap();
            return false;
        }
        self.value = self.target + (self.from - self.target) * left * left;
        true
    }
}

pub fn clear(away: f32) -> f32 {
    (1.0 - 2.0 * away.abs()).max(0.0)
}

#[derive(Debug, Clone)]
pub struct Fade<T> {
    pub now: T,
    pub before: Option<T>,
    swap: Spring,
}

impl<T: PartialEq> Fade<T> {
    pub fn new(now: T) -> Self {
        Self { now, before: None, swap: Spring::new(1.0, 20.0) }
    }

    pub fn set(&mut self, now: T) {
        if now != self.now {
            self.before = Some(std::mem::replace(&mut self.now, now));
            self.swap = Spring::new(0.0, 20.0);
            self.swap.to(1.0);
        }
    }

    pub fn amount(&self) -> f32 {
        self.swap.value.clamp(0.0, 1.0)
    }

    pub fn step(&mut self, dt: f32, motion: bool) -> bool {
        if !motion {
            self.swap.snap();
        }
        let moving = self.swap.step(dt);
        if !moving {
            self.before = None;
        }
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 144.0;

    #[test]
    fn reaches_target_without_overshoot_then_rests() {
        let mut s = Spring::new(0.0, 20.0);
        s.to(1.0);
        let mut frames = 0;
        while s.step(FRAME) {
            assert!(s.value <= 1.0);
            frames += 1;
            assert!(frames < 200);
        }
        assert_eq!(s.value, 1.0);
        assert!(frames > 10);
    }

    #[test]
    fn reversing_midway_continues_from_current_value() {
        let mut s = Spring::new(0.0, 20.0);
        s.to(1.0);
        for _ in 0..8 {
            s.step(FRAME);
        }
        let before = s.value;
        s.to(0.0);
        s.step(FRAME);
        assert!((s.value - before).abs() < 0.1);
        while s.step(FRAME) {}
        assert_eq!(s.value, 0.0);
    }

    #[test]
    fn a_move_ends_on_time_instead_of_crawling() {
        let mut s = Spring::new(0.0, 21.0);
        s.to(1.0);
        let mut frames = 1;
        while s.step(FRAME) {
            frames += 1;
        }
        assert!((26..=33).contains(&frames), "{frames} khung");
    }

    #[test]
    fn a_shifted_value_glides_back() {
        let mut s = Spring::new(0.0, 20.0);
        s.shift(-1.0);
        assert!(!s.resting() && s.step(FRAME) && s.value > -1.0);
        while s.step(FRAME) {}
        assert_eq!(s.value, 0.0);
    }

    #[test]
    fn snap_jumps_to_target() {
        let mut s = Spring::new(0.0, 20.0);
        s.to(1.0);
        s.snap();
        assert_eq!(s.value, 1.0);
        assert!(!s.step(FRAME));
    }
}
