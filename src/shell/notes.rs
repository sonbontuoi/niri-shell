use super::{
    Shell,
    panels::{Moment, Panel},
};
use crate::{
    icons,
    line::Line,
    minimize,
    notify::{
        Note, Why,
        bubble::{Bubble, GAP, MOST, WIDTH},
        card::{Card, Part},
        server::{self, Say},
        talkers,
    },
    sheet::Sheet,
    status::News,
};
use calloop::{
    RegistrationToken,
    timer::{TimeoutAction, Timer},
};
use serde_json::json;
use smithay_client_toolkit::{reexports::client::protocol::wl_surface::WlSurface, shell::wlr_layer::Anchor};
use std::{collections::HashMap, io, sync::Arc, time::Duration};
use tiny_skia::Pixmap;

const NAME: &str = "niri-shell-note";
const AFTER_POINTING: Duration = Duration::from_secs(3);
const BELOW_BAR: f32 = 8.0;
const LOOK: u32 = 96;

#[derive(Default)]
pub(super) struct Notes {
    bubbles: Vec<Panel<Bubble>>,
    line: Line<Say>,
    timers: HashMap<u32, RegistrationToken>,
}

impl Shell {
    pub(super) fn hear_notes(&mut self, tell: impl Fn(News) -> bool + Send + Sync + 'static) -> io::Result<()> {
        let line = self.notes.line.clone();
        std::thread::Builder::new().name("notify".into()).spawn(move || server::listen(&line, tell)).map(drop)
    }

    fn say(&self, say: Say) {
        self.notes.line.send(say);
    }

    pub(super) fn noted(&mut self, mut note: Note) {
        let names = [note.entry.as_str(), note.app.as_str()];
        let app = names.into_iter().filter(|name| !name.is_empty()).find_map(|name| self.apps.resolve(name)).cloned();
        let icon = match app {
            Some(app) => {
                (note.app, note.entry) = (app.name, app.id);
                app.icon
            }
            None => {
                note.entry.clone_from(&note.app);
                note.icon.clone()
            }
        };
        let (id, lasts) = (note.id, note.lasts);
        if let Err(error) = talkers::remember(&talkers::file(), &note.entry) {
            eprintln!("could not remember the app that notified: {error}");
        }
        if self.config.notices.muted.contains(&note.entry) {
            return self.say(Say::Closed(id, Why::Lost));
        }
        note.look = self.note_look(&note.entry, &icon);
        let reading = self.is_inbox_open();
        let rings = self.status.facts.book.rings(&note, reading || self.config.notices.quiet);
        if let Some(file) = self.config.sound.alert.as_ref().filter(|_| rings) {
            self.ring.say(file);
        }
        for lost in self.status.facts.book.take(note, reading || self.config.notices.quiet) {
            self.say(Say::Closed(lost, Why::Expired));
        }
        for extra in self.status.facts.book.crowd(MOST) {
            self.let_go(extra);
        }
        if reading {
            self.status.facts.book.read_all();
        }
        self.time_note(id, lasts);
        self.stack_notes();
    }

    pub(super) fn move_notes_in(&mut self) {
        let showing: Vec<u32> = self.status.facts.book.showing().map(|note| note.id).collect();
        for id in showing {
            self.let_go(id);
        }
        self.status.facts.book.read_all();
        self.stack_notes();
        self.tell_facts();
    }

    pub(super) fn clear_notes(&mut self) {
        for id in self.status.facts.book.clear() {
            self.time_note(id, None);
            self.say(Say::Closed(id, Why::Dismissed));
        }
        self.stack_notes();
        self.tell_facts();
    }

    fn note_look(&self, app: &str, icon: &str) -> Option<Arc<Pixmap>> {
        if let Some(known) = self.shelf.icons.get(app) {
            return Some(known.clone());
        }
        let path = icons::find(&self.icon_roots, &self.icon_theme, icon, LOOK).filter(|_| !icon.is_empty())?;
        icons::load(&path, LOOK).map(Arc::new)
    }

    fn time_note(&mut self, id: u32, lasts: Option<Duration>) {
        if let Some(old) = self.notes.timers.remove(&id) {
            self.handle.remove(old);
        }
        let Some(lasts) = lasts else { return };
        let timer = self.handle.insert_source(Timer::from_duration(lasts), move |_, (), shell: &mut Self| {
            shell.notes.timers.remove(&id);
            shell.let_go(id);
            shell.stack_notes();
            shell.tell_facts();
            TimeoutAction::Drop
        });
        self.notes.timers.extend(timer.ok().map(|timer| (id, timer)));
    }

    fn let_go(&mut self, id: u32) {
        self.time_note(id, None);
        if self.status.facts.book.hide(id) {
            self.say(Say::Closed(id, Why::Expired));
        }
    }

    pub(super) fn drop_note(&mut self, id: u32, why: Why) {
        self.time_note(id, None);
        if self.status.facts.book.remove(id) {
            self.say(Say::Closed(id, why));
        }
        self.stack_notes();
    }

    pub(super) fn act_on_note(&mut self, id: u32, part: Part) {
        let Some(note) = self.status.facts.book.note(id) else { return };
        let key = match part {
            Part::Button(index) => note.buttons().nth(index).map(|(key, _)| key.clone()),
            Part::Body => note.opens().then(|| "default".to_owned()),
            Part::Close => None,
        };
        let (app, stays) = (note.entry.clone(), note.stays);
        if let Some(key) = key {
            self.open_film(id, &key);
            self.say(Say::Acted(id, key));
        }
        if part == Part::Body {
            self.show_app(&app);
        }
        if part == Part::Close || !stays {
            self.drop_note(id, Why::Dismissed);
        }
    }

    fn show_app(&self, app: &str) {
        let ours = |id: &Option<String>| {
            id.as_deref().is_some_and(|id| self.apps.resolve(id).map_or(id, |app| app.id.as_str()) == app)
        };
        let windows = self.niri.windows.iter().filter(|window| ours(&window.app_id));
        if let Some(window) = windows.max_by_key(|window| window.focus_timestamp) {
            for (name, fields) in minimize::show(&self.niri, Some(window.id)) {
                self.socket.act(name, fields);
            }
            self.socket.act("CloseOverview", json!({}));
        }
    }

    pub(super) fn stack_notes(&mut self) {
        let width = WIDTH;
        let cards: Vec<Card> =
            self.status.facts.book.stack().into_iter().map(|note| Card::new(note, width, &self.painter)).collect();
        for panel in &mut self.notes.bubbles {
            if cards.iter().all(|card| card.id != panel.sheet.id()) {
                panel.sheet.close();
            }
        }
        let here = self.here().unwrap_or_default();
        let bar = self.bars.iter().find(|bar| bar.output == here).or(self.bars.first());
        let (output, mut top) = match bar {
            Some(bar) => (bar.output.clone(), bar.sheet.style.margin + bar.sheet.style.height + BELOW_BAR),
            None => (here, BELOW_BAR),
        };
        for card in cards {
            let height = card.height();
            let open = |panel: &&mut Panel<Bubble>| panel.sheet.id() == card.id && !panel.sheet.is_closing();
            if let Some(panel) = self.notes.bubbles.iter_mut().find(open) {
                panel.sheet.change(card);
                panel.sheet.move_to(top);
            } else {
                let sheet = Bubble::new(card, top, self.motion);
                let margin = sheet.top().unwrap_or_default();
                let panel = self.open_panel(sheet, NAME, output.clone(), |_, layer| {
                    layer.set_anchor(Anchor::TOP);
                    layer.set_margin(margin, 0, 0, 0);
                });
                self.notes.bubbles.extend(panel);
            }
            top += height + GAP;
        }
        self.refresh_notes();
    }

    fn refresh_notes(&mut self) {
        let mut bubbles = std::mem::take(&mut self.notes.bubbles);
        bubbles.retain_mut(|panel| panel.sheet.at_rest() || panel.refresh(self));
        self.notes.bubbles = bubbles;
    }

    pub(super) fn note_moment(&mut self, surface: &WlSurface, moment: Moment) -> bool {
        let bubbles = std::mem::take(&mut self.notes.bubbles);
        let (bubbles, ours) = self.meet_all(bubbles, surface, moment);
        self.notes.bubbles = bubbles;
        ours
    }

    pub(super) fn bubble_of(&self, surface: &WlSurface) -> Option<usize> {
        self.notes.bubbles.iter().position(|panel| panel.is(surface))
    }

    pub(super) fn bubble_pointed(&mut self, index: usize, at: Option<(f32, f32)>) {
        let was = self.is_note_pointed();
        self.notes.bubbles[index].sheet.point(at);
        let now = self.is_note_pointed();
        if was != now {
            let book = &self.status.facts.book;
            let passing: Vec<u32> =
                book.stack().into_iter().filter(|note| note.lasts.is_some()).map(|note| note.id).collect();
            for id in passing {
                self.time_note(id, (!now).then_some(AFTER_POINTING));
            }
        }
        self.refresh_notes();
    }

    fn is_note_pointed(&self) -> bool {
        self.notes.bubbles.iter().any(|panel| panel.sheet.is_pointed())
    }

    pub(super) fn bubble_clicked(&mut self, index: usize, x: f32, y: f32) {
        let sheet = &self.notes.bubbles[index].sheet;
        if let Some(part) = sheet.part(x, y) {
            let id = sheet.id();
            self.act_on_note(id, part);
            self.tell_facts();
        }
    }
}
