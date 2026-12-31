use crate::{
    apps::Apps,
    minimize::{self, Step},
    niri::{State, Window},
};
use serde_json::json;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    pub id: String,
    pub pinned: bool,
    pub focused: Option<u64>,
    pub recent: Option<u64>,
    pub here: Vec<u64>,
    pub away: Vec<u64>,
    pub elsewhere: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Open {
    pub id: u64,
    pub title: String,
    pub now: bool,
    pub away: bool,
}

fn plain(title: &str) -> &str {
    title.trim_start_matches(|c: char| c.is_whitespace() || !(c.is_ascii() || c.is_alphanumeric())).trim_end()
}

#[derive(Debug, PartialEq)]
pub enum Click {
    Launch,
    Focus(u64),
    Nothing,
}

pub fn items(pinned: &[String], apps: &Apps, state: &State, output: Option<&str>) -> Vec<Item> {
    let mut list: Vec<Item> =
        pinned.iter().map(|id| Item { id: id.clone(), pinned: true, ..Item::default() }).collect();

    let mut windows: Vec<&Window> = state.windows.iter().collect();
    windows.sort_by_key(|w| w.id);
    for w in &windows {
        let Some(app_id) = w.app_id.as_deref().filter(|id| !id.is_empty()) else { continue };
        let id = apps.resolve(app_id).map_or(app_id, |a| &a.id);
        let near = output.is_none_or(|output| state.output_of(w) == Some(output));
        let away = near && minimize::is_away(state, w);
        let here = near && !away;
        let at = match list.iter().position(|i| i.id == id) {
            Some(at) => at,
            None if near => {
                list.push(Item { id: id.to_owned(), ..Item::default() });
                list.len() - 1
            }
            None => continue,
        };
        let item = &mut list[at];
        if here && w.is_focused {
            item.focused = Some(w.id);
        }
        let place = match (here, away) {
            (true, _) => &mut item.here,
            (_, true) => &mut item.away,
            _ => &mut item.elsewhere,
        };
        place.push(w.id);
    }

    let recency = |id: &u64| windows.iter().find(|w| w.id == *id).and_then(|w| w.focus_timestamp);
    for item in &mut list {
        for ids in [&mut item.here, &mut item.away, &mut item.elsewhere] {
            ids.sort_by_key(|id| std::cmp::Reverse(recency(id)));
        }
        item.recent = item.here.first().into_iter().chain(item.away.first()).max_by_key(|id| recency(id)).copied();
    }
    list
}

pub fn open(place: usize, pinned: &[String], apps: &Apps, state: &State, only_one: bool) -> Vec<Step> {
    let here = state.workspaces.iter().find(|w| w.is_focused).and_then(|w| w.output.as_deref());
    let list = items(pinned, apps, state, here.filter(|_| !only_one));
    let Some(item) = place.checked_sub(1).and_then(|at| list.get(at)) else { return vec![] };
    let in_sight = |id: &&u64| state.windows.iter().any(|w| w.id == **id && !minimize::is_away(state, w));
    let click = match item.focused {
        Some(now) => next_after(now, item.here.iter().chain(&item.elsewhere).filter(in_sight).copied().collect())
            .or(item.away.first()),
        None => item.click(),
    };
    let mut steps = match (click, apps.resolve(&item.id)) {
        (Click::Launch, Some(app)) => vec![("Spawn", json!({ "command": app.argv }))],
        (Click::Focus(id), _) => minimize::show(state, Some(id)),
        _ => return vec![],
    };
    steps.push(("CloseOverview", json!({})));
    steps
}

fn next_after(now: u64, mut ids: Vec<u64>) -> Click {
    ids.sort_unstable();
    match ids.iter().find(|id| **id > now).or(ids.first()) {
        Some(id) if *id != now => Click::Focus(*id),
        _ => Click::Nothing,
    }
}

impl Click {
    fn or(self, id: Option<&u64>) -> Self {
        match (self, id) {
            (Self::Nothing, Some(id)) => Self::Focus(*id),
            (click, _) => click,
        }
    }
}

impl Item {
    pub fn count(&self) -> usize {
        self.here.len() + self.away.len() + self.elsewhere.len()
    }

    pub fn runs(&self) -> bool {
        self.count() > 0
    }

    pub fn opened(&self, state: &State) -> Vec<Open> {
        let mut ids = [&self.here[..], &self.away, &self.elsewhere].concat();
        ids.sort_unstable();
        let windows = ids.iter().filter_map(|id| state.windows.iter().find(|w| w.id == *id));
        let open = |w: &Window| {
            let title = w.title.as_deref().map(plain).filter(|title| !title.is_empty()).unwrap_or(&self.id);
            Open { id: w.id, title: title.into(), now: w.is_focused, away: minimize::is_away(state, w) }
        };
        windows.map(open).collect()
    }

    pub fn to_close(&self) -> Vec<u64> {
        if self.here.is_empty() { [&self.away[..], &self.elsewhere].concat() } else { self.here.clone() }
    }

    pub fn click(&self) -> Click {
        match (self.focused, self.away.first(), self.recent.or(self.elsewhere.first().copied())) {
            (Some(_), Some(last), _) => Click::Focus(*last),
            (Some(now), None, _) => next_after(now, self.here.clone()),
            (None, _, Some(id)) => Click::Focus(id),
            (None, _, None) => Click::Launch,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        apps::App,
        niri::{Timestamp, Window, Workspace},
    };
    use serde_json::json;

    fn window(id: u64, app: &str, workspace: u64, focused_at: u64) -> Window {
        Window {
            id,
            app_id: Some(app.into()),
            workspace_id: Some(workspace),
            focus_timestamp: Some(Timestamp { secs: focused_at, nanos: 0 }),
            ..Window::default()
        }
    }

    fn state(windows: Vec<Window>) -> State {
        let workspace =
            |id, output: &str| Workspace { id, output: Some(output.into()), is_active: true, ..Workspace::default() };
        State { windows, workspaces: vec![workspace(1, "DP-1"), workspace(2, "HDMI-A-1")], ..State::default() }
    }

    #[test]
    fn pinned_come_first_then_apps_running_on_this_output() {
        let s = state(vec![window(1, "gimp", 1, 1), window(2, "firefox", 1, 2), window(3, "mpv", 2, 3)]);
        let list = items(&["Alacritty".into(), "firefox".into()], &Apps::default(), &s, Some("DP-1"));
        assert_eq!(list.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["Alacritty", "firefox", "gimp"]);
        assert_eq!(list[1].here, [2]);
        assert!(!list[2].pinned);
    }

    #[test]
    fn windows_on_other_output_are_kept_apart_most_recent_first() {
        let s = state(vec![window(1, "firefox", 1, 1), window(2, "firefox", 1, 5), window(3, "firefox", 2, 9)]);
        let list = items(&["firefox".into()], &Apps::default(), &s, Some("DP-1"));
        assert_eq!(list[0].here, [2, 1]);
        assert_eq!(list[0].elsewhere, [3]);
    }

    #[test]
    fn number_opens_the_pinned_app_at_that_place() {
        let mut s = state(vec![window(1, "gimp", 1, 1), window(2, "firefox", 1, 2)]);
        s.workspaces[0].is_focused = true;
        let mpv = App {
            id: "mpv".into(),
            name: "mpv".into(),
            icon: String::new(),
            argv: vec!["mpv".into()],
            ..App::default()
        };
        let (pinned, apps) = (["mpv".into(), "firefox".into()], Apps { list: vec![mpv] });
        let steps = |place| open(place, &pinned, &apps, &s, false);
        let closing = ("CloseOverview", json!({}));
        assert_eq!(steps(1), [("Spawn", json!({ "command": ["mpv"] })), closing.clone()]);
        assert_eq!(steps(2), [("FocusWindow", json!({ "id": 2 })), closing]);
        assert_eq!(steps(3)[0], ("FocusWindow", json!({ "id": 1 })));
        assert_eq!(steps(4), []);
        assert_eq!(steps(0), []);
    }

    #[test]
    fn the_only_dock_shows_apps_of_every_display() {
        let mut s = state(vec![window(1, "gimp", 1, 1), window(2, "settings", 2, 2), window(3, "foot", 2, 3)]);
        s.workspaces[0].is_focused = true;
        let list = items(&["foot".into()], &Apps::default(), &s, None);
        assert_eq!(list.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["foot", "gimp", "settings"]);
        assert_eq!((list[0].here.as_slice(), list[2].here.as_slice()), ([3].as_slice(), [2].as_slice()));
        let third = open(3, &["foot".into()], &Apps::default(), &s, true);
        assert_eq!(third.first(), Some(&("FocusWindow", json!({ "id": 2 }))));
    }

    #[test]
    fn number_pressed_again_visits_every_window_on_all_screens_but_not_those_put_away() {
        let mut windows: Vec<Window> = (1..=4).map(|id| window(id, "foot", 1, 9)).collect();
        windows[2].workspace_id = Some(2);
        windows[3].workspace_id = Some(3);
        let mut s = state(windows);
        s.workspaces[0].is_focused = true;
        let away =
            Workspace { id: 3, name: Some("thu-nho-DP-1".into()), output: Some("DP-1".into()), ..Workspace::default() };
        s.workspaces.push(away);
        let mut next = |now: u64| {
            s.windows.iter_mut().for_each(|w| w.is_focused = w.id == now);
            s.workspaces.iter_mut().for_each(|w| w.is_focused = w.id == if now == 3 { 2 } else { 1 });
            open(1, &["foot".into()], &Apps::default(), &s, false).first().cloned()
        };
        let focus = |id: u64| Some(("FocusWindow", json!({ "id": id })));
        assert_eq!([next(1), next(2), next(3)], [focus(2), focus(3), focus(1)]);
    }

    #[test]
    fn click_launches_focuses_or_cycles() {
        let mut item = Item::default();
        assert_eq!(item.click(), Click::Launch);
        item.elsewhere = vec![9];
        assert_eq!(item.click(), Click::Focus(9));
        (item.here, item.recent) = (vec![3, 2, 1], Some(3));
        assert_eq!(item.click(), Click::Focus(3));
        item.focused = Some(2);
        assert_eq!(item.click(), Click::Focus(3));
        item.focused = Some(3);
        assert_eq!(item.click(), Click::Focus(1));
        item.here = vec![3];
        assert_eq!(item.click(), Click::Nothing);
    }

    fn with_store(windows: Vec<Window>, focused: u64) -> State {
        let mut s = state(windows);
        let name = Some(crate::minimize::store("DP-1"));
        s.workspaces.push(Workspace { id: 9, idx: 2, name, output: Some("DP-1".into()), ..Workspace::default() });
        s.workspaces[0].is_focused = true;
        s.windows.iter_mut().for_each(|w| w.is_focused = w.id == focused);
        s
    }

    #[test]
    fn click_brings_back_the_one_put_away_last_even_while_others_are_in_sight() {
        let away = vec![window(1, "foot", 1, 9), window(2, "foot", 9, 7), window(3, "foot", 9, 8)];
        let click = |s: &State| items(&["foot".into()], &Apps::default(), s, None)[0].click();
        assert_eq!(click(&with_store(away, 1)), Click::Focus(3));
    }

    #[test]
    fn click_from_another_app_goes_to_the_window_used_last_put_away_or_not() {
        let click = |s: &State| items(&["foot".into()], &Apps::default(), s, None)[0].click();
        let just_put_away = vec![window(1, "foot", 1, 3), window(2, "foot", 9, 7), window(4, "firefox", 1, 9)];
        assert_eq!(click(&with_store(just_put_away, 4)), Click::Focus(2));
        let long_ago = vec![window(1, "foot", 1, 8), window(2, "foot", 9, 2), window(4, "firefox", 1, 9)];
        assert_eq!(click(&with_store(long_ago, 4)), Click::Focus(1));
    }

    #[test]
    fn its_windows_are_listed_in_the_order_they_were_opened() {
        let mut s = with_store(vec![window(5, "foot", 1, 3), window(2, "foot", 9, 7), window(3, "foot", 2, 9)], 5);
        s.windows[0].title = Some("vim".into());
        s.windows[1].title = Some(String::new());
        let item = &items(&["foot".into()], &Apps::default(), &s, Some("DP-1"))[0];
        let open = |id, title: &str, now, away| Open { id, title: title.into(), now, away };
        assert_eq!(
            item.opened(&s),
            [open(2, "foot", false, true), open(3, "foot", false, false), open(5, "vim", true, false)]
        );
    }

    #[test]
    fn a_spinner_in_front_of_a_title_is_left_out() {
        let said = |title| plain(title);
        assert_eq!([said("✳ Lỗi email"), said("◐ Lỗi email"), said("⠂ Lỗi email")], ["Lỗi email"; 3]);
        assert_eq!([said("~/Repos"), said("(1) Hộp thư"), said("- x")], ["~/Repos", "(1) Hộp thư", "- x"]);
        assert_eq!(said(" ◑ "), "");
    }

    #[test]
    fn number_brings_one_back_when_no_other_window_is_in_sight() {
        let s = with_store(vec![window(1, "foot", 1, 9), window(2, "foot", 9, 7)], 1);
        let steps = open(1, &["foot".into()], &Apps::default(), &s, true);
        assert_eq!(steps.first(), Some(&minimize::show(&s, Some(2))[0]));
    }

    #[test]
    fn minimized_app_stays_on_its_dock_but_looks_put_away() {
        let mut s = state(vec![window(1, "gimp", 3, 1), window(2, "mpv", 4, 1)]);
        for (id, output) in [(3, "DP-1"), (4, "HDMI-A-1")] {
            let name = Some(crate::minimize::store(output));
            s.workspaces.push(Workspace { id, name, output: Some(output.into()), ..Workspace::default() });
        }
        let list = items(&[], &Apps::default(), &s, Some("DP-1"));
        assert_eq!(list.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["gimp"]);
        assert_eq!((list[0].here.as_slice(), list[0].away.as_slice()), ([].as_slice(), [1].as_slice()));
        assert_eq!(list[0].click(), Click::Focus(1));
        assert!(list[0].runs());
        assert_eq!(list[0].to_close(), [1]);
    }
}
