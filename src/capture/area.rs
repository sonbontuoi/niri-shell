use crate::view::Rect;

const REACH: f32 = 12.0;
const TINY: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Side {
    Low,
    Middle,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Grip {
    Outside,
    Inside,
    Edge(Side, Side),
}

#[derive(Debug, Clone, Copy)]
struct Held {
    grip: Grip,
    start: (f32, f32),
    from: Rect,
}

#[derive(Debug)]
pub struct Area {
    desk: Rect,
    rect: Option<Rect>,
    held: Option<Held>,
}

impl Area {
    pub fn new(desk: Rect) -> Self {
        Self { desk, rect: None, held: None }
    }

    pub fn rect(&self) -> Option<Rect> {
        self.rect
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn grip(&self, x: f32, y: f32) -> Grip {
        if let Some(held) = self.held {
            return held.grip;
        }
        let Some(r) = self.rect else { return Grip::Outside };
        let side = |at: f32, start: f32, len: f32| {
            let (low, high) = ((at - start).abs(), (at - start - len).abs());
            if low.min(high) <= REACH {
                Some(if low < high { Side::Low } else { Side::High })
            } else {
                (at > start && at < start + len).then_some(Side::Middle)
            }
        };
        match (side(x, r.x, r.w), side(y, r.y, r.h)) {
            (Some(Side::Middle), Some(Side::Middle)) => Grip::Inside,
            (Some(across), Some(down)) => Grip::Edge(across, down),
            _ => Grip::Outside,
        }
    }

    pub fn press(&mut self, x: f32, y: f32) {
        let grip = self.grip(x, y);
        let from = match self.rect {
            Some(rect) if grip != Grip::Outside => rect,
            _ => Rect { x, y, w: 0.0, h: 0.0 },
        };
        self.held = Some(Held { grip, start: (x, y), from });
        self.drag(x, y);
    }

    pub fn drag(&mut self, x: f32, y: f32) {
        let Some(Held { grip, start, from }) = self.held else { return };
        let (dx, dy) = (x - start.0, y - start.1);
        let desk = self.desk;
        let keep = |at: f32, low: f32, len: f32| at.clamp(low, low + len).round();
        let stretch = |side: Side, start: f32, len: f32, moved: f32, low: f32, room: f32| {
            let (mut a, mut b) = (start, start + len);
            match side {
                Side::Low => a = keep(a + moved, low, room),
                Side::High => b = keep(b + moved, low, room),
                Side::Middle => {}
            }
            (a.min(b), (a - b).abs())
        };
        let (across, down) = match grip {
            Grip::Inside => {
                let x = (from.x + dx).clamp(desk.x, desk.x + desk.w - from.w).round();
                let y = (from.y + dy).clamp(desk.y, desk.y + desk.h - from.h).round();
                self.rect = Some(Rect { x, y, ..from });
                return;
            }
            Grip::Edge(across, down) => (across, down),
            Grip::Outside => (Side::High, Side::High),
        };
        let (x, w) = stretch(across, from.x.round(), from.w, dx, desk.x, desk.w);
        let (y, h) = stretch(down, from.y.round(), from.h, dy, desk.y, desk.h);
        self.rect = Some(Rect { x, y, w, h });
    }

    pub fn release(&mut self) {
        self.held = None;
        self.rect = self.rect.filter(|r| r.w >= TINY && r.h >= TINY);
    }
}

pub fn overlap(a: Rect, b: Rect) -> Option<Rect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let (w, h) = ((a.x + a.w).min(b.x + b.w) - x, (a.y + a.h).min(b.y + b.h) - y);
    (w > 0.0 && h > 0.0).then_some(Rect { x, y, w, h })
}

pub fn shades(screen: Rect, hole: Option<Rect>) -> [Rect; 4] {
    let hole = hole.and_then(|hole| overlap(screen, hole));
    let hole = hole.map_or(Rect { x: 0.0, y: screen.h, w: 0.0, h: 0.0 }, |h| Rect {
        x: h.x - screen.x,
        y: h.y - screen.y,
        ..h
    });
    let (right, bottom) = (hole.x + hole.w, hole.y + hole.h);
    [
        Rect { x: 0.0, y: 0.0, w: screen.w, h: hole.y },
        Rect { x: 0.0, y: bottom, w: screen.w, h: screen.h - bottom },
        Rect { x: 0.0, y: hole.y, w: hole.x, h: hole.h },
        Rect { x: right, y: hole.y, w: screen.w - right, h: hole.h },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESK: Rect = Rect { x: 0.0, y: 0.0, w: 3840.0, h: 1080.0 };

    fn drawn() -> Area {
        let mut area = Area::new(DESK);
        area.press(100.0, 100.0);
        area.drag(500.4, 400.0);
        area.release();
        area
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Option<Rect> {
        Some(Rect { x, y, w, h })
    }

    fn after(from: (f32, f32), to: (f32, f32)) -> Option<Rect> {
        let mut area = drawn();
        area.press(from.0, from.1);
        area.drag(to.0, to.1);
        area.release();
        area.rect()
    }

    #[test]
    fn draws_in_any_direction_and_stays_after_release() {
        assert_eq!(drawn().rect(), rect(100.0, 100.0, 400.0, 300.0));
        let mut area = Area::new(DESK);
        area.press(500.0, 400.0);
        area.drag(100.0, 100.0);
        assert!(area.is_held());
        area.release();
        assert_eq!((area.rect(), area.is_held()), (rect(100.0, 100.0, 400.0, 300.0), false));
    }

    #[test]
    fn crosses_screens_but_not_the_edge_of_the_desk() {
        let mut area = Area::new(DESK);
        area.press(1800.0, 900.0);
        area.drag(2100.0, 1300.0);
        area.release();
        assert_eq!(area.rect(), rect(1800.0, 900.0, 300.0, 180.0));
    }

    #[test]
    fn a_plain_click_outside_clears_it() {
        assert_eq!(after((900.0, 900.0), (901.0, 900.0)), None);
    }

    #[test]
    fn dragging_the_middle_moves_it_whole() {
        assert_eq!(after((300.0, 250.0), (350.0, 260.0)), rect(150.0, 110.0, 400.0, 300.0));
        assert_eq!(after((300.0, 250.0), (-900.0, 250.0)), rect(0.0, 100.0, 400.0, 300.0));
        assert_eq!(after((300.0, 250.0), (9000.0, 9000.0)), rect(3440.0, 780.0, 400.0, 300.0));
    }

    #[test]
    fn corners_and_edges_resize_it() {
        assert_eq!(after((502.0, 402.0), (552.0, 452.0)), rect(100.0, 100.0, 450.0, 350.0));
        assert_eq!(after((100.0, 100.0), (50.0, 150.0)), rect(50.0, 150.0, 450.0, 250.0));
        assert_eq!(after((500.0, 250.0), (600.0, 900.0)), rect(100.0, 100.0, 500.0, 300.0));
        assert_eq!(after((300.0, 98.0), (0.0, 48.0)), rect(100.0, 50.0, 400.0, 350.0));
    }

    #[test]
    fn a_corner_dragged_past_the_other_side_flips() {
        assert_eq!(after((500.0, 400.0), (50.0, 60.0)), rect(50.0, 60.0, 50.0, 40.0));
    }

    #[test]
    fn the_pointer_tells_what_a_press_would_do() {
        let area = drawn();
        let grip = |x, y| area.grip(x, y);
        assert_eq!(grip(300.0, 250.0), Grip::Inside);
        assert_eq!(grip(900.0, 250.0), Grip::Outside);
        assert_eq!(grip(504.0, 396.0), Grip::Edge(Side::High, Side::High));
        assert_eq!(grip(97.0, 250.0), Grip::Edge(Side::Low, Side::Middle));
        assert_eq!(Area::new(DESK).grip(1.0, 1.0), Grip::Outside);
    }

    #[test]
    fn shade_leaves_exactly_the_hole() {
        let screen = Rect { x: 1920.0, y: 0.0, w: 1920.0, h: 1080.0 };
        let covered = |hole: Option<Rect>| -> f32 { shades(screen, hole).iter().map(|r| r.w * r.h).sum() };
        assert_eq!(covered(None), 1920.0 * 1080.0);
        assert_eq!(covered(rect(100.0, 100.0, 400.0, 300.0)), 1920.0 * 1080.0);
        assert_eq!(covered(rect(2000.0, 100.0, 400.0, 300.0)), 1920.0 * 1080.0 - 400.0 * 300.0);
        assert_eq!(covered(rect(1800.0, 100.0, 220.0, 300.0)), 1920.0 * 1080.0 - 100.0 * 300.0);
        let inside = shades(screen, rect(2000.0, 100.0, 400.0, 300.0));
        assert!(inside.iter().all(|r| r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 1920.0 && r.y + r.h <= 1080.0));
    }
}
