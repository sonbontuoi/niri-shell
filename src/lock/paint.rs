use super::{
    Door, Form, Prompt, User,
    corner::{AREA, Corner},
};
use crate::{
    anim::Fade,
    canvas,
    flip::{Flip, Hinge},
    icons,
    render::{self, ACCENT, BLUE, Painter, TEXT, WHITE, fill, pane, rgba},
    view::Rect,
};
use niri_shell_tongue::say;
use tiny_skia::PixmapMut;

const W: f32 = 440.0;
const CENTER: f32 = W / 2.0;
const ASK_HEIGHT: f32 = 434.0;
const LOCK_HEIGHT: f32 = 262.0;
const LOGIN_HEIGHT: f32 = 322.0;
const CLOCK: (f32, f32) = (490.0, 184.0);
const CLOCK_GAP: f32 = 20.0;
const SNUG: f32 = 0.72;
const EDGE: f32 = 24.0;
const ROW: f32 = 42.0;
const PILL: f32 = 180.0;
const WRONG: [u8; 3] = [255, 164, 164];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Button {
    Eye,
    Submit,
    Cancel,
    Suspend,
    Restart,
    PowerOff,
    Session,
    Before,
    After,
}

impl Button {
    pub const COUNT: usize = Self::After as usize + 1;

    pub fn asks_twice(self) -> bool {
        matches!(self, Self::Suspend | Self::Restart | Self::PowerOff)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    Lock,
    Ask,
    Login { people: bool, sessions: bool },
}

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub panel: Rect,
    pub clock: Rect,
    pub corner: Rect,
    pub zoom: f32,
    shape: Shape,
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

fn circle(x: f32, y: f32, diameter: f32) -> Rect {
    rect(x - diameter / 2.0, y - diameter / 2.0, diameter, diameter)
}

impl Layout {
    pub fn new(w: f32, h: f32, shape: Shape) -> Self {
        let (block, below, most) = match shape {
            Shape::Ask => ((W, 0.0), ASK_HEIGHT, 1.0),
            Shape::Login { sessions: true, .. } => (CLOCK, LOGIN_HEIGHT, SNUG),
            _ => (CLOCK, LOCK_HEIGHT, SNUG),
        };
        let above = if block.1 > 0.0 { block.1 + CLOCK_GAP } else { 0.0 };
        let fit = (w / (AREA.0 + 2.0 * EDGE)).min(1.0);
        let spare = if above > 0.0 { 2.0 * (AREA.1 + EDGE) * fit } else { EDGE };
        let zoom = (w / (block.0 + 20.0)).min((h - spare) / (above + below)).min(most);
        let top = (h - (above + below) * zoom) / 2.0;
        let place = |(width, height): (f32, f32), y: f32| {
            let width = (width * zoom).round();
            rect(((w - width) / 2.0).round(), y.round(), width, (height * zoom).round())
        };
        let (width, height) = ((AREA.0 * fit).round(), (AREA.1 * fit).round());
        let edge = EDGE * fit;
        Self {
            panel: place((W, below), top + above * zoom),
            clock: place(CLOCK, top),
            corner: rect((w - edge - width).round(), (h - edge - height).round(), width, height),
            zoom,
            shape,
        }
    }

    fn ask(self) -> bool {
        self.shape == Shape::Ask
    }

    fn field(self) -> Rect {
        if self.ask() { rect(32.0, 260.0, W - 64.0, 52.0) } else { rect(44.0, 166.0, W - 88.0, 54.0) }
    }

    fn round(self) -> f32 {
        if self.ask() { 12.0 } else { 14.0 }
    }

    pub fn buttons(self) -> Vec<(Button, Rect)> {
        let input = self.field();
        let eye =
            |from_right: f32| (Button::Eye, circle(input.x + input.w - from_right, input.y + input.h / 2.0, 40.0));
        let go = (Button::Submit, circle(input.x + input.w - 27.0, input.y + 27.0, 42.0));
        match self.shape {
            Shape::Ask => vec![
                eye(27.0),
                (Button::Submit, rect(222.0, 358.0, 186.0, 46.0)),
                (Button::Cancel, rect(32.0, 358.0, 178.0, 46.0)),
            ],
            Shape::Lock => vec![eye(72.0), go],
            Shape::Login { people, sessions } => {
                let mut all = vec![eye(72.0), go];
                if sessions {
                    all.push((Button::Session, rect(CENTER - PILL / 2.0, 268.0, PILL, ROW)));
                }
                if people {
                    all.push((Button::Before, circle(CENTER - 104.0, 56.0, ROW)));
                    all.push((Button::After, circle(CENTER + 104.0, 56.0, ROW)));
                }
                all
            }
        }
    }

    fn needs_text(self, button: Button) -> bool {
        button == Button::Eye || (button == Button::Submit && !self.ask())
    }

    pub fn hit(self, x: f32, y: f32, typed: bool) -> Option<Button> {
        self.buttons()
            .into_iter()
            .filter(|(button, _)| typed || !self.needs_text(*button))
            .find(|(_, r)| r.has((x - self.panel.x) / self.zoom, (y - self.panel.y) / self.zoom))
            .map(|(b, _)| b)
    }
}

pub(super) struct Art {
    font: Painter,
    bold: Painter,
    pub door: Door,
    pub prompt: Option<Prompt>,
    lines: Vec<String>,
    solid: f32,
}

const CLEAREST: f32 = 0.5;

impl Art {
    pub fn new(door: Door, prompt: Option<Prompt>, solid: f32) -> Self {
        let mut font = Painter { font: canvas::font("sans-serif"), ..Painter::default() };
        let bold = Painter {
            font: canvas::font("sans-serif:style=Bold").or_else(|| canvas::font("sans-serif")),
            ..Painter::default()
        };
        for (name, path) in [
            ("show", "M2 12Q12 -3 22 12Q12 27 2 12Z M15 12a3 3 0 1 1 -6 0a3 3 0 1 1 6 0"),
            ("hide", "M3 3L21 21 M2 12Q4 9 6 8 M10 5Q17 4 22 12L19 16 M3 13Q9 21 16 18 M10 10Q8 16 14 14"),
            ("arrow", "M4 12H20 M13 5L20 12L13 19"),
            ("moon", "M20 15A9 9 0 0 1 8 3A9.5 9.5 0 1 0 20 15Z"),
            ("restart", "M20 12A8 8 0 1 1 17.2 5.9 M18 2V6.6H13.4"),
            ("power", "M12 3V11 M7.4 6.2A8 8 0 1 0 16.6 6.2"),
            ("choose", "M8 9.5L12 5.5L16 9.5 M8 14.5L12 18.5L16 14.5"),
            ("before", "M15 5L8 12L15 19"),
            ("after", "M9 5L16 12L9 19"),
            ("shield", "M12 2L21 6V11Q20 18 12 22Q4 18 3 11V6Z M8 12L11 15L16 9"),
        ] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><path d="{path}" stroke="white" stroke-width="2" stroke-linejoin="round" stroke-linecap="round" fill="none"/></svg>"#
            );
            if let Some(glyph) = icons::drawn(svg.as_bytes(), 48) {
                font.glyphs.insert((name, 48), glyph);
            }
        }
        let mut lines = Vec::new();
        if let Some(prompt) = &prompt {
            let mut line = String::new();
            for word in prompt.message.split_whitespace() {
                if !line.is_empty() && font.measure(&line, 16.0) + font.measure(word, 16.0) > 359.0 {
                    lines.push(render::shortened(&font, &line, 16.0, 366.0));
                    line.clear();
                    if lines.len() == 3 {
                        lines[2] = render::shortened(&font, &format!("{}…", lines[2]), 16.0, 366.0);
                        break;
                    }
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.extend(word.chars().take(128));
            }
            if !line.is_empty() {
                lines.push(render::shortened(&font, &line, 16.0, 366.0));
            }
        }
        Self { font, bold, door, prompt, lines, solid: solid.clamp(CLEAREST, 1.0) }
    }

    pub fn shape(&self) -> Shape {
        match &self.prompt {
            Some(_) => Shape::Ask,
            None if self.door.sessions.is_empty() => Shape::Lock,
            None => Shape::Login { people: self.door.many_people(), sessions: self.door.many_sessions() },
        }
    }

    fn portrait(&self, canvas: &mut PixmapMut, user: &User, avatar: Rect, seen: f32, scale: f32) {
        if let Some(image) = &user.face {
            render::picture(canvas, image, avatar, avatar.w / 2.0, seen, scale);
        } else {
            pane(canvas, avatar, avatar.w / 2.0, ([61, 108, 159], 0.95 * seen), 1.0, scale);
            let initial = user.name.chars().next().unwrap_or('?').to_uppercase().to_string();
            let size = avatar.w * 0.45;
            let x = CENTER - self.bold.measure(&initial, size) / 2.0;
            self.bold.text(canvas, &initial, (x, avatar.y + avatar.h * 0.66), size, (WHITE, seen), scale);
        }
        let name = render::shortened(&self.bold, &user.name, 22.0, 372.0);
        let at = (CENTER - self.bold.measure(&name, 22.0) / 2.0, avatar.y + avatar.h + 34.0);
        self.bold.text(canvas, &name, at, 22.0, (WHITE, seen), scale);
    }

    pub fn clock(&self, canvas: &mut PixmapMut, labels: &(String, String), seen: f32, scale: f32) {
        for (font, text, size, y) in [(&self.bold, &labels.0, 106.0, 113.0), (&self.font, &labels.1, 24.0, 160.0)] {
            let x = (CLOCK.0 - font.measure(text, size)) / 2.0;
            font.text(canvas, text, (x, y + 2.0), size, ([0; 3], 0.18 * seen), scale);
            font.text(canvas, text, (x, y), size, (WHITE, seen), scale);
        }
    }

    pub fn measure(&self, text: &str, size: f32) -> f32 {
        self.font.measure(text, size)
    }

    pub fn corner(&self, canvas: &mut PixmapMut, corner: &Corner, form: &Form, scale: f32) {
        corner.paint(canvas, &self.font, &form.hover, scale);
    }

    pub fn panel(&self, canvas: &mut PixmapMut, layout: Layout, form: &Form, scale: f32, active: bool) {
        let ask = layout.ask();
        let avatar = if ask { circle(CENTER, 63.0, 74.0) } else { circle(CENTER, 56.0, 100.0) };
        for (person, seen) in shown(&self.door.person) {
            self.portrait(canvas, &self.door.people[person], avatar, seen, scale);
        }
        if let Some(prompt) = &self.prompt {
            let start = 184.0 - self.lines.len() as f32 * 10.5 + 11.0;
            for (i, line) in self.lines.iter().enumerate() {
                self.font.text(
                    canvas,
                    line,
                    (CENTER - self.font.measure(line, 16.0) / 2.0, start + i as f32 * 21.0),
                    16.0,
                    (TEXT, 1.0),
                    scale,
                );
            }
            let app =
                render::shortened(&self.font, &prompt.application.chars().take(128).collect::<String>(), 14.0, 324.0);
            let x = CENTER - self.font.measure(&app, 14.0) / 2.0 + 11.0;
            self.font.tinted(canvas, "shield", circle(x - 14.0, 232.0, 17.0), (ACCENT, 1.0), scale);
            self.font.text(canvas, &app, (x, 237.0), 14.0, (ACCENT, 1.0), scale);
        }
        self.input(canvas, layout, form, scale, active);
        for (button, mut at) in layout.buttons() {
            let over = form.hover[button as usize].value;
            let mut seen = 1.0;
            if layout.needs_text(button) {
                at.x += form.shake();
                seen -= form.hint.value;
            }
            let (x, y) = (at.x + at.w / 2.0, at.y + at.h / 2.0);
            if button == Button::Eye {
                fill(canvas, at, layout.round() - 5.0, rgba(WHITE, 0.1 * over * seen), scale);
                self.font.glyph(canvas, "show", circle(x, y, 20.0), 0.85 * seen * (1.0 - form.visible.value), scale);
                self.font.glyph(canvas, "hide", circle(x, y, 20.0), 0.85 * seen * form.visible.value, scale);
                continue;
            }
            let round = match button {
                Button::Submit if !ask => layout.round() - 6.0,
                Button::Submit | Button::Cancel => layout.round(),
                _ => at.h / 2.0,
            };
            let shade = match button {
                Button::Submit => (render::mix(BLUE, [59, 144, 244], over), 0.95 - 0.45 * form.waiting.value),
                Button::Cancel => (WHITE, 0.10 + 0.10 * over),
                _ => ([24, 30, 44], 0.48 + 0.32 * over),
            };
            pane(canvas, at, round, shade, seen, scale);
            let icon = match button {
                Button::Submit if !ask => Some(("arrow", 21.0)),
                Button::Before => Some(("before", 20.0)),
                Button::After => Some(("after", 20.0)),
                _ => None,
            };
            if let Some((icon, size)) = icon {
                self.font.glyph(canvas, icon, circle(x, y, size), 0.95 * seen, scale);
                continue;
            }
            if button == Button::Session {
                self.font.glyph(canvas, "choose", circle(at.x + at.w - 22.0, y, 17.0), 0.8, scale);
                for (session, seen) in shown(&self.door.session) {
                    let name = render::shortened(&self.bold, &self.door.sessions[session], 18.0, PILL - 58.0);
                    self.bold.text(canvas, &name, (at.x + 20.0, y + 6.0), 18.0, (WHITE, seen), scale);
                }
                continue;
            }
            let label = if button == Button::Submit { say!("Authenticate") } else { say!("Cancel") };
            self.bold.text(
                canvas,
                label,
                (x - self.bold.measure(label, 15.0) / 2.0, y + 5.0),
                15.0,
                (WHITE, 1.0),
                scale,
            );
        }
        if ask {
            let whole = rect(0.0, 0.0, W, ASK_HEIGHT);
            Flip::new(whole, Hinge::Top, form.swing.pose()).paint(canvas, 32.0, self.solid, scale);
        }
    }

    fn input(&self, canvas: &mut PixmapMut, layout: Layout, form: &Form, scale: f32, active: bool) {
        let mut field = layout.field();
        field.x += form.shake();
        let y = field.y + field.h / 2.0;
        let x = field.x + 20.0;
        let (size, note) = if layout.ask() { (17.0, 14.0) } else { (19.0, 17.0) };
        let room = field.w - if layout.ask() { 78.0 } else { 120.0 };
        pane(canvas, field, layout.round(), ([10, 15, 26], if layout.ask() { 0.65 } else { 0.42 }), 1.0, scale);
        if !layout.ask() {
            render::glass(canvas, field, layout.round(), 0.44, scale);
        }
        let ring = rgba(render::mix(ACCENT, WRONG, form.error.value), 0.9 * form.ring.value);
        render::outline(canvas, field, layout.round(), 1.8, ring, scale);
        self.font.text(canvas, say!("Password"), (x + 6.0, y + 6.0), size, (TEXT, 0.8 * form.hint.value), scale);
        let limit = (room / 12.0) as usize;
        for (index, dot) in form.dots.iter().skip(form.dots.len().saturating_sub(limit)).enumerate() {
            let center = x + 4.0 + index as f32 * 12.0;
            fill(
                canvas,
                circle(center, y, 8.0 * dot.value),
                4.0,
                rgba(WHITE, dot.value * (1.0 - form.visible.value)),
                scale,
            );
        }
        let mut end = form.caret.place().min(limit as f32) * 12.0;
        if active && form.visible.value > 0.0 {
            let mut text = form.secret.text();
            while self.font.measure(text, size) > room {
                text = &text[text.chars().next().unwrap().len_utf8()..];
            }
            self.font.text(canvas, text, (x, y + 6.0), size, (WHITE, form.visible.value), scale);
            end += (self.font.measure(text, size) - end) * form.visible.value;
        }
        fill(canvas, rect(x + end, y - 11.0, 2.0, 22.0), 1.0, rgba(WHITE, 0.95 * form.caret.seen()), scale);
        for i in -1..=1 {
            let bounce = if form.motion { (form.phase - i as f32 * 0.9).sin() * 4.0 } else { 0.0 };
            fill(
                canvas,
                circle(CENTER + i as f32 * 14.0, y - bounce, 8.0),
                4.0,
                rgba(ACCENT, form.waiting.value),
                scale,
            );
        }
        let reason = render::shortened(&self.font, &form.reason, note, W - 24.0);
        for (label, color, alpha) in [
            (reason.as_str(), WRONG, form.error.value),
            (say!("Caps Lock is on"), [255, 211, 127], form.caps.value * (1.0 - form.error.value)),
        ] {
            self.font.text(
                canvas,
                label,
                (CENTER - self.font.measure(label, note) / 2.0, field.y + field.h + 27.0),
                note,
                (color, alpha),
                scale,
            );
        }
    }
}

fn shown(choice: &Fade<usize>) -> impl Iterator<Item = (usize, f32)> {
    let amount = choice.amount();
    let (old, new) = ((1.0 - 2.0 * amount).max(0.0), (2.0 * amount - 1.0).max(0.0));
    choice.before.map(|before| (before, old)).into_iter().chain([(choice.now, new)])
}

pub(super) fn fade(canvas: &mut PixmapMut, seen: f32) {
    let amount = (seen.clamp(0.0, 1.0) * 256.0) as u16;
    if amount < 256 {
        for part in canvas.data_mut() {
            *part = ((u16::from(*part) * amount) >> 8) as u8;
        }
    }
}
