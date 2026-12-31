use super::{Deed, MARGIN};
use crate::{
    anim::{Fade, Spring, clear},
    glide::Glide,
    media::{Press, Track},
    notify::{
        Note,
        card::{BELL, Card, Part},
    },
    render::{self, BLUE, CLEAR, Painter, TEXT, WHITE, rgba},
    stack::{Block, RADIUS, Stack},
    status::{
        Facts,
        chores::{Chore, Lane},
    },
    view::Rect,
};
use niri_shell_tongue::say;
use std::sync::Arc;
use tiny_skia::{Pixmap, PixmapMut};

pub const WIDTH: f32 = 376.0;
pub const BELL_SIDE: f32 = 40.0;
const PAD: f32 = 16.0;
const INNER: f32 = WIDTH - PAD * 2.0;
const HEAD: f32 = 52.0;
const FOOT: f32 = 50.0;
const MEDIA: f32 = 76.0;
const ART: f32 = 52.0;
const PRESS: f32 = 32.0;
const PRESSES: [Press; 3] = [Press::Back, Press::Play, Press::Next];
const SWITCH: (f32, f32) = (40.0, 22.0);
const BACK: &str = "media-skip-backward-symbolic";
const START: &str = "media-playback-start-symbolic";
const PAUSE: &str = "media-playback-pause-symbolic";
const NEXT: &str = "media-skip-forward-symbolic";
const SONG: &str = "audio-x-generic-symbolic";
pub const SYMBOLS: [&str; 5] = [BACK, START, PAUSE, NEXT, SONG];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Clear,
    Quiet,
    Media(Press),
    Note(u32, Part),
}

#[derive(Debug)]
struct Told {
    note: Note,
    card: Card,
}

impl Block for Told {
    fn height(&self) -> f32 {
        self.card.height()
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Song {
    title: String,
    artist: String,
    art: Option<Arc<Pixmap>>,
}

#[derive(Debug)]
pub struct Inbox {
    height: f32,
    fresh: Option<Vec<Note>>,
    heard: Option<Track>,
    opened: bool,
    list: Stack<Told>,
    track: Option<Track>,
    song: Fade<Song>,
    playing: Spring,
    can: [Spring; 3],
    media: Spring,
    quiet: Spring,
    empty: Spring,
    last: Option<(f32, f32)>,
    glide: Glide,
    motion: bool,
}

fn same(a: &Note, b: &Note) -> bool {
    (a.id, a.at, &a.title, &a.body) == (b.id, b.at, &b.title, &b.body)
}

fn view(height: f32, media: f32) -> Rect {
    let above = HEAD + (MEDIA + 10.0) * media;
    Rect { x: MARGIN, y: MARGIN + above, w: WIDTH, h: height - above - FOOT }
}

impl Inbox {
    pub fn new(height: f32, motion: bool) -> Self {
        let quick = Spring::new(0.0, 20.0);
        Self {
            height,
            fresh: Some(Vec::new()),
            heard: None,
            opened: false,
            list: Stack::new(view(height, 0.0), PAD),
            track: None,
            song: Fade::new(Song::default()),
            playing: quick,
            can: [quick; 3],
            media: Spring::new(0.0, 16.0),
            quiet: quick,
            empty: quick,
            last: None,
            glide: Glide::default(),
            motion,
        }
    }

    pub fn tell(&mut self, facts: &Facts) {
        self.quiet.to(f32::from(facts.quiet));
        self.media.to(f32::from(facts.media.is_some()));
        self.list.room = view(self.height, self.media.target()).h;
        if facts.media.is_some() && facts.media != self.track {
            self.heard.clone_from(&facts.media);
        }
        let told = facts.book.notes();
        if self.list.staying().count() != told.len()
            || !self.list.staying().zip(told).all(|(a, b)| same(&a.block.note, b))
        {
            self.fresh = Some(told.to_vec());
        }
    }

    pub fn measure(&mut self, painter: &Painter) {
        if let Some(track) = self.heard.take() {
            let room = INNER - ART - 36.0 - PRESS * 3.0;
            self.song.set(Song {
                title: render::shortened(painter, &track.title, 13.5, room),
                artist: render::shortened(painter, &track.artist, 12.0, room),
                art: track.art.clone(),
            });
            self.playing.to(f32::from(track.playing));
            for (can, press) in self.can.iter_mut().zip(PRESSES) {
                can.to(if track.can(press) { 1.0 } else { 0.35 });
            }
            self.track = Some(track);
        }
        if let Some(notes) = self.fresh.take() {
            let told = |a: &Told, b: &Note| (a.note.id == b.id).then(|| same(&a.note, b));
            self.list.fill(notes, told, |note| Told { card: Card::new(&note, INNER, painter), note });
            self.empty.to(f32::from(self.list.is_empty()));
            self.aim();
        }
        if !self.opened {
            self.opened = true;
            self.list.snap();
            self.springs().for_each(Spring::snap);
            self.list.view = view(self.height, self.media.value);
        }
    }

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        [&mut self.playing, &mut self.media, &mut self.quiet, &mut self.empty].into_iter().chain(&mut self.can)
    }

    pub fn step(&mut self, dt: f32) -> bool {
        let motion = self.motion;
        let mut moving = self.song.step(dt, motion) | self.list.step(dt, motion);
        for spring in self.springs() {
            if !motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        }
        self.list.view = view(self.height, self.media.value);
        if moving {
            self.aim();
        }
        moving | self.glide.step(dt, motion) | self.list.lamp.step(dt, motion)
    }

    pub fn at_rest(&self) -> bool {
        let own = [&self.playing, &self.media, &self.quiet, &self.empty];
        self.fresh.is_none()
            && self.heard.is_none()
            && self.glide.at_rest()
            && self.list.at_rest()
            && self.song.before.is_none()
            && own.into_iter().chain(&self.can).all(Spring::resting)
    }

    fn emptiness(&self) -> f32 {
        clear(1.0 - self.empty.value.clamp(0.0, 1.0))
    }

    fn song_place(&self) -> Rect {
        Rect { x: MARGIN + PAD, y: MARGIN + HEAD, w: INNER, h: MEDIA }
    }

    fn quiet_row(&self) -> Rect {
        Rect { x: MARGIN + PAD - 6.0, y: MARGIN + self.height - FOOT + 7.0, w: INNER + 12.0, h: 36.0 }
    }

    pub fn spots(&self) -> Vec<(Spot, Rect)> {
        let mut spots = vec![(Spot::Quiet, self.quiet_row())];
        if self.empty.target() == 0.0 {
            let x = MARGIN + WIDTH - PAD - 62.0;
            spots.push((Spot::Clear, Rect { x, y: MARGIN + 13.0, w: 62.0, h: 28.0 }));
        }
        if self.media.target() > 0.0 {
            let card = self.song_place();
            for (place, press) in PRESSES.into_iter().enumerate() {
                let x = card.x + card.w - 10.0 - PRESS * (3 - place) as f32;
                spots.push((Spot::Media(press), Rect { x, y: card.y + (MEDIA - PRESS) / 2.0, w: PRESS, h: PRESS }));
            }
        }
        for item in self.list.staying() {
            let parts = item.block.card.parts(self.list.place(item)).into_iter();
            let id = item.block.card.id;
            spots.extend(parts.filter_map(|(part, at)| Some((Spot::Note(id, part), self.list.within(at)?))));
        }
        spots
    }

    fn hit(&self, x: f32, y: f32) -> Option<(Spot, Rect)> {
        self.spots().into_iter().find(|(_, at)| at.has(x, y))
    }

    pub fn point(&mut self, at: Option<(f32, f32)>) {
        self.last = at;
        self.aim();
    }

    fn aim(&mut self) {
        let hit = self.last.and_then(|(x, y)| self.hit(x, y));
        let mut lit = None;
        let wholes: Vec<Rect> = self.list.items.iter().map(|item| self.list.whole(item)).collect();
        for (item, whole) in self.list.items.iter_mut().zip(wholes) {
            let part = match hit {
                Some((Spot::Note(id, part), _)) if id == item.block.card.id && item.stays() => Some(part),
                _ => None,
            };
            item.over.to(f32::from(part.is_some()));
            lit = lit.or(part.map(|part| {
                let radius = match part {
                    Part::Body => RADIUS,
                    Part::Close => 12.0,
                    Part::Button(_) => 10.0,
                };
                (item.block.card.place(whole, part), radius)
            }));
        }
        self.list.lamp.aim(lit);
        self.glide.aim(hit.and_then(|(spot, at)| match spot {
            Spot::Clear => Some((at, 14.0)),
            Spot::Quiet => Some((at, 12.0)),
            Spot::Media(_) => Some((at, PRESS / 2.0)),
            Spot::Note(..) => None,
        }));
    }

    pub fn click(&mut self, x: f32, y: f32) -> Option<Deed> {
        match self.hit(x, y)?.0 {
            Spot::Clear => Some(Deed::ClearNotes),
            Spot::Quiet => Some(Deed::Quiet(self.quiet.target() == 0.0)),
            Spot::Note(id, part) => Some(Deed::Note(id, part)),
            Spot::Media(press) => {
                let track = self.track.as_ref().filter(|track| track.can(press))?;
                if press == Press::Play {
                    self.playing.to(1.0 - self.playing.target());
                }
                Some(Deed::Do(Lane::Sound, Chore::Order(track.press(press))))
            }
        }
    }

    pub fn wheel(&mut self, x: f32, y: f32, distance: f32) -> bool {
        let ours = self.list.view.has(x, y);
        if ours {
            self.list.wheel(distance);
            self.aim();
        }
        ours
    }

    pub fn paint_list(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        self.list.paint(
            canvas,
            scale,
            |canvas, item, at| item.block.card.paint_ground(canvas, at, item.shown(), scale),
            |canvas, item, at| {
                let light = (item.shown(), item.over.value.clamp(0.0, 1.0));
                item.block.card.paint(painter, canvas, at, light, scale);
            },
        );
    }

    pub fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let left = MARGIN + PAD;
        painter.text(canvas, say!("Notifications"), (left + 4.0, MARGIN + 33.0), 15.0, (TEXT, 1.0), scale);
        let some = 1.0 - self.empty.value.clamp(0.0, 1.0);
        let clear_at = Rect { x: MARGIN + WIDTH - PAD - 62.0, y: MARGIN + 13.0, w: 62.0, h: 28.0 };
        render::pane(canvas, clear_at, 14.0, CLEAR, some, scale);
        if self.media.value > 0.0 {
            render::pane(canvas, self.song_place(), RADIUS, CLEAR, self.media.value.min(1.0), scale);
        }
        self.glide.paint(canvas, (0.0, 0.0), 0.14, scale);
        let word_x = clear_at.x + (clear_at.w - painter.measure(say!("Clear"), 12.5)) / 2.0;
        painter.text(canvas, say!("Clear"), (word_x, clear_at.y + 18.5), 12.5, (TEXT, some), scale);
        self.paint_song(painter, canvas, scale);
        self.paint_nothing(painter, canvas, scale);

        let row = self.quiet_row();
        painter.text(canvas, say!("Do Not Disturb"), (left + 4.0, row.y + 22.5), 13.0, (TEXT, 0.9), scale);
        let on = self.quiet.value.clamp(0.0, 1.0);
        let (w, h) = SWITCH;
        let track = Rect { x: row.x + row.w - 10.0 - w, y: row.y + (row.h - h) / 2.0, w, h };
        render::fill(canvas, track, h / 2.0, rgba(WHITE, 0.16 * (1.0 - on)), scale);
        render::fill(canvas, track, h / 2.0, rgba(BLUE, on), scale);
        let knob = Rect { x: track.x + 2.0 + (w - h) * on, y: track.y + 2.0, w: h - 4.0, h: h - 4.0 };
        render::fill(canvas, knob, knob.h / 2.0, rgba(WHITE, 0.95), scale);
    }

    fn paint_nothing(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let seen = self.emptiness();
        if seen <= 0.0 {
            return;
        }
        let view = self.list.view;
        let middle = (view.x + view.w / 2.0, view.y + view.h / 2.0);
        let bell = Rect { x: middle.0 - BELL_SIDE / 2.0, y: middle.1 - BELL_SIDE + 4.0, w: BELL_SIDE, h: BELL_SIDE };
        painter.glyph(canvas, BELL, bell, 0.4 * seen, scale);
        let words = say!("No Notifications");
        let at = (middle.0 - painter.measure(words, 13.0) / 2.0, middle.1 + 28.0);
        painter.text(canvas, words, at, 13.0, (TEXT, 0.55 * seen), scale);
    }

    fn paint_song(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let seen = clear(1.0 - self.media.value.clamp(0.0, 1.0));
        if seen <= 0.0 {
            return;
        }
        let card = self.song_place();
        let amount = self.song.amount();
        let old = self.song.before.as_ref().map(|song| (song, clear(amount)));
        for (song, share) in old.into_iter().chain([(&self.song.now, clear(1.0 - amount))]) {
            let seen = seen * share;
            let art = Rect { x: card.x + 12.0, y: card.y + (MEDIA - ART) / 2.0, w: ART, h: ART };
            if let Some(picture) = &song.art {
                render::picture(canvas, picture, art, 11.0, seen, scale);
            } else {
                render::fill(canvas, art, 11.0, rgba(WHITE, 0.09 * seen), scale);
                let icon = Rect { x: art.x + 18.0, y: art.y + 18.0, w: 16.0, h: 16.0 };
                painter.glyph(canvas, SONG, icon, 0.8 * seen, scale);
            }
            let x = art.x + ART + 12.0;
            painter.text(canvas, &song.title, (x, card.y + 34.0), 13.5, (TEXT, seen), scale);
            painter.text(canvas, &song.artist, (x, card.y + 53.0), 12.0, (TEXT, 0.65 * seen), scale);
        }
        let playing = self.playing.value.clamp(0.0, 1.0);
        for (place, can) in self.can.iter().enumerate() {
            let x = card.x + card.w - 10.0 - PRESS * (3 - place) as f32 + 8.0;
            let at = Rect { x, y: card.y + (MEDIA - 16.0) / 2.0, w: 16.0, h: 16.0 };
            let seen = seen * can.value;
            match place {
                0 => painter.glyph(canvas, BACK, at, seen, scale),
                1 => {
                    painter.glyph(canvas, START, at, seen * clear(playing), scale);
                    painter.glyph(canvas, PAUSE, at, seen * clear(1.0 - playing), scale);
                }
                _ => painter.glyph(canvas, NEXT, at, seen, scale),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Track;

    const HEIGHT: f32 = 434.0;

    fn facts(ids: std::ops::Range<u32>) -> Facts {
        let mut facts = Facts::default();
        for id in ids {
            facts.book.take(Note { id, title: format!("n{id}"), body: "one\ntwo".into(), ..Note::default() }, true);
        }
        facts
    }

    fn settled(facts: &Facts) -> Inbox {
        let mut inbox = Inbox::new(HEIGHT, true);
        inbox.tell(facts);
        settle(&mut inbox);
        inbox
    }

    fn settle(inbox: &mut Inbox) {
        inbox.measure(&Painter::default());
        while inbox.step(1.0 / 60.0) {}
        assert!(inbox.at_rest());
    }

    fn middle(inbox: &Inbox, spot: Spot) -> (f32, f32) {
        let (_, at) = inbox.spots().into_iter().find(|(known, _)| *known == spot).unwrap();
        (at.x + at.w / 2.0, at.y + at.h / 2.0)
    }

    #[test]
    fn it_opens_with_everything_already_in_place() {
        let mut inbox = Inbox::new(HEIGHT, true);
        inbox.tell(&facts(1..4));
        assert!(!inbox.at_rest());
        inbox.measure(&Painter::default());
        assert!(inbox.list.items.iter().all(|item| item.seen.value == 1.0 && item.y.resting()));
        assert_eq!(inbox.list.items.iter().map(|item| item.block.card.id).collect::<Vec<_>>(), [3, 2, 1]);
    }

    #[test]
    fn a_new_one_fades_in_on_top_and_pushes_the_others_down() {
        let mut inbox = settled(&facts(1..3));
        let was = inbox.list.items[0].y.value;
        inbox.tell(&facts(1..4));
        inbox.measure(&Painter::default());
        assert_eq!((inbox.list.items[0].block.card.id, inbox.list.items[0].seen.value), (3, 0.0));
        assert!(inbox.list.items[1].y.value == was && inbox.list.items[1].y.target() > was);
        settle(&mut inbox);
        assert_eq!(inbox.list.items[0].seen.value, 1.0);
    }

    #[test]
    fn a_closed_one_fades_out_and_the_others_close_the_gap() {
        let mut inbox = settled(&facts(1..4));
        let mut left = facts(1..4);
        left.book.remove(2);
        inbox.tell(&left);
        inbox.measure(&Painter::default());
        assert_eq!(inbox.list.items.len(), 3);
        assert!(inbox.list.items[1].seen.value == 1.0 && inbox.list.items[1].seen.target() == 0.0);
        settle(&mut inbox);
        assert_eq!(inbox.list.items.iter().map(|item| item.block.card.id).collect::<Vec<_>>(), [3, 1]);
        assert_eq!(inbox.list.items[1].y.value, inbox.list.items[0].block.card.height() + crate::stack::GAP);
    }

    #[test]
    fn every_button_does_its_own_thing() {
        let mut inbox = settled(&facts(1..3));
        let click = |inbox: &mut Inbox, spot| {
            let (x, y) = middle(inbox, spot);
            inbox.click(x, y)
        };
        assert_eq!(click(&mut inbox, Spot::Clear), Some(Deed::ClearNotes));
        assert_eq!(click(&mut inbox, Spot::Quiet), Some(Deed::Quiet(true)));
        assert_eq!(click(&mut inbox, Spot::Note(1, Part::Close)), Some(Deed::Note(1, Part::Close)));
        let track = Track { player: "p".into(), title: "Song".into(), playing: true, next: true, ..Track::default() };
        inbox.tell(&Facts { media: Some(track.clone()), quiet: true, ..facts(1..3) });
        settle(&mut inbox);
        assert_eq!(click(&mut inbox, Spot::Quiet), Some(Deed::Quiet(false)));
        let order = Deed::Do(Lane::Sound, Chore::Order(track.press(Press::Play)));
        assert_eq!(click(&mut inbox, Spot::Media(Press::Play)), Some(order));
        assert_eq!(click(&mut inbox, Spot::Media(Press::Back)), None);
        inbox.tell(&facts(0..0));
        settle(&mut inbox);
        assert!(inbox.spots().iter().all(|(spot, _)| *spot == Spot::Quiet));
    }

    #[test]
    fn it_scrolls_only_as_far_as_there_is_something_to_see() {
        let mut inbox = settled(&facts(0..12));
        let first = middle(&inbox, Spot::Note(11, Part::Body));
        assert!(inbox.wheel(first.0, first.1, -50.0));
        settle(&mut inbox);
        assert_eq!(inbox.list.scroll.value, 0.0);
        inbox.wheel(first.0, first.1, 90_000.0);
        settle(&mut inbox);
        assert!(inbox.list.scroll.value > 0.0 && inbox.list.scroll.value == inbox.list.furthest());
        assert!(inbox.spots().iter().all(|(spot, _)| *spot != Spot::Note(11, Part::Body)));
        let view = inbox.list.view;
        assert!(inbox.spots().iter().all(|(spot, at)| {
            !matches!(spot, Spot::Note(..)) || (at.y >= view.y - 0.1 && at.y + at.h <= view.y + view.h + 0.1)
        }));
        assert!(!inbox.wheel(WIDTH + 100.0, 200.0, 10.0));
        inbox.tell(&facts(0..1));
        settle(&mut inbox);
        assert_eq!(inbox.list.scroll.value, 0.0);
    }

    #[test]
    fn the_light_stays_on_its_card_while_the_list_moves() {
        let mut inbox = settled(&facts(0..12));
        let (x, y) = middle(&inbox, Spot::Note(10, Part::Body));
        inbox.point(Some((x, y)));
        settle(&mut inbox);
        inbox.wheel(x, y, 10.0);
        for _ in 0..20 {
            inbox.step(1.0 / 60.0);
            let card = inbox.list.place(&inbox.list.items[1]);
            assert!((inbox.list.lamp.rect().y + inbox.list.top() - card.y).abs() < 0.5);
        }
        inbox.wheel(x, y, 50.0);
        settle(&mut inbox);
        let under = inbox.hit(x, y).unwrap().1;
        assert!((inbox.list.lamp.rect().y + inbox.list.top() - under.y).abs() < 0.5);
    }

    #[test]
    fn the_light_leaves_with_what_it_was_on() {
        let track = Track { player: "p".into(), title: "Song".into(), playing: true, ..Track::default() };
        let mut inbox = settled(&Facts { media: Some(track), ..facts(0..0) });
        let (x, y) = middle(&inbox, Spot::Media(Press::Play));
        inbox.point(Some((x, y)));
        settle(&mut inbox);
        assert_eq!(inbox.glide.seen(), 1.0);
        inbox.tell(&facts(0..0));
        settle(&mut inbox);
        assert_eq!(inbox.glide.seen(), 0.0);
    }

    #[test]
    fn words_never_lie_on_top_of_each_other() {
        let mut inbox = settled(&facts(1..3));
        let quiet = |inbox: &Inbox| {
            for (place, item) in inbox.list.items.iter().enumerate() {
                for other in &inbox.list.items[place + 1..] {
                    let (a, b) = (inbox.list.place(item), inbox.list.place(other));
                    let deep = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
                    let both = item.shown().min(other.shown());
                    assert!(deep <= a.h * 0.55 || both < 0.12, "chồng {deep} rõ {both}");
                }
            }
            let words = inbox.list.items.iter().map(|item| item.shown()).fold(0.0, f32::max);
            assert!(words.min(inbox.emptiness()) < 0.12);
        };
        for ids in [1..4, 1..3, 0..0, 1..2] {
            inbox.tell(&facts(ids));
            inbox.measure(&Painter::default());
            while inbox.step(1.0 / 144.0) {
                quiet(&inbox);
            }
        }
    }

    #[test]
    fn what_is_scrolled_away_never_shows_outside_the_list() {
        let mut inbox = settled(&facts(0..12));
        inbox.wheel(60.0, 200.0, 130.0);
        settle(&mut inbox);
        let mut canvas = tiny_skia::Pixmap::new(420, 460).unwrap();
        inbox.paint_list(&Painter::default(), &mut canvas.as_mut(), 1.0);
        let view = inbox.list.view;
        let lit = |line: usize| canvas.pixels()[line * 420..(line + 1) * 420].iter().any(|pixel| pixel.alpha() > 0);
        assert!((0..view.y as usize).all(|line| !lit(line)));
        assert!(((view.y + view.h).ceil() as usize..460).all(|line| !lit(line)));
        assert!(lit((view.y + view.h / 2.0) as usize));
    }
}
