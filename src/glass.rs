use crate::view::Rect;

pub type Row = (i32, i32, i32, i32);

const SLACK: f32 = 0.05;

pub fn rows(rect: Rect, radius: f32) -> Vec<Row> {
    let (left, top) = (rect.x.round() as i32, rect.y.round() as i32);
    let (width, height) = (rect.w.round() as i32, rect.h.round() as i32);
    if width <= 0 || height <= 0 {
        return Vec::new();
    }
    let radius = radius.min(width as f32 / 2.0).min(height as f32 / 2.0).max(0.0);
    let corner = radius.ceil() as i32;
    let mut rows = Vec::new();
    for row in 0..corner {
        let rise = radius - row as f32;
        let inset = (radius - (radius * radius - rise * rise).max(0.0).sqrt() - SLACK).ceil() as i32;
        if inset * 2 < width {
            rows.push((left + inset, top + row, width - inset * 2, 1));
            rows.push((left + inset, top + height - 1 - row, width - inset * 2, 1));
        }
    }
    if height > corner * 2 {
        rows.push((left, top + corner, width, height - corner * 2));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covered(rows: &[(i32, i32, i32, i32)], x: i32, y: i32) -> bool {
        rows.iter().any(|(left, top, w, h)| (*left..left + w).contains(&x) && (*top..top + h).contains(&y))
    }

    #[test]
    fn blur_follows_round_corners() {
        let rows = rows(Rect { x: 10.0, y: 6.0, w: 100.0, h: 34.0 }, 17.0);
        assert!(!covered(&rows, 10, 6) && !covered(&rows, 109, 39));
        assert!(covered(&rows, 10, 23) && covered(&rows, 60, 6) && covered(&rows, 60, 39));
        assert!(!covered(&rows, 60, 5) && !covered(&rows, 60, 40) && !covered(&rows, 110, 23));
    }

    #[test]
    fn square_corners_take_one_piece() {
        assert_eq!(rows(Rect { x: 0.0, y: 0.0, w: 50.0, h: 20.0 }, 0.0), [(0, 0, 50, 20)]);
        assert!(rows(Rect { x: 0.0, y: 0.0, w: 0.4, h: 20.0 }, 4.0).is_empty());
    }

    #[test]
    fn blur_never_shows_past_the_round_edge() {
        for (w, h, radius) in [(100.0, 30.0, 24.0), (372.0, 412.0, 24.0), (90.0, 34.0, 17.0), (60.0, 57.0, 20.5)] {
            let radius_now = f32::min(radius, h / 2.0);
            for (x, y, wide, high) in rows(Rect { x: 0.0, y: 0.0, w, h }, radius) {
                for (px, py) in [(x, y), (x + wide, y), (x, y + high), (x + wide, y + high)] {
                    let far = |at: i32, length: f32| (at as f32 - length / 2.0).abs() - (length / 2.0 - radius_now);
                    let (across, down) = (far(px, w).max(0.0), far(py, h).max(0.0));
                    assert!(across.hypot(down) <= radius_now + SLACK + 0.01, "{w}x{h}: {px},{py} nằm ngoài");
                }
            }
        }
    }
}
