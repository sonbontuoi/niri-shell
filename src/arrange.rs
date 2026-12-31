use crate::{
    minimize::Step,
    niri::{State, Window},
};
use serde_json::json;

pub fn switch(state: &State) -> Vec<Step> {
    let Some(here) = state.workspaces.iter().find(|w| w.is_focused) else { return vec![] };
    let ours = |w: &&Window| w.workspace_id == Some(here.id);
    let mut windows: Vec<&Window> = state.windows.iter().filter(ours).collect();
    windows.sort_by(|a, b| left(a).total_cmp(&left(b)));
    let selected = state.windows.iter().find(|w| w.is_focused);
    let Some(guide) = selected.filter(|w| ours(w)).or(windows.first().copied()) else { return vec![] };

    let tile = guide.is_floating;
    windows.retain(|w| w.is_floating == tile);
    let step = |name: &'static str, w: &Window| (name, json!({ "id": w.id }));
    let mut steps = Vec::new();
    if tile {
        steps.push(step("FocusWindow", windows[0]));
        windows[1..].reverse();
    }
    let name = if tile { "MoveWindowToTiling" } else { "MoveWindowToFloating" };
    steps.extend(windows.iter().map(|w| step(name, w)));
    steps.extend(selected.map(|w| step("FocusWindow", w)));
    steps
}

fn left(window: &Window) -> f64 {
    window.layout.tile_pos_in_workspace_view.map_or(f64::MAX, |(x, _)| x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::niri::Workspace;

    fn window(id: u64, workspace: u64, floating: bool, x: f64) -> Window {
        let mut window = Window { id, workspace_id: Some(workspace), is_floating: floating, ..Window::default() };
        window.layout.tile_pos_in_workspace_view = Some((x, 0.0));
        window
    }

    fn state(windows: Vec<Window>, focused: u64) -> State {
        let mut state = State { windows, ..State::default() };
        state.windows.iter_mut().for_each(|w| w.is_focused = w.id == focused);
        for (id, output) in [(1, "DP-1"), (2, "HDMI-A-1"), (3, "DP-1")] {
            let output = Some(output.into());
            state.workspaces.push(Workspace {
                id,
                output,
                is_active: id < 3,
                is_focused: id == 1,
                ..Workspace::default()
            });
        }
        state
    }

    fn on(name: &'static str, id: u64) -> Step {
        (name, json!({ "id": id }))
    }

    #[test]
    fn free_windows_line_up_from_left_to_right_and_the_selected_one_stays_selected() {
        let steps =
            switch(&state(vec![window(1, 1, true, 500.0), window(2, 1, true, 10.0), window(3, 1, true, 90.0)], 3));
        let tile = "MoveWindowToTiling";
        assert_eq!(steps, [on("FocusWindow", 2), on(tile, 2), on(tile, 1), on(tile, 3), on("FocusWindow", 3)]);
    }

    #[test]
    fn lined_up_windows_all_become_free() {
        let steps =
            switch(&state(vec![window(1, 1, false, 0.0), window(2, 1, true, 5.0), window(3, 1, false, 900.0)], 1));
        let free = "MoveWindowToFloating";
        assert_eq!(steps, [on(free, 1), on(free, 3), on("FocusWindow", 1)]);
    }

    #[test]
    fn other_screens_and_other_workspaces_are_left_alone() {
        let list = vec![window(1, 1, true, 50.0), window(2, 2, true, 0.0), window(3, 3, true, 0.0)];
        assert_eq!(switch(&state(list.clone(), 1)).iter().filter(|(name, _)| *name != "FocusWindow").count(), 1);
        assert_eq!(switch(&state(list, 9))[1], on("MoveWindowToTiling", 1));
        assert_eq!(switch(&state(vec![], 0)), []);
    }

    #[test]
    fn the_settings_window_goes_along_with_the_others() {
        let mut settings = window(9, 1, true, 0.0);
        settings.app_id = Some(crate::kdl::SETTINGS_ID.into());
        let steps = switch(&state(vec![settings, window(1, 1, true, 50.0)], 1));
        assert_eq!(steps.iter().filter(|(name, _)| *name == "MoveWindowToTiling").count(), 2);
    }
}
