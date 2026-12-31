#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub round: f32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Pill {
    lag: Spot,
    at: Spot,
}

impl Spot {
    fn mix(self, other: Self, blend: impl Fn(f32, f32) -> f32) -> Self {
        Self {
            x: blend(self.x, other.x),
            y: blend(self.y, other.y),
            w: blend(self.w, other.w),
            h: blend(self.h, other.h),
            round: blend(self.round, other.round),
        }
    }
}

impl Pill {
    pub fn appear(&mut self, target: Spot) {
        (self.lag, self.at) = (Spot::default(), target);
    }

    pub fn leave_for(&mut self, target: Spot) {
        self.lag = self.at.mix(target, |at, target| at - target);
    }

    pub fn settle(&mut self, target: Spot, share: f32) -> Spot {
        self.at = target.mix(self.lag, |target, lag| target + lag * (1.0 - share));
        self.at
    }

    pub fn at(&self) -> Spot {
        self.at
    }

    pub fn has_moved(&self, target: Spot) -> bool {
        self.at != target
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(y: f32) -> Spot {
        Spot { x: 10.0, y, w: 200.0, h: 40.0, round: 9.0 }
    }

    #[test]
    fn it_slides_from_one_row_to_the_next() {
        let mut pill = Pill::default();
        pill.appear(spot(0.0));
        assert_eq!(pill.settle(spot(0.0), 0.0), spot(0.0));
        pill.leave_for(spot(80.0));
        assert_eq!(pill.settle(spot(80.0), 0.0), spot(0.0));
        assert_eq!(pill.settle(spot(80.0), 0.5), spot(40.0));
        assert_eq!(pill.settle(spot(80.0), 1.0), spot(80.0));
    }

    #[test]
    fn a_new_wish_midway_starts_from_where_it_is() {
        let mut pill = Pill::default();
        pill.appear(spot(0.0));
        pill.leave_for(spot(80.0));
        pill.settle(spot(80.0), 0.5);
        pill.leave_for(spot(0.0));
        assert_eq!(pill.settle(spot(0.0), 0.0), spot(40.0));
    }

    #[test]
    fn it_stays_on_its_row_while_the_list_scrolls() {
        let mut pill = Pill::default();
        pill.appear(spot(100.0));
        assert_eq!(pill.settle(spot(60.0), 1.0), spot(60.0));
        assert!(pill.has_moved(spot(20.0)) && !pill.has_moved(spot(60.0)));
    }
}
