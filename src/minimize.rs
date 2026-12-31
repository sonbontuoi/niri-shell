use crate::niri::{Socket, State, Window, Workspace};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader},
    path::PathBuf,
    time::Duration,
};

pub type Step = (&'static str, Value);

pub fn store(output: &str) -> String {
    format!("thu-nho-{output}")
}

fn is_store(workspace: &Workspace) -> bool {
    workspace.name.as_deref().is_some_and(|name| name.starts_with("thu-nho-"))
}

pub fn is_away(state: &State, window: &Window) -> bool {
    state.workspace_of(window).is_some_and(|w| is_store(w) && !w.is_active)
}

pub fn visited(state: &State) -> Vec<Step> {
    let in_view = state.workspaces.iter().filter(|w| is_store(w) && w.is_active && !state.overview);
    in_view.map(forget).collect()
}

fn forget(store: &Workspace) -> Step {
    ("UnsetWorkspaceName", json!({ "reference": { "Id": store.id } }))
}

pub fn hide(state: &State, id: Option<u64>) -> Vec<Step> {
    plan_hide(state, id).unwrap_or_default()
}

fn plan_hide(state: &State, id: Option<u64>) -> Option<Vec<Step>> {
    let window = state.windows.iter().find(|w| id.map_or(w.is_focused, |id| w.id == id))?;
    let here = state.workspace_of(window).filter(|w| !is_store(w) || w.is_active)?;
    let name = store(here.output.as_deref()?);
    let others = || state.workspaces.iter().filter(|w| w.id != here.id);
    let last = others().filter(|w| w.output == here.output).max_by_key(|w| w.idx)?;
    let mut steps: Vec<Step> = is_store(here).then(|| forget(here)).into_iter().collect();
    let (prepare, id) = match others().find(|w| w.name.as_ref() == Some(&name)) {
        Some(w) => (("MoveWorkspaceToIndex", json!({ "index": last.idx - 1, "reference": { "Id": w.id } })), w.id),
        None => (("SetWorkspaceName", json!({ "name": name, "workspace": { "Id": last.id } })), last.id),
    };
    steps.extend([prepare, send_to(window.id, id, false)]);
    Some(steps)
}

pub fn show(state: &State, id: Option<u64>) -> Vec<Step> {
    let away = state.windows.iter().filter(|w| is_away(state, w));
    let Some(id) = id.or_else(|| away.max_by_key(|w| w.focus_timestamp).map(|w| w.id)) else { return vec![] };
    let focus = ("FocusWindow", json!({ "id": id }));
    let window = state.windows.iter().find(|w| w.id == id && is_away(state, w));
    let from = window.and_then(|w| state.workspace_of(w));
    let Some((from, to)) = from.and_then(|from| Some((from, standing_place(state, from)?))) else { return vec![focus] };
    let mut steps = vec![send_to(id, to.id, true), focus];
    if state.windows.iter().filter(|w| w.workspace_id == Some(from.id)).count() == 1 {
        steps.push(forget(from));
    }
    steps
}

fn standing_place<'a>(state: &'a State, from: &Workspace) -> Option<&'a Workspace> {
    state.workspaces.iter().find(|w| w.output == from.output && w.is_active)
}

fn send_to(window: u64, workspace: u64, focus: bool) -> Step {
    ("MoveWindowToWorkspace", json!({ "window_id": window, "focus": focus, "reference": { "Id": workspace } }))
}

pub fn run(plan: impl FnOnce(&State) -> Vec<Step>) -> io::Result<()> {
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default());
    let turn = std::fs::File::create(runtime.join("niri-shell-minimize.lock"))?;
    turn.lock()?;
    let socket = Socket::from_env()?;
    let events = socket.events()?;
    events.set_read_timeout(Some(Duration::from_secs(1)))?;
    let mut state = State::default();
    for line in BufReader::new(events).lines() {
        let line = line?;
        state.apply(&line);
        if !state.workspaces.is_empty() && line.starts_with("{\"WindowsChanged\"") {
            break;
        }
    }
    for (name, args) in plan(&state) {
        socket.act(name, args);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::niri::{Timestamp, Window, Workspace};

    fn window(id: u64, workspace: u64, focused_at: u64) -> Window {
        Window {
            id,
            workspace_id: Some(workspace),
            focus_timestamp: Some(Timestamp { secs: focused_at, nanos: 0 }),
            ..Window::default()
        }
    }

    fn workspace(id: u64, idx: u8, name: Option<&str>, focused: bool) -> Workspace {
        let (name, output) = (name.map(Into::into), Some("DP-1".into()));
        Workspace { id, idx, name, output, is_active: focused, is_focused: focused, active_window_id: None }
    }

    fn focused(mut state: State, id: u64) -> State {
        state.windows.iter_mut().for_each(|w| w.is_focused = w.id == id);
        state
    }

    fn plain() -> State {
        let workspaces = vec![workspace(10, 1, None, true), workspace(11, 2, None, false)];
        focused(State { windows: vec![window(1, 10, 1), window(2, 10, 2)], workspaces, ..State::default() }, 2)
    }

    fn put_away(windows: Vec<Window>, standing_in_store: bool) -> State {
        let workspaces = vec![
            workspace(10, 1, None, !standing_in_store),
            workspace(11, 2, Some("thu-nho-DP-1"), standing_in_store),
            workspace(12, 3, None, false),
        ];
        State { windows, workspaces, ..State::default() }
    }

    fn moved(window: u64, focus: bool, to: Value) -> Step {
        ("MoveWindowToWorkspace", json!({ "window_id": window, "focus": focus, "reference": to }))
    }

    #[test]
    fn first_one_turns_the_empty_last_workspace_into_a_store() {
        let steps = hide(&plain(), None);
        let named = ("SetWorkspaceName", json!({ "name": "thu-nho-DP-1", "workspace": { "Id": 11 } }));
        assert_eq!(steps, [named, moved(2, false, json!({ "Id": 11 }))]);
    }

    #[test]
    fn next_ones_go_to_the_same_store_kept_at_the_end() {
        let steps = hide(&focused(put_away(vec![window(1, 10, 1), window(2, 11, 2)], false), 1), None);
        let last = ("MoveWorkspaceToIndex", json!({ "index": 2, "reference": { "Id": 11 } }));
        assert_eq!(steps, [last, moved(1, false, json!({ "Id": 11 }))]);
    }

    #[test]
    fn nothing_to_hide_without_a_focused_window_or_inside_the_store() {
        assert_eq!(hide(&focused(plain(), 0), None), []);
        assert_eq!(hide(&put_away(vec![window(2, 11, 2)], false), Some(2)), []);
    }

    #[test]
    fn shows_the_one_put_away_last_and_keeps_the_store_while_used() {
        let steps = show(&put_away(vec![window(1, 11, 5), window(2, 11, 9), window(3, 10, 20)], false), None);
        assert_eq!(steps, [moved(2, true, json!({ "Id": 10 })), ("FocusWindow", json!({ "id": 2 }))]);
    }

    #[test]
    fn showing_the_only_one_removes_the_store() {
        let steps = show(&put_away(vec![window(1, 11, 5)], false), Some(1));
        let forget = ("UnsetWorkspaceName", json!({ "reference": { "Id": 11 } }));
        assert_eq!(steps, [moved(1, true, json!({ "Id": 10 })), ("FocusWindow", json!({ "id": 1 })), forget]);
    }

    #[test]
    fn a_store_in_view_is_an_ordinary_workspace_to_put_things_away_from() {
        let state = focused(put_away(vec![window(1, 11, 5), window(2, 11, 3)], true), 1);
        assert!(!is_away(&state, &state.windows[0]));
        let forget = ("UnsetWorkspaceName", json!({ "reference": { "Id": 11 } }));
        let named = ("SetWorkspaceName", json!({ "name": "thu-nho-DP-1", "workspace": { "Id": 12 } }));
        assert_eq!(hide(&state, None), [forget, named, moved(1, false, json!({ "Id": 12 }))]);
        assert_eq!(show(&state, None), []);
        assert_eq!(show(&state, Some(2)), [("FocusWindow", json!({ "id": 2 }))]);
    }

    #[test]
    fn a_visited_store_opens_up_but_not_from_the_overview() {
        let mut state = put_away(vec![window(1, 11, 5)], true);
        assert_eq!(visited(&state), [("UnsetWorkspaceName", json!({ "reference": { "Id": 11 } }))]);
        state.overview = true;
        assert_eq!(visited(&state), []);
        assert_eq!(visited(&put_away(vec![window(1, 11, 5)], false)), []);
    }

    #[test]
    fn it_comes_back_on_the_display_it_was_put_away_on() {
        let mut state = put_away(vec![window(1, 11, 5), window(2, 11, 3)], false);
        state.workspaces[0].is_focused = false;
        let other = Workspace { output: Some("HDMI-A-1".into()), ..workspace(20, 1, None, true) };
        state.workspaces.insert(0, other);
        assert_eq!(show(&state, Some(1))[0], moved(1, true, json!({ "Id": 10 })));
    }

    #[test]
    fn a_store_whose_display_is_gone_opens_on_the_one_that_took_it() {
        let mut state = put_away(vec![window(1, 11, 5), window(2, 11, 3)], false);
        state.workspaces.iter_mut().for_each(|w| w.output = Some("HDMI-A-1".into()));
        assert_eq!(show(&state, Some(1))[0], moved(1, true, json!({ "Id": 10 })));
    }

    #[test]
    fn window_that_is_not_put_away_is_only_focused() {
        assert_eq!(show(&plain(), Some(1)), [("FocusWindow", json!({ "id": 1 }))]);
        assert_eq!(show(&plain(), None), []);
    }

    #[test]
    fn button_on_another_window_puts_that_one_away() {
        assert_eq!(hide(&plain(), Some(1))[1], moved(1, false, json!({ "Id": 11 })));
        assert_eq!(hide(&plain(), Some(99)), []);
    }
}
