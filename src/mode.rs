use crate::niri::{State, Window};
use std::collections::HashMap;

type Size = (f64, f64);

#[derive(Default)]
pub struct Mode {
    kinds: HashMap<u64, Kind>,
}

struct Kind {
    loose: bool,
    landed: Option<Size>,
}

impl Mode {
    pub fn follow(&mut self, state: &State, room: impl Fn(&Window) -> Option<Size>, now: bool) {
        self.kinds.retain(|id, _| state.windows.iter().any(|window| window.id == *id));
        for window in &state.windows {
            let size = window.layout.tile_size;
            let full = room(window).is_some_and(|room| size.0 >= room.0 - 1.0 && size.1 >= room.1 - 1.0);
            let kind = self.kinds.entry(window.id).or_insert(Kind { loose: full && now, landed: None });
            if window.is_floating {
                *kind = Kind { loose: true, landed: None };
            } else if full {
                kind.loose |= kind.landed.take().is_some();
            } else if kind.loose {
                *kind = Kind { loose: false, landed: Some(size) };
            } else if kind.landed != Some(size) {
                kind.landed = None;
            }
        }
    }

    pub fn is_loose(&self, state: &State, default: bool) -> bool {
        let here = state.workspaces.iter().find(|workspace| workspace.is_focused);
        let kind = here.and_then(|workspace| workspace.active_window_id).and_then(|id| self.kinds.get(&id));
        kind.map_or(default, |kind| kind.loose)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::niri::{Layout, Workspace};

    const FULL: (f64, f64) = (1904.0, 1064.0);
    const SMALL: (f64, f64) = (900.0, 600.0);
    const COLUMN: (f64, f64) = (952.0, 1064.0);

    struct Desk {
        state: State,
        mode: Mode,
        now: bool,
    }

    impl Desk {
        fn new() -> Self {
            let workspace = Workspace {
                id: 1,
                is_active: true,
                is_focused: true,
                active_window_id: Some(7),
                ..Workspace::default()
            };
            let window = Window { id: 7, workspace_id: Some(1), is_focused: true, ..Window::default() };
            let state = State { windows: vec![window], workspaces: vec![workspace], overview: false };
            Self { state, mode: Mode::default(), now: true }
        }

        fn then(mut self, is_floating: bool, tile_size: (f64, f64)) -> Self {
            self.state.windows[0].is_floating = is_floating;
            self.state.windows[0].layout = Layout { tile_size, ..Layout::default() };
            self.mode.follow(&self.state, |_| Some(FULL), self.now);
            self
        }

        fn is_loose(&self) -> bool {
            self.mode.is_loose(&self.state, true)
        }
    }

    #[test]
    fn new_windows_do_as_the_one_in_use() {
        assert!(Desk::new().then(true, SMALL).is_loose());
        assert!(!Desk::new().then(false, COLUMN).is_loose());
        assert!(!Desk::new().then(true, SMALL).then(false, SMALL).then(false, COLUMN).is_loose());
        assert!(Desk::new().then(false, COLUMN).then(true, SMALL).is_loose());
    }

    #[test]
    fn maximizing_a_floating_window_is_still_floating() {
        assert!(Desk::new().then(true, SMALL).then(false, FULL).is_loose());
        assert!(Desk::new().then(true, SMALL).then(false, SMALL).then(false, FULL).is_loose());
        assert!(Desk::new().then(true, SMALL).then(false, FULL).then(false, FULL).is_loose());
    }

    #[test]
    fn maximizing_a_window_in_line_keeps_the_line() {
        assert!(!Desk::new().then(false, COLUMN).then(false, FULL).is_loose());
        assert!(!Desk::new().then(true, SMALL).then(false, SMALL).then(false, COLUMN).then(false, FULL).is_loose());
    }

    #[test]
    fn opening_already_maximized_goes_with_the_others() {
        let opened = |now: bool| Desk { now, ..Desk::new() }.then(false, FULL).is_loose();
        assert!(opened(true));
        assert!(!opened(false));
    }

    #[test]
    fn empty_workspace_uses_the_setting() {
        let mut desk = Desk::new().then(false, COLUMN);
        desk.state.workspaces[0].active_window_id = None;
        assert!(desk.mode.is_loose(&desk.state, true));
        assert!(!desk.mode.is_loose(&desk.state, false));
    }

    #[test]
    fn forgets_closed_windows() {
        let mut desk = Desk::new().then(false, COLUMN);
        desk.state.windows.clear();
        desk.mode.follow(&desk.state, |_| Some(FULL), true);
        assert!(desk.mode.kinds.is_empty());
    }
}
