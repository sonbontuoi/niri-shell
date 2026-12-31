use crate::config::Output;
use niri_shell_tongue::say;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub name: String,
    pub label: String,
    pub modes: Vec<Mode>,
    pub vrr_supported: bool,
    pub live: Output,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Mode {
    pub width: i32,
    pub height: i32,
    #[serde(rename = "refresh_rate")]
    pub refresh: u32,
    #[serde(rename = "is_preferred")]
    pub preferred: bool,
}

impl Mode {
    pub fn id(&self) -> String {
        format!("{}x{}@{}.{:03}", self.width, self.height, self.refresh / 1000, self.refresh % 1000)
    }
}

#[derive(Deserialize)]
struct Raw {
    model: String,
    modes: Vec<Mode>,
    current_mode: Option<usize>,
    vrr_supported: bool,
    vrr_enabled: bool,
    logical: Option<Logical>,
}

#[derive(Deserialize)]
struct Logical {
    x: i32,
    y: i32,
    scale: f64,
}

pub fn parse(json: &str) -> Vec<Monitor> {
    let raw: BTreeMap<String, Raw> = serde_json::from_str(json).unwrap_or_default();
    raw.into_iter()
        .map(|(name, raw)| {
            let current = raw.current_mode.and_then(|i| raw.modes.get(i));
            let mode = current.or_else(|| raw.modes.iter().find(|m| m.preferred)).map(Mode::id);
            let live = Output {
                name: name.clone(),
                on: raw.logical.is_some(),
                mode: mode.unwrap_or_default(),
                scale: raw.logical.as_ref().map_or(1.0, |l| l.scale),
                x: raw.logical.as_ref().map_or(0, |l| l.x),
                y: raw.logical.as_ref().map_or(0, |l| l.y),
                vrr: raw.vrr_enabled,
                main: false,
            };
            let label = if is_laptop(&name) { say!("Laptop Display").to_owned() } else { raw.model };
            Monitor { name, label, modes: raw.modes, vrr_supported: raw.vrr_supported, live }
        })
        .collect()
}

pub fn merge(saved: &[Output], monitors: &[Monitor]) -> Vec<Output> {
    let fresh = monitors.iter().filter(|m| saved.iter().all(|s| s.name != m.name));
    saved.iter().cloned().chain(fresh.map(|m| m.live.clone())).collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub fn place(output: &Output) -> Place {
    let size = output.mode.split('@').next().and_then(|s| s.split_once('x'));
    let side = |s: &str| (s.parse::<f64>().unwrap_or(0.0) / output.scale).round() as i32;
    let (w, h) = size.map_or((0, 0), |(w, h)| (side(w), side(h)));
    Place { x: output.x, y: output.y, w, h }
}

impl Place {
    fn shared(&self, other: &Self) -> (i32, i32) {
        (
            (self.x + self.w).min(other.x + other.w) - self.x.max(other.x),
            (self.y + self.h).min(other.y + other.h) - self.y.max(other.y),
        )
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        let (x, y) = self.shared(other);
        x > 0 && y > 0
    }

    fn touches(&self, other: &Self) -> bool {
        let (x, y) = self.shared(other);
        (x == 0 && y > 0) || (y == 0 && x > 0)
    }

    fn beside(&self, other: &Self) -> [Self; 4] {
        let along = |at: i32, len: i32, start: i32, side: i32| {
            let near = side / 8;
            if (at - start).abs() < near {
                start
            } else if (at + len - start - side).abs() < near {
                start + side - len
            } else {
                let least = len.min(side) / 4;
                at.clamp(start - len + least, start + side - least)
            }
        };
        let x = along(self.x, self.w, other.x, other.w);
        let y = along(self.y, self.h, other.y, other.h);
        [
            Self { x: other.x - self.w, y, ..*self },
            Self { x: other.x + other.w, y, ..*self },
            Self { x, y: other.y - self.h, ..*self },
            Self { x, y: other.y + other.h, ..*self },
        ]
    }
}

pub fn settle(places: &mut [Place], held: Option<usize>) {
    let mut order: Vec<usize> = (0..places.len()).filter(|i| Some(*i) != held).collect();
    order.extend(held);
    let mut fixed: Vec<Place> = Vec::new();
    for i in order {
        let wanted = places[i];
        let fits = |p: &Place| fixed.iter().all(|f| !p.overlaps(f));
        if !fixed.is_empty() && (!fits(&wanted) || !fixed.iter().any(|f| wanted.touches(f))) {
            let distance = |p: &Place| i64::from(p.x - wanted.x).pow(2) + i64::from(p.y - wanted.y).pow(2);
            let spots = fixed.iter().flat_map(|f| wanted.beside(f)).filter(fits);
            places[i] = spots.min_by_key(distance).unwrap_or(wanted);
        }
        fixed.push(places[i]);
    }
    let left = places.iter().map(|p| p.x).min().unwrap_or(0);
    let top = places.iter().map(|p| p.y).min().unwrap_or(0);
    for p in places {
        p.x -= left;
        p.y -= top;
    }
}

pub fn repack(outputs: &mut [Output], held: Option<&str>) {
    let mut on: Vec<&mut Output> = outputs.iter_mut().filter(|o| o.on).collect();
    let mut places: Vec<Place> = on.iter().map(|o| place(o)).collect();
    settle(&mut places, held.and_then(|name| on.iter().position(|o| o.name == name)));
    for (output, place) in on.iter_mut().zip(places) {
        (output.x, output.y) = (place.x, place.y);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub label: String,
    pub names: Vec<String>,
}

pub fn is_laptop(name: &str) -> bool {
    name.starts_with("eDP")
}

pub fn choices(monitors: &[Monitor], on: &[String]) -> Vec<Choice> {
    let names = |keep: fn(&Monitor) -> bool| -> Vec<String> {
        monitors.iter().filter(|m| keep(m)).map(|m| m.name.clone()).collect()
    };
    let (all, outside) = (names(|_| true), names(|m| !is_laptop(&m.name)));
    if all.len() < 2 {
        return vec![];
    }
    let mut list = Vec::new();
    if outside.len() > 1 && outside.len() < all.len() {
        list.push(Choice { label: say!("External displays only").into(), names: outside });
    }
    list.insert(0, Choice { label: say!("All displays").into(), names: all });
    list.extend(monitors.iter().map(|m| {
        let label = if is_laptop(&m.name) { m.label.clone() } else { format!("{} ({})", m.label, m.name) };
        Choice { label: say!("Only {}", label), names: vec![m.name.clone()] }
    }));
    if list.iter().all(|choice| choice.names != on) {
        list.push(Choice { label: on.join(" + "), names: on.to_vec() });
    }
    list
}

pub fn may_turn_off(outputs: &[Output], connected: &[Monitor], name: &str) -> bool {
    outputs.iter().any(|o| o.on && o.name != name && connected.iter().any(|m| m.name == o.name))
}

pub fn needs_confirm(old: &[Output], new: &[Output]) -> bool {
    let risky = |o: &Output| (o.on, o.mode.clone(), o.scale, o.vrr);
    changes(old, new).any(|(old, new)| risky(old) != risky(new))
}

fn changes<'a>(old: &'a [Output], new: &'a [Output]) -> impl Iterator<Item = (&'a Output, &'a Output)> {
    new.iter().filter_map(|n| old.iter().find(|o| o.name == n.name && *o != n).map(|o| (o, n)))
}

pub fn commands(old: &[Output], new: &[Output]) -> Vec<Vec<String>> {
    let mut list: Vec<Vec<String>> = Vec::new();
    let mut say = |name: &str, words: &[&str]| {
        list.push(std::iter::once(name).chain(words.iter().copied()).map(str::to_owned).collect());
    };
    for (old, new) in changes(old, new).filter(|(_, new)| new.on) {
        if !old.on {
            say(&new.name, &["on"]);
        }
        if !new.mode.is_empty() {
            say(&new.name, &["mode", &new.mode]);
        }
        say(&new.name, &["scale", &new.scale.to_string()]);
        say(&new.name, &["position", "set", &new.x.to_string(), &new.y.to_string()]);
        if old.vrr != new.vrr {
            say(&new.name, &["vrr", if new.vrr { "on" } else { "off" }]);
        }
    }
    for (_, new) in changes(old, new).filter(|(old, new)| old.on && !new.on) {
        say(&new.name, &["off"]);
    }
    list
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub zoom: f64,
    pub x: f64,
    pub y: f64,
}

pub fn frame(places: &[Place], width: f64, height: f64) -> Frame {
    let span = |start: fn(&Place) -> i32, len: fn(&Place) -> i32| {
        let from = places.iter().map(start).min().unwrap_or(0);
        let to = places.iter().map(|p| start(p) + len(p)).max().unwrap_or(1);
        (f64::from(from), f64::from((to - from).max(1)))
    };
    let ((left, w), (top, h)) = (span(|p| p.x, |p| p.w), span(|p| p.y, |p| p.h));
    let zoom = (width / w).min(height / h) * 0.8;
    Frame { zoom, x: (width - w * zoom) / 2.0 - left * zoom, y: (height - h * zoom) / 2.0 - top * zoom }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"DP-1":{"name":"DP-1","make":"LG","model":"ULTRAGEAR","serial":"1","modes":[{"width":1920,"height":1080,"refresh_rate":143981,"is_preferred":true},{"width":1920,"height":1080,"refresh_rate":60000,"is_preferred":false}],"current_mode":0,"vrr_supported":true,"vrr_enabled":false,"logical":{"x":1920,"y":0,"width":1920,"height":1080,"scale":1.0,"transform":"Normal"}},"eDP-1":{"name":"eDP-1","make":"CMN","model":"0x1521","serial":null,"modes":[{"width":1920,"height":1080,"refresh_rate":144003,"is_preferred":true}],"current_mode":null,"vrr_supported":false,"vrr_enabled":false,"logical":null}}"#;

    fn at(x: i32, y: i32) -> Place {
        Place { x, y, w: 1920, h: 1080 }
    }

    fn spots(places: &[Place]) -> Vec<(i32, i32)> {
        places.iter().map(|p| (p.x, p.y)).collect()
    }

    fn plugged(name: &str, label: &str) -> Monitor {
        let live = Output {
            name: name.into(),
            on: true,
            mode: String::new(),
            scale: 1.0,
            x: 0,
            y: 0,
            vrr: false,
            main: false,
        };
        Monitor { name: name.into(), label: label.into(), modes: vec![], vrr_supported: false, live }
    }

    #[test]
    fn picture_can_go_to_all_displays_or_only_some() {
        let monitors = [plugged("DP-1", "LG"), plugged("HDMI-A-1", "LG"), plugged("eDP-1", "Laptop Display")];
        let on = ["DP-1".to_owned(), "HDMI-A-1".to_owned()];
        let list = choices(&monitors, &on);
        let labels: Vec<_> = list.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(
            labels,
            ["All displays", "External displays only", "Only LG (DP-1)", "Only LG (HDMI-A-1)", "Only Laptop Display"]
        );
        assert_eq!(list[1].names, on);
        assert_eq!(list[4].names, ["eDP-1"]);
    }

    #[test]
    fn unusual_set_of_displays_is_named_too() {
        let monitors = [plugged("DP-1", "LG"), plugged("HDMI-A-1", "LG"), plugged("eDP-1", "Laptop Display")];
        let on = ["DP-1".to_owned(), "eDP-1".to_owned()];
        let list = choices(&monitors, &on);
        assert_eq!((list.len(), list[5].label.as_str()), (6, "DP-1 + eDP-1"));
        assert_eq!(choices(&monitors[..1], &on[..1]), []);
    }

    #[test]
    fn reads_monitors_from_niri() {
        let list = parse(SAMPLE);
        assert_eq!(list.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["DP-1", "eDP-1"]);
        assert_eq!(list[0].modes[0].id(), "1920x1080@143.981");
        assert_eq!(list[0].modes[1].id(), "1920x1080@60.000");
        assert_eq!(list[0].live.x, 1920);
        assert!(!list[1].live.on);
        assert!(parse("rác").is_empty());
    }

    #[test]
    fn saved_choice_wins_and_absent_monitors_are_kept() {
        let monitors = parse(SAMPLE);
        let live = monitors[0].live.clone();
        let saved = [Output { scale: 1.25, ..live.clone() }, Output { name: "HDMI-A-1".into(), ..live }];
        let merged = merge(&saved, &monitors);
        assert_eq!(merged.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), ["DP-1", "HDMI-A-1", "eDP-1"]);
        assert_eq!(merged[0].scale, 1.25);
    }

    #[test]
    fn size_follows_mode_and_scale() {
        let live = parse(SAMPLE)[0].live.clone();
        assert_eq!(place(&Output { scale: 1.25, ..live }), Place { x: 1920, y: 0, w: 1536, h: 864 });
    }

    #[test]
    fn dragging_right_monitor_to_the_left_swaps_them() {
        let mut p = [at(0, 0), at(-1700, 30)];
        settle(&mut p, Some(1));
        assert_eq!(spots(&p), [(1920, 0), (0, 0)]);
    }

    #[test]
    fn dropping_above_stacks_them() {
        let mut p = [at(0, 0), at(60, -900)];
        settle(&mut p, Some(1));
        assert_eq!(spots(&p), [(0, 1080), (0, 0)]);
    }

    #[test]
    fn offset_drop_keeps_its_height_but_always_touches() {
        let mut p = [at(0, 0), at(2300, 600)];
        settle(&mut p, Some(1));
        assert_eq!(spots(&p), [(0, 0), (1920, 600)]);
    }

    #[test]
    fn resizing_one_monitor_closes_gap_or_overlap() {
        for width in [1536, 2400] {
            let mut p = [Place { w: width, ..at(0, 0) }, at(1920, 0)];
            settle(&mut p, None);
            assert_eq!(spots(&p), [(0, 0), (width, 0)]);
        }
    }

    #[test]
    fn three_monitors_stay_connected_without_overlap() {
        let mut p = [at(0, 0), at(5000, 200), at(3840, 0)];
        settle(&mut p, Some(1));
        for (i, a) in p.iter().enumerate() {
            for b in &p[i + 1..] {
                let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{p:?}");
            }
        }
        let right = p.iter().map(|p| p.x + p.w).max().unwrap();
        assert_eq!(right, 1920 * 3, "{p:?}");
    }

    #[test]
    fn repacking_ignores_monitors_that_are_off() {
        let live = parse(SAMPLE)[0].live.clone();
        let mut list = [
            Output { name: "a".into(), scale: 1.25, x: 0, ..live.clone() },
            Output { name: "b".into(), on: false, x: 0, ..live.clone() },
            Output { name: "c".into(), x: 1920, ..live },
        ];
        repack(&mut list, None);
        assert_eq!(list.each_ref().map(|o| o.x), [0, 0, 1536]);
    }

    #[test]
    fn last_visible_monitor_cannot_be_turned_off() {
        let monitors = parse(SAMPLE);
        let mut list = merge(&[], &monitors);
        list.push(Output { name: "HDMI-A-1".into(), ..list[0].clone() });
        assert!(!may_turn_off(&list, &monitors, "DP-1"));
        list[1].on = true;
        assert!(may_turn_off(&list, &monitors, "DP-1"));
    }

    fn output(name: &str, x: i32) -> Output {
        let mode = "1920x1080@143.981".to_owned();
        Output { name: name.into(), on: true, mode, scale: 1.0, x, y: 0, vrr: false, main: false }
    }

    #[test]
    fn only_changes_that_can_black_out_a_screen_need_confirming() {
        let old = [output("A", 0), output("B", 1920)];
        assert!(!needs_confirm(&old, &[output("A", 1920), Output { main: true, ..output("B", 0) }]));
        for risky in [
            Output { mode: "1280x720@60.000".into(), ..output("B", 1920) },
            Output { scale: 1.5, ..output("B", 1920) },
            Output { vrr: true, ..output("B", 1920) },
            Output { on: false, ..output("B", 1920) },
        ] {
            assert!(needs_confirm(&old, &[output("A", 0), risky]));
        }
    }

    #[test]
    fn trying_out_only_touches_what_changed_and_turns_on_before_off() {
        let old = [output("A", 0), Output { on: false, ..output("B", 0) }, output("C", 1920)];
        let new = [Output { on: false, ..output("A", 0) }, output("B", 0), output("C", 1920)];
        let lines: Vec<String> = commands(&old, &new).iter().map(|c| c.join(" ")).collect();
        assert_eq!(lines, ["B on", "B mode 1920x1080@143.981", "B scale 1", "B position set 0 0", "A off"]);
        let vrr = [output("A", 0), old[1].clone(), Output { vrr: true, ..output("C", 1920) }];
        assert_eq!(commands(&old, &vrr).last().unwrap().join(" "), "C vrr on");
        assert!(commands(&old, &old).is_empty());
    }

    #[test]
    fn picture_of_the_desk_is_centred_and_fits() {
        let f = frame(&[at(0, 0), at(1920, 0)], 800.0, 300.0);
        let left = f.x;
        let right = 800.0 - (f.x + 3840.0 * f.zoom);
        assert!((left - right).abs() < 0.01 && left > 20.0);
        assert!(1080.0 * f.zoom < 300.0);
        let shifted = frame(&[at(500, 200)], 800.0, 300.0);
        assert!((shifted.x + (500.0 + 960.0) * shifted.zoom - 400.0).abs() < 0.01);
        assert!((shifted.y + (200.0 + 540.0) * shifted.zoom - 150.0).abs() < 0.01);
    }
}
