use std::collections::VecDeque;

const QUIETEST: f32 = 48.0;
const KEEP: f64 = 2.0;
const FADE: f64 = 0.3;

pub fn peak(bytes: &[u8]) -> f32 {
    let samples = bytes.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]]));
    samples.map(|sample| f32::from(sample).abs()).fold(0.0, f32::max) / 32768.0
}

pub fn loudness(peak: f32) -> f32 {
    ((20.0 * peak.max(1e-6).log10() + QUIETEST) / QUIETEST).clamp(0.0, 1.0)
}

#[derive(Debug, Default)]
pub struct Trail {
    heard: VecDeque<(f64, f32)>,
}

impl Trail {
    pub fn push(&mut self, time: f64, level: f32) {
        self.heard.push_back((time, level));
        while self.heard.front().is_some_and(|(old, _)| time - old > KEEP) {
            self.heard.pop_front();
        }
    }

    pub fn at(&self, time: f64) -> f32 {
        let next = self.heard.partition_point(|(heard, _)| *heard < time);
        match (next.checked_sub(1).and_then(|before| self.heard.get(before)), self.heard.get(next)) {
            (Some((from, a)), Some((to, b))) => a + (b - a) * ((time - from) / (to - from)) as f32,
            (Some((last, level)), None) => level * (1.0 - (time - last) / FADE).max(0.0) as f32,
            (None, Some((first, level))) if *first == time => *level,
            _ => 0.0,
        }
    }

    pub fn is_quiet(&self, time: f64) -> bool {
        self.heard.iter().all(|(heard, level)| *level == 0.0 || time - heard > KEEP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn peak_is_the_farthest_sample_from_silence() {
        let bytes: Vec<u8> = [0i16, 8192, -16384, 100].iter().flat_map(|s| s.to_le_bytes()).collect();
        assert!(near(peak(&bytes), 0.5));
        assert!(near(peak(&bytes[..5]), 0.25));
        assert_eq!(peak(&[]), 0.0);
    }

    #[test]
    fn loudness_follows_the_ear_not_the_number() {
        assert_eq!(loudness(0.0), 0.0);
        assert!(near(loudness(1.0), 1.0));
        assert!(loudness(0.1) > 0.5 && loudness(0.1) < 0.7);
        assert_eq!(loudness(0.001), 0.0);
    }

    #[test]
    fn trail_glides_between_what_was_heard() {
        let mut trail = Trail::default();
        trail.push(1.0, 0.2);
        trail.push(1.1, 0.6);
        assert!(near(trail.at(1.05), 0.4));
        assert_eq!(trail.at(0.5), 0.0);
        assert!(near(trail.at(1.1), 0.6));
    }

    #[test]
    fn trail_dies_away_when_nothing_more_is_heard() {
        let mut trail = Trail::default();
        trail.push(1.0, 0.8);
        assert!(trail.at(1.1) < 0.8 && trail.at(1.1) > 0.0);
        assert_eq!(trail.at(2.0), 0.0);
        assert!(!trail.is_quiet(1.2));
        assert!(trail.is_quiet(5.0));
        trail.push(5.0, 0.0);
        trail.push(5.1, 0.0);
        assert!(trail.is_quiet(5.1));
    }
}
