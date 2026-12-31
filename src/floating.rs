use crate::niri::State;

type Pair = (f64, f64);

const STEP: f64 = 40.0;
const FARTHEST: i32 = 12;

pub fn free_spot(state: &State, id: u64, screen: Pair) -> Option<Pair> {
    let window = state.windows.iter().find(|w| w.id == id && w.is_floating)?;
    let (x, y) = window.layout.tile_pos_in_workspace_view?;
    let (w, h) = window.layout.tile_size;
    let taken: Vec<Pair> = state
        .windows
        .iter()
        .filter(|w| w.id != id && w.is_floating && w.workspace_id == window.workspace_id)
        .filter_map(|w| w.layout.tile_pos_in_workspace_view)
        .collect();
    let is_free = |at: &Pair| taken.iter().all(|t| (t.0 - at.0).abs() + (t.1 - at.1).abs() >= STEP / 2.0);
    if is_free(&(x, y)) {
        return None;
    }
    let fits = |at: &Pair| at.0 >= 0.0 && at.1 >= 0.0 && at.0 + w <= screen.0 && at.1 + h <= screen.1;
    [(1.0, 1.0), (-1.0, -1.0), (1.0, 0.0), (-1.0, 0.0)]
        .iter()
        .flat_map(|(dx, dy)| {
            (1..=FARTHEST).map(move |n| f64::from(n) * STEP).map(move |far| (x + dx * far, y + dy * far))
        })
        .find(|at| fits(at) && is_free(at))
}

pub fn fills_screen(state: &State, id: u64, screen: Pair) -> bool {
    state.windows.iter().find(|w| w.id == id && w.is_floating).is_some_and(|w| {
        let (width, height) = w.layout.tile_size;
        width >= screen.0 * 0.95 && height >= screen.1 * 0.9
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::niri::{Layout, Window};

    const SCREEN: Pair = (1920.0, 1080.0);

    fn window(id: u64, at: Pair, size: Pair) -> Window {
        let layout = Layout { tile_pos_in_workspace_view: Some(at), tile_size: size };
        Window { id, workspace_id: Some(1), is_floating: true, layout, ..Window::default() }
    }

    fn state(windows: Vec<Window>) -> State {
        State { windows, ..State::default() }
    }

    #[test]
    fn window_alone_or_in_its_own_spot_stays() {
        let size = (900.0, 600.0);
        assert_eq!(free_spot(&state(vec![window(1, (500.0, 200.0), size)]), 1, SCREEN), None);
        let apart = vec![window(1, (500.0, 200.0), size), window(2, (560.0, 200.0), size)];
        assert_eq!(free_spot(&state(apart), 2, SCREEN), None);
    }

    #[test]
    fn window_opened_right_on_top_of_others_steps_aside() {
        let size = (900.0, 600.0);
        let mut windows = vec![window(1, (500.0, 200.0), size), window(2, (500.0, 200.0), size)];
        assert_eq!(free_spot(&state(windows.clone()), 2, SCREEN), Some((540.0, 240.0)));
        windows.push(window(3, (540.0, 240.0), size));
        assert_eq!(free_spot(&state(windows), 2, SCREEN), Some((580.0, 280.0)));
    }

    #[test]
    fn tall_window_steps_sideways_and_never_leaves_the_screen() {
        let size = (944.0, 1064.0);
        let windows = vec![window(1, (488.0, 8.0), size), window(2, (488.0, 8.0), size)];
        assert_eq!(free_spot(&state(windows), 2, SCREEN), Some((528.0, 8.0)));
        let right = vec![window(1, (970.0, 8.0), size), window(2, (970.0, 8.0), size)];
        assert_eq!(free_spot(&state(right), 2, SCREEN), Some((930.0, 8.0)));
        let full = vec![window(1, (0.0, 0.0), SCREEN), window(2, (0.0, 0.0), SCREEN)];
        assert_eq!(free_spot(&state(full), 2, SCREEN), None);
    }

    #[test]
    fn only_floating_windows_on_the_same_workspace_count() {
        let size = (900.0, 600.0);
        let mut windows = vec![window(1, (500.0, 200.0), size), window(2, (500.0, 200.0), size)];
        windows[0].workspace_id = Some(9);
        assert_eq!(free_spot(&state(windows.clone()), 2, SCREEN), None);
        windows[0].workspace_id = Some(1);
        windows[1].is_floating = false;
        assert_eq!(free_spot(&state(windows), 2, SCREEN), None);
    }

    #[test]
    fn floating_window_as_big_as_the_screen_is_too_big() {
        let list = |size| state(vec![window(1, (0.0, 0.0), size)]);
        assert!(fills_screen(&list((1920.0, 1051.0)), 1, SCREEN));
        assert!(fills_screen(&list((1904.0, 1064.0)), 1, SCREEN));
        assert!(!fills_screen(&list((944.0, 1064.0)), 1, SCREEN));
        assert!(!fills_screen(&list((1500.0, 805.0)), 1, SCREEN));
        let mut maximized = list(SCREEN);
        maximized.windows[0].is_floating = false;
        assert!(!fills_screen(&maximized, 1, SCREEN));
    }
}
