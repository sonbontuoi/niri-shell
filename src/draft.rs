use crate::{
    config::{Config, Output},
    displays::{self, Monitor},
};

pub struct Draft {
    saved: Config,
    now: Config,
}

impl Draft {
    pub fn new(saved: Config) -> Self {
        Self { now: saved.clone(), saved }
    }

    pub fn saved(&self) -> &Config {
        &self.saved
    }

    pub fn now(&self) -> &Config {
        &self.now
    }

    pub fn edit(&mut self, change: impl FnOnce(&mut Config)) {
        change(&mut self.now);
    }

    pub fn arrange(&mut self, outputs: Vec<Output>, monitors: &[Monitor]) {
        let untouched = outputs == displays::merge(&self.saved.outputs, monitors);
        self.now.outputs = if untouched { self.saved.outputs.clone() } else { outputs };
    }

    pub fn changed(&self) -> bool {
        self.now != self.saved
    }

    pub fn undo(&mut self) {
        self.now = self.saved.clone();
    }

    pub fn hear(&mut self, seen: Config) {
        let look = self.now.look.taking(&self.now.look, &seen.look);
        let saved = Config { look: self.saved.look.taking(&self.now.look, &seen.look), ..seen };
        self.now = Config { look, ..self.now.taking(&self.saved, &saved) };
        self.saved = saved;
    }

    pub fn accept(&mut self, saved: Config) {
        self.now = saved.clone();
        self.saved = saved;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> Draft {
        Draft::new(Config { pinned: vec!["Alacritty".into()], ..Config::default() })
    }

    fn monitors() -> Vec<Monitor> {
        displays::parse(
            r#"{"DP-1":{"name":"DP-1","make":"LG","model":"ULTRAGEAR","serial":null,"physical_size":null,
            "modes":[{"width":1920,"height":1080,"refresh_rate":143981,"is_preferred":true}],"current_mode":0,
            "is_custom_mode":false,"vrr_supported":false,"vrr_enabled":false,
            "logical":{"x":0,"y":0,"width":1920,"height":1080,"scale":1.0,"transform":"Normal"}}}"#,
        )
    }

    #[test]
    fn waits_until_applied() {
        let mut draft = draft();
        assert!(!draft.changed());
        draft.edit(|c| c.dock.icon = 64.0);
        assert!(draft.changed());
        assert_eq!((draft.saved().dock.icon, draft.now().dock.icon), (48.0, 64.0));
    }

    #[test]
    fn setting_it_back_by_hand_leaves_nothing_to_apply() {
        let mut draft = draft();
        draft.edit(|c| c.dock.icon = 64.0);
        draft.edit(|c| c.dock.icon = 48.0);
        assert!(!draft.changed());
    }

    #[test]
    fn undo_drops_every_change() {
        let mut draft = draft();
        draft.edit(|c| c.dock.icon = 64.0);
        draft.edit(|c| c.wallpaper = Some("/a.png".into()));
        draft.undo();
        assert_eq!(draft.now(), &self::draft().saved);
        assert!(!draft.changed());
    }

    #[test]
    fn undo_goes_back_to_the_last_applied() {
        let mut draft = draft();
        draft.edit(|c| c.dock.icon = 64.0);
        draft.accept(draft.now().clone());
        assert!(!draft.changed());
        draft.edit(|c| c.dock.icon = 80.0);
        draft.undo();
        assert_eq!(draft.now().dock.icon, 64.0);
    }

    #[test]
    fn monitors_put_back_where_they_were_are_not_a_change() {
        let (mut draft, monitors) = (draft(), monitors());
        let live = displays::merge(&[], &monitors);
        assert_eq!(live.len(), 1);
        let mut moved = live.clone();
        moved[0].scale = 1.25;
        draft.arrange(moved, &monitors);
        assert!(draft.changed());
        draft.arrange(live, &monitors);
        assert!(!draft.changed());
        assert!(draft.now().outputs.is_empty());
    }

    #[test]
    fn a_change_made_elsewhere_shows_up_and_is_not_ours_to_apply() {
        let mut draft = Draft::new(Config::default());
        let mut seen = Config::default();
        seen.night.on = !seen.night.on;
        seen.look.dark = !seen.look.dark;
        draft.hear(seen.clone());
        assert_eq!(draft.now(), &seen);
        assert!(!draft.changed());
    }

    #[test]
    fn what_is_being_edited_survives_a_change_made_elsewhere() {
        let mut draft = Draft::new(Config::default());
        draft.edit(|config| {
            config.dock.icon = 61.0;
            config.look.text = 21.0 * 0.05;
        });
        let mut seen = Config::default();
        seen.notices.quiet = true;
        seen.look.text = 1.05;
        draft.hear(seen);
        assert!(draft.now().notices.quiet && draft.saved().notices.quiet);
        assert_eq!((draft.now().dock.icon, draft.saved().look.text), (61.0, 1.0));
        assert!(draft.changed());
        draft.undo();
        assert!(draft.now().notices.quiet && draft.now().look.text == 1.0);
    }

    #[test]
    fn a_switch_turned_elsewhere_wins_over_the_same_switch_being_edited() {
        let mut draft = Draft::new(Config::default());
        draft.edit(|config| {
            config.look.dark = true;
            config.night.on = true;
        });
        let mut seen = Config::default();
        seen.look.dark = false;
        draft.hear(seen);
        assert!(!draft.now().look.dark && draft.now().night.on);
    }
}
