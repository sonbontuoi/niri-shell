use crate::{
    anim::{Spring, clear},
    flip::{Flip, Hinge, Pose},
    glide::Glide,
    render::{self, Painter, TEXT, WHITE},
    view::Rect,
};
use niri_shell_tongue::say;
use tiny_skia::{Pixmap, PixmapMut};

pub const WIDTH: f32 = 525.0;
pub const HEIGHT: f32 = 76.0;
const PANEL: (f32, f32) = (473.0, 64.0);
const TOP: f32 = 6.0;
const KIND: f32 = 42.0;
const MODES: f32 = KIND * 2.0 + 13.0;
const EXTRA: f32 = 44.0;
const PAD: f32 = 8.0;
const CELL: f32 = 84.0;
const INK: [u8; 3] = [30, 30, 36];
const RECORD: [u8; 3] = [237, 51, 59];

pub const DRAWINGS: [(&str, &[u8]); 8] = [
    ("capture-area", include_bytes!("icons/area.svg")),
    ("capture-screen", include_bytes!("icons/screen.svg")),
    ("capture-window", include_bytes!("icons/window.svg")),
    ("capture-close", include_bytes!("icons/close.svg")),
    ("capture-camera", include_bytes!("icons/camera.svg")),
    ("capture-film", include_bytes!("icons/film.svg")),
    ("capture-sound", include_bytes!("icons/sound.svg")),
    ("capture-mute", include_bytes!("icons/mute.svg")),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    Area,
    Screen,
    Window,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Button {
    Film(bool),
    Choose(Mode),
    Shoot,
    Sound,
    Close,
}

const COUNT: usize = 8;
const SHOOT: usize = 5;
const SOUND: usize = 6;
const CLOSE: usize = 7;
const BUTTONS: [Button; COUNT] = [
    Button::Film(false),
    Button::Film(true),
    Button::Choose(Mode::Area),
    Button::Choose(Mode::Screen),
    Button::Choose(Mode::Window),
    Button::Shoot,
    Button::Sound,
    Button::Close,
];

pub struct Bar {
    mode: Mode,
    at: Option<(f32, f32)>,
    held: Option<Button>,
    slide: Spring,
    kind: Spring,
    voice: Spring,
    hover: [Spring; COUNT],
    glide: Glide,
    press: [Spring; COUNT],
}

impl Default for Bar {
    fn default() -> Self {
        let still = |speed| [Spring::new(0.0, speed); COUNT];
        Self {
            mode: Mode::Area,
            at: None,
            held: None,
            slide: Spring::new(0.0, 24.0),
            kind: Spring::new(0.0, 22.0),
            voice: Spring::new(0.0, 24.0),
            hover: still(26.0),
            glide: Glide::default(),
            press: still(40.0),
        }
    }
}

impl Bar {
    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn choose(&mut self, mode: Mode) {
        self.mode = mode;
        self.slide.to(mode as usize as f32);
    }

    pub fn filming(&self) -> bool {
        self.kind.target() > 0.0
    }

    pub fn film(&mut self, on: bool) {
        self.kind.to(f32::from(on));
    }

    pub fn sound(&self) -> bool {
        self.voice.target() > 0.0
    }

    pub fn toggle_sound(&mut self) {
        self.voice.to(1.0 - self.voice.target());
    }

    fn panel(&self) -> Rect {
        let w = PANEL.0 + EXTRA * self.kind.value;
        Rect { x: (WIDTH - w) / 2.0, y: TOP, w, h: PANEL.1 }
    }

    fn place(&self, index: usize) -> Rect {
        let (start, top) = (self.panel().x + PAD, TOP + PAD);
        let shoot = start + MODES + CELL * 3.0 + 12.0;
        let film = self.kind.value;
        match index {
            0 | 1 => Rect { x: start + KIND * index as f32, y: top, w: KIND, h: 48.0 },
            SHOOT => Rect { x: shoot, y: top, w: 48.0, h: 48.0 },
            SOUND => Rect { x: shoot + 60.0, y: top + 6.0, w: 36.0 * film, h: 36.0 },
            CLOSE => Rect { x: shoot + 60.0 + EXTRA * film, y: top + 6.0, w: 36.0, h: 36.0 },
            cell => Rect { x: start + MODES + CELL * (cell - 2) as f32, y: top, w: CELL, h: 48.0 },
        }
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Button> {
        BUTTONS.into_iter().enumerate().find(|(index, _)| self.place(*index).has(x, y)).map(|(_, button)| button)
    }

    pub fn covers(&self, x: f32, y: f32) -> bool {
        self.panel().has(x, y)
    }

    pub fn point(&mut self, at: Option<(f32, f32)>, pressed: Option<Button>) {
        (self.at, self.held) = (at, pressed);
        self.light();
    }

    pub fn over(&self) -> Option<Button> {
        self.at.and_then(|(x, y)| self.hit(x, y))
    }

    fn light(&mut self) {
        let over = self.over();
        for (index, button) in BUTTONS.into_iter().enumerate() {
            self.hover[index].to(f32::from(over == Some(button)));
            self.press[index].to(f32::from(over == Some(button) && self.held == over));
        }
        let place = BUTTONS.iter().position(|button| over == Some(*button) && *button != Button::Shoot);
        self.glide.aim(place.map(|index| (self.place(index), if index >= SOUND { 18.0 } else { 13.0 })));
    }

    pub fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        [&mut self.slide, &mut self.kind, &mut self.voice].into_iter().chain(&mut self.hover).chain(&mut self.press)
    }

    pub fn step(&mut self, dt: f32, motion: bool) {
        if !self.kind.resting() {
            self.light();
        }
        self.glide.step(dt, motion);
    }

    pub fn at_rest(&self) -> bool {
        let own = [&self.slide, &self.kind, &self.voice].into_iter();
        own.chain(&self.hover).chain(&self.press).all(Spring::resting) && self.glide.at_rest()
    }

    pub fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, pose: Pose, below: Option<&Pixmap>, scale: f32) {
        let film = self.kind.value.clamp(0.0, 1.0);
        let mark = |canvas: &mut PixmapMut, at: Rect| {
            render::fill(canvas, at, 13.0, render::rgba(WHITE, 0.16), scale);
        };
        let (first, area) = (self.place(0), self.place(2));
        mark(canvas, Rect { x: first.x + KIND * self.kind.value, ..first });
        mark(canvas, Rect { x: area.x + CELL * self.slide.value, ..area });
        let line = Rect { x: area.x - 7.0, y: area.y + 12.0, w: 1.0, h: 24.0 };
        render::fill(canvas, line, 0.5, render::rgba(WHITE, 0.16), scale);

        self.glide.paint(canvas, (0.0, 0.0), 0.09, scale);

        let icon = |canvas: &mut PixmapMut, name: &'static str, index: usize, side: f32, seen: f32| {
            let cell = self.place(index);
            let side = side * (1.0 - 0.1 * self.press[index].value);
            let at = Rect { x: cell.x + (cell.w - side) / 2.0, y: cell.y + (cell.h - side) / 2.0, w: side, h: side };
            painter.glyph(canvas, name, at, seen, scale);
        };
        for (index, near) in [1.0 - film, film].into_iter().enumerate() {
            let seen = 0.65 + 0.35 * near.max(self.hover[index].value);
            icon(canvas, DRAWINGS[4 + index].0, index, 20.0, seen);
        }

        for (place, label) in [say!("Area"), say!("Screen"), say!("Window")].into_iter().enumerate() {
            let index = place + 2;
            let cell = self.place(index);
            let near = 1.0 - (self.slide.value - place as f32).abs().min(1.0);
            let seen = 0.65 + 0.35 * near.max(self.hover[index].value);
            let side = 20.0 * (1.0 - 0.1 * self.press[index].value);
            let icon =
                Rect { x: cell.x + (CELL - side) / 2.0, y: cell.y + 6.0 + (20.0 - side) / 2.0, w: side, h: side };
            painter.glyph(canvas, DRAWINGS[place].0, icon, seen, scale);
            let x = cell.x + (CELL - painter.measure(label, 12.0)) / 2.0;
            painter.text(canvas, label, (x, cell.y + 41.0), 12.0, (TEXT, seen), scale);
        }

        let round = |canvas: &mut PixmapMut, inset: f32, color, seen: f32| {
            let r = self.place(SHOOT);
            let r = Rect { x: r.x + inset, y: r.y + inset, w: r.w - inset * 2.0, h: r.h - inset * 2.0 };
            render::fill(canvas, r, r.w / 2.0, render::rgba(color, seen), scale);
        };
        round(canvas, 1.0, WHITE, 1.0);
        round(canvas, 4.0, INK, 1.0);
        let inside = render::mix(WHITE, RECORD, film);
        round(canvas, 6.0 + 4.0 * self.press[SHOOT].value, inside, 0.86 + 0.14 * self.hover[SHOOT].value);

        let voice = self.voice.value.clamp(0.0, 1.0);
        let there = clear(1.0 - film);
        for (index, lit) in [(SOUND, there * (0.08 + 0.2 * voice)), (CLOSE, 0.08)] {
            let cell = self.place(index);
            render::fill(canvas, cell, cell.w / 2.0, render::rgba(WHITE, lit), scale);
        }
        icon(canvas, DRAWINGS[6].0, SOUND, 18.0, there * clear(1.0 - voice));
        icon(canvas, DRAWINGS[7].0, SOUND, 18.0, there * clear(voice));
        icon(canvas, DRAWINGS[3].0, CLOSE, 16.0, 1.0);
        let solid = if below.is_some() { painter.tint } else { 1.0 };
        Flip::new(self.panel(), Hinge::Bottom, pose).paint_over(canvas, 20.0, solid, below, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(bar: &mut Bar) {
        for spring in bar.springs() {
            spring.step(1.0 / 60.0);
        }
    }

    fn settle(bar: &mut Bar) {
        for _ in 0..300 {
            tick(bar);
        }
        assert!(bar.at_rest());
    }

    #[test]
    fn every_button_answers_inside_the_panel() {
        for film in [false, true] {
            let mut bar = Bar::default();
            bar.film(film);
            settle(&mut bar);
            let panel = bar.panel();
            assert!((panel.x + panel.w / 2.0 - WIDTH / 2.0).abs() < 0.1 && panel.x >= 0.0);
            for (index, button) in BUTTONS.into_iter().enumerate() {
                let r = bar.place(index);
                let there = film || button != Button::Sound;
                let hit = bar.hit(r.x + r.w / 2.0, r.y + r.h / 2.0);
                assert_eq!(hit.filter(|_| there), Some(button).filter(|_| there));
                assert!(r.x + r.w <= panel.x + panel.w - PAD + 0.1 && bar.covers(r.x, r.y));
                for other in (0..index).filter(|_| there) {
                    let o = bar.place(other);
                    assert!(o.x + o.w <= r.x + 0.1, "{other} {index}");
                }
            }
            assert_eq!(bar.hit(1.0, 1.0), None);
        }
    }

    #[test]
    fn filming_slides_in_and_keeps_the_choices() {
        let mut bar = Bar::default();
        bar.choose(Mode::Screen);
        bar.film(true);
        tick(&mut bar);
        assert!(bar.filming() && bar.kind.value > 0.0 && bar.kind.value < 1.0);
        assert!(!bar.sound());
        bar.toggle_sound();
        settle(&mut bar);
        assert!(bar.sound() && bar.mode() == Mode::Screen);
        bar.film(false);
        settle(&mut bar);
        assert!(!bar.filming() && bar.kind.value == 0.0);
    }

    #[test]
    fn the_mark_glides_to_the_chosen_mode() {
        let mut bar = Bar::default();
        bar.choose(Mode::Window);
        assert_eq!(bar.mode(), Mode::Window);
        tick(&mut bar);
        assert!(bar.slide.value > 0.0 && bar.slide.value < 2.0 && !bar.at_rest());
        for _ in 0..200 {
            tick(&mut bar);
        }
        assert!(bar.slide.value == 2.0 && bar.at_rest());
    }

    #[test]
    fn the_light_never_stays_where_no_button_is_left() {
        let mut bar = Bar::default();
        let r = bar.place(1);
        let at = (r.x + r.w - 14.0, r.y + 20.0);
        bar.point(Some(at), None);
        assert_eq!(bar.over(), Some(Button::Film(true)));
        bar.film(true);
        for _ in 0..300 {
            tick(&mut bar);
            bar.step(1.0 / 60.0, true);
        }
        assert_eq!((bar.over(), bar.hit(at.0, at.1)), (None, None));
        assert!(bar.at_rest() && bar.hover.iter().all(|hover| hover.value == 0.0));
    }

    #[test]
    fn all_drawings_can_be_read() {
        for (name, svg) in DRAWINGS {
            let drawn = crate::icons::drawn(svg, 48).unwrap_or_else(|| panic!("{name}"));
            assert!(drawn.data().iter().any(|byte| *byte > 0), "{name}");
        }
    }
}
