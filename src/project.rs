use crate::{
    config::Output,
    displays::{self, Monitor},
    minimize::Step,
    niri::{State, Workspace},
    view::Rect,
};
use niri_shell_tongue::say;
use serde_json::json;

#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub label: String,
    pub note: String,
    pub glyph: &'static str,
    pub names: Vec<String>,
    pub mirror: bool,
}

pub fn tiles(monitors: &[Monitor], lid_closed: bool) -> Vec<Tile> {
    let usable = |m: &&Monitor| m.live.on || !(lid_closed && displays::is_laptop(&m.name));
    let all: Vec<&Monitor> = monitors.iter().filter(usable).collect();
    let (laptop, outside): (Vec<&Monitor>, Vec<&Monitor>) = all.iter().partition(|m| displays::is_laptop(&m.name));
    let names = |list: &[&Monitor]| -> Vec<String> { list.iter().map(|m| m.name.clone()).collect() };
    let tile = |label: &str, note: &str, glyph, list: &[&Monitor]| Tile {
        label: label.to_owned(),
        note: note.to_owned(),
        glyph,
        names: names(list),
        mirror: false,
    };
    let mut tiles = Vec::new();
    if all.len() > 1 {
        tiles.push(tile(say!("Join"), say!("One wide desktop"), "project-join", &all));
        tiles.push(Tile { mirror: true, ..tile(say!("Mirror"), say!("Same picture on all"), "project-mirror", &all) });
    }
    if laptop.is_empty() {
        tiles.extend(outside.iter().map(|m| tile(&say!("Only {}", m.name), &m.label, "project-external", &[m])));
    } else {
        if !outside.is_empty() {
            let note = names(&outside).join(", ");
            tiles.push(tile(say!("External Only"), &note, "project-external", &outside));
        }
        tiles.push(tile(say!("Built-in Only"), &laptop[0].label, "project-laptop", &laptop));
    }
    tiles
}

pub fn in_use(tiles: &[Tile], monitors: &[Monitor], mirrored: bool) -> usize {
    let on: Vec<&String> = monitors.iter().filter(|m| m.live.on).map(|m| &m.name).collect();
    let mirrored = mirrored && on.len() > 1;
    let same = |tile: &Tile| tile.mirror == mirrored && tile.names.iter().eq(on.iter().copied());
    tiles.iter().position(same).unwrap_or(0)
}

pub fn plan(tile: &Tile, outputs: &[Output], monitors: &[Monitor]) -> (Vec<Output>, Option<String>) {
    let plugged = |o: &Output| monitors.iter().any(|m| m.name == o.name);
    let mut next = outputs.to_vec();
    next.iter_mut().filter(|o| plugged(o)).for_each(|o| o.on = tile.names.contains(&o.name));
    let mut lit: Vec<Output> = next.iter().filter(|o| o.on && plugged(o)).cloned().collect();
    if lit.len() > 1 {
        lit.sort_by_key(|o| !outputs.iter().any(|old| old.on && old.name == o.name));
        for index in 1..lit.len() {
            let (stood, coming) = lit.split_at_mut(index);
            if stood.iter().any(|o| displays::place(o).overlaps(&displays::place(&coming[0]))) {
                coming[0].x = stood.iter().map(displays::place).map(|p| p.x + p.w).max().unwrap_or(0);
                coming[0].y = 0;
            }
        }
        displays::repack(&mut lit, None);
    }
    for output in &mut next {
        if let Some(placed) = lit.iter().find(|o| o.name == output.name) {
            *output = placed.clone();
        }
    }
    let lit = || next.iter().filter(|o| o.on && plugged(o));
    let source = lit().find(|o| o.main).or(lit().next()).filter(|_| tile.mirror).map(|o| o.name.clone());
    (next, source)
}

pub fn rescue(wanted: &[Output], monitors: &[Monitor], lit_by_us: &[String]) -> Vec<(String, bool)> {
    let should = |m: &&Monitor| wanted.iter().any(|o| o.on && o.name == m.name);
    if monitors.iter().any(|m| should(&m)) {
        let ours = monitors.iter().filter(|m| m.live.on && !should(m) && lit_by_us.contains(&m.name));
        ours.map(|m| (m.name.clone(), false)).collect()
    } else {
        monitors.iter().filter(|m| !m.live.on).map(|m| (m.name.clone(), true)).collect()
    }
}

pub fn visitors(state: &State, targets: &[String]) -> Vec<(u64, String)> {
    let used = |id: u64| state.windows.iter().any(|w| w.workspace_id == Some(id));
    let covered = state.workspaces.iter().filter(|w| used(w.id));
    covered.filter_map(|w| Some((w.id, w.output.clone().filter(|name| targets.contains(name))?))).collect()
}

fn move_to(id: u64, output: &str) -> Step {
    ("MoveWorkspaceToMonitor", json!({ "output": output, "reference": { "Id": id } }))
}

fn refocus(state: &State) -> Option<Step> {
    let focused = state.workspaces.iter().find(|w| w.is_focused)?;
    Some(("FocusWorkspace", json!({ "reference": { "Id": focused.id } })))
}

pub fn bring(state: &State, source: &str, visitors: &[(u64, String)]) -> Vec<Step> {
    let mut steps: Vec<Step> = visitors.iter().map(|(id, _)| move_to(*id, source)).collect();
    let focused = state.workspaces.iter().find(|w| w.is_focused);
    let stays = |w: &Workspace| w.output.as_deref() == Some(source) || visitors.iter().any(|(id, _)| *id == w.id);
    let back = if focused.is_some_and(stays) { refocus(state) } else { None };
    steps.push(back.unwrap_or(("FocusMonitor", json!({ "output": source }))));
    steps
}

pub fn send_home(state: &State, visitors: &[(u64, String)], lit: &[String]) -> Vec<Step> {
    let there = |id: u64| state.workspaces.iter().any(|w| w.id == id);
    let going = visitors.iter().filter(|(id, home)| there(*id) && lit.contains(home));
    let mut steps: Vec<Step> = going.map(|(id, home)| move_to(*id, home)).collect();
    if !steps.is_empty() {
        steps.extend(refocus(state));
    }
    steps
}

pub fn is_astray(state: &State, targets: &[String]) -> bool {
    let focused = state.workspaces.iter().find(|w| w.is_focused).and_then(|w| w.output.as_ref());
    focused.is_some_and(|output| targets.contains(output))
}

pub fn fit((width, height): (u32, u32), (room_w, room_h): (f32, f32)) -> Rect {
    let (width, height) = (width as f32, height as f32);
    let zoom = (room_w / width).min(room_h / height);
    let (w, h) = ((width * zoom).round(), (height * zoom).round());
    Rect { x: ((room_w - w) / 2.0).round(), y: ((room_h - h) / 2.0).round(), w, h }
}

pub fn lid_is_closed() -> bool {
    let lids = std::fs::read_dir("/proc/acpi/button/lid").into_iter().flatten().flatten();
    lids.filter_map(|lid| std::fs::read_to_string(lid.path().join("state")).ok()).any(|state| state.contains("closed"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::niri::Window;

    fn output(name: &str, on: bool, x: i32) -> Output {
        Output { name: name.into(), on, mode: "1920x1080@60.000".into(), scale: 1.0, x, y: 0, vrr: false, main: false }
    }

    fn monitor(name: &str, on: bool) -> Monitor {
        let label = if displays::is_laptop(name) { "Laptop Display" } else { "LG ULTRAGEAR" };
        let live = output(name, on, 0);
        Monitor { name: name.into(), label: label.into(), modes: vec![], vrr_supported: false, live }
    }

    fn labels(tiles: &[Tile]) -> Vec<&str> {
        tiles.iter().map(|tile| tile.label.as_str()).collect()
    }

    #[test]
    fn a_laptop_with_a_projector_gets_the_four_usual_choices() {
        let tiles = tiles(&[monitor("eDP-1", true), monitor("HDMI-A-1", true)], false);
        assert_eq!(labels(&tiles), ["Join", "Mirror", "External Only", "Built-in Only"]);
        assert_eq!(tiles[2].names, ["HDMI-A-1"]);
        assert_eq!(tiles[3].names, ["eDP-1"]);
        assert!(tiles[1].mirror && tiles[1].names == ["eDP-1", "HDMI-A-1"]);
    }

    #[test]
    fn a_closed_laptop_is_left_out() {
        let monitors = [monitor("DP-1", true), monitor("HDMI-A-1", true), monitor("eDP-1", false)];
        let found = tiles(&monitors, true);
        assert_eq!(labels(&found), ["Join", "Mirror", "Only DP-1", "Only HDMI-A-1"]);
        assert_eq!(found[0].names, ["DP-1", "HDMI-A-1"]);
        assert_eq!(found[2].note, "LG ULTRAGEAR");
        assert_eq!(labels(&tiles(&monitors, false)), ["Join", "Mirror", "External Only", "Built-in Only"]);
    }

    #[test]
    fn a_closed_laptop_that_is_lit_still_counts() {
        let tiles = tiles(&[monitor("DP-1", true), monitor("eDP-1", true)], true);
        assert_eq!(labels(&tiles), ["Join", "Mirror", "External Only", "Built-in Only"]);
    }

    #[test]
    fn one_display_has_one_choice() {
        assert_eq!(labels(&tiles(&[monitor("eDP-1", true)], true)), ["Built-in Only"]);
        assert_eq!(labels(&tiles(&[monitor("DP-1", true)], true)), ["Only DP-1"]);
        assert!(tiles(&[], true).is_empty());
    }

    #[test]
    fn the_choice_in_use_is_found() {
        let both = [monitor("DP-1", true), monitor("HDMI-A-1", true)];
        let tiles = tiles(&both, true);
        assert_eq!(in_use(&tiles, &both, false), 0);
        assert_eq!(in_use(&tiles, &both, true), 1);
        assert_eq!(in_use(&tiles, &[monitor("DP-1", false), monitor("HDMI-A-1", true)], false), 3);
        assert_eq!(in_use(&tiles, &[monitor("DP-1", true), monitor("HDMI-A-1", false)], true), 2);
    }

    #[test]
    fn going_to_one_display_and_back_keeps_the_arrangement() {
        let monitors = [monitor("DP-1", true), monitor("HDMI-A-1", true), monitor("eDP-1", false)];
        let tiles = tiles(&monitors, true);
        let before = vec![output("HDMI-A-1", true, 0), output("DP-1", true, 1920), output("eDP-1", false, 0)];
        let (alone, mirror) = plan(&tiles[2], &before, &monitors);
        assert_eq!(alone, [output("HDMI-A-1", false, 0), output("DP-1", true, 1920), output("eDP-1", false, 0)]);
        assert_eq!(mirror, None);
        assert_eq!(plan(&tiles[0], &alone, &monitors), (before, None));
    }

    #[test]
    fn joining_displays_never_stacks_them() {
        let monitors = [monitor("DP-1", true), monitor("HDMI-A-1", false)];
        let both = tiles(&monitors, true).remove(0);
        let (joined, _) = plan(&both, &[output("DP-1", true, 0), output("HDMI-A-1", false, 0)], &monitors);
        assert!(joined.iter().all(|o| o.on) && (joined[0].x - joined[1].x).abs() == 1920);
    }

    #[test]
    fn the_main_display_is_the_one_mirrored() {
        let monitors = [monitor("DP-1", true), monitor("HDMI-A-1", true)];
        let both = tiles(&monitors, true).remove(1);
        let mut outputs = vec![output("DP-1", true, 0), output("HDMI-A-1", true, 1920)];
        assert_eq!(plan(&both, &outputs, &monitors).1.as_deref(), Some("DP-1"));
        outputs[1].main = true;
        assert_eq!(plan(&both, &outputs, &monitors), (outputs.clone(), Some("HDMI-A-1".into())));
    }

    #[test]
    fn unplugged_displays_keep_their_settings() {
        let monitors = [monitor("DP-1", true), monitor("HDMI-A-1", true)];
        let tiles = tiles(&monitors, true);
        let away = output("DP-9", true, 3840);
        let outputs = vec![output("DP-1", true, 0), output("HDMI-A-1", true, 1920), away.clone()];
        assert_eq!(plan(&tiles[2], &outputs, &monitors).0[2], away);
    }

    #[test]
    fn losing_every_lit_display_lights_the_others() {
        let wanted = [output("DP-1", true, 0), output("eDP-1", false, 0)];
        let (left, back) = ([monitor("eDP-1", false)], [monitor("DP-1", true), monitor("eDP-1", true)]);
        assert_eq!(rescue(&wanted, &left, &[]), [("eDP-1".to_owned(), true)]);
        assert_eq!(rescue(&wanted, &[monitor("eDP-1", true)], &["eDP-1".into()]), []);
        assert_eq!(rescue(&wanted, &back, &["eDP-1".into()]), [("eDP-1".to_owned(), false)]);
        assert_eq!(rescue(&wanted, &back, &[]), []);
        assert_eq!(rescue(&wanted, &[], &[]), []);
    }

    fn desk() -> State {
        let workspace = |id, idx, output: &str, is_focused| Workspace {
            id,
            idx,
            output: Some(output.into()),
            is_focused,
            ..Workspace::default()
        };
        let window = |id, workspace_id| Window { id, workspace_id: Some(workspace_id), ..Window::default() };
        State {
            workspaces: vec![
                workspace(1, 1, "DP-1", true),
                workspace(2, 1, "HDMI-A-1", false),
                workspace(3, 2, "HDMI-A-1", false),
                workspace(4, 3, "HDMI-A-1", false),
            ],
            windows: vec![window(10, 1), window(11, 2), window(12, 3)],
            ..State::default()
        }
    }

    #[test]
    fn windows_on_covered_displays_come_over_and_go_home_again() {
        let state = desk();
        let targets = ["HDMI-A-1".to_owned()];
        let away = visitors(&state, &targets);
        assert_eq!(away, [(2, "HDMI-A-1".to_owned()), (3, "HDMI-A-1".to_owned())]);
        let steps = bring(&state, "DP-1", &away);
        let names: Vec<&str> = steps.iter().map(|step| step.0).collect();
        assert_eq!(names, ["MoveWorkspaceToMonitor", "MoveWorkspaceToMonitor", "FocusWorkspace"]);
        assert_eq!(steps[0].1, json!({ "output": "DP-1", "reference": { "Id": 2 } }));
        assert_eq!(steps[2].1, json!({ "reference": { "Id": 1 } }));

        let lit = ["DP-1".to_owned(), "HDMI-A-1".to_owned()];
        let home = send_home(&state, &away, &lit);
        assert_eq!(home[1].1, json!({ "output": "HDMI-A-1", "reference": { "Id": 3 } }));
        assert_eq!(home.last().unwrap().0, "FocusWorkspace");
        assert!(send_home(&state, &away, &lit[..1]).is_empty());
        assert!(send_home(&state, &[(99, "HDMI-A-1".into())], &lit).is_empty());
    }

    #[test]
    fn focus_never_stays_on_an_empty_covered_display() {
        let mut state = desk();
        let targets = ["HDMI-A-1".to_owned()];
        for workspace in &mut state.workspaces {
            workspace.is_focused = workspace.id == 4;
        }
        let steps = bring(&state, "DP-1", &visitors(&state, &targets));
        assert_eq!(steps.last().unwrap(), &("FocusMonitor", json!({ "output": "DP-1" })));
        assert!(is_astray(&state, &targets));
        assert!(!is_astray(&desk(), &targets));
    }

    #[test]
    fn the_copy_fits_inside_the_other_display() {
        let rect = |x, y, w, h| Rect { x, y, w, h };
        assert_eq!(fit((1920, 1080), (1920.0, 1080.0)), rect(0.0, 0.0, 1920.0, 1080.0));
        assert_eq!(fit((1920, 1200), (1920.0, 1080.0)), rect(96.0, 0.0, 1728.0, 1080.0));
        assert_eq!(fit((1920, 1080), (1280.0, 1024.0)), rect(0.0, 152.0, 1280.0, 720.0));
    }
}
