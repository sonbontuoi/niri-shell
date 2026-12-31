use super::{Deed, Flap, Frame, ICON, MARGIN, PAD, REFRESH, dots};
use crate::{
    anim::{Spring, clear},
    bar::Piece,
    glass::Row,
    glide::Glide,
    limits::{Account, Provider, Report, blocks},
    render::{self, Painter, TEXT, WHITE, rgba},
    sheet::Sheet,
    status::Facts,
    view::Rect,
};
use niri_shell_tongue::say;
use tiny_skia::PixmapMut;

const WIDTH: f32 = 424.0;
const TALLEST: f32 = 720.0;
const HEAD: f32 = 52.0;
const MAKER: f32 = 26.0;
const NAME: f32 = 24.0;
const LINE: f32 = 19.0;
const BELOW: f32 = 12.0;
const RING: f32 = 46.0;
const TEXT_X: f32 = RING + 16.0;
const LABEL_W: f32 = 80.0;
const PERCENT_W: f32 = 38.0;
const RESETS_W: f32 = 98.0;

#[derive(Debug)]
struct Entry {
    report: Report,
    ring: Spring,
    meters: Vec<Spring>,
}

impl Entry {
    fn height(&self) -> f32 {
        NAME + LINE * self.report.windows.len().max(1) as f32 + BELOW
    }

    fn follow(&mut self) {
        self.ring.to(f32::from(self.report.percent().unwrap_or(0)) / 100.0);
        self.meters.resize_with(self.report.windows.len(), || Spring::new(0.0, 7.0));
        for (meter, window) in self.meters.iter_mut().zip(&self.report.windows) {
            meter.to(f32::from(window.percent) / 100.0);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Line {
    Maker(Provider),
    Account(usize),
}

#[derive(Debug)]
pub struct LimitsFlap {
    frame: Frame,
    rows: Vec<Entry>,
    asking: Option<Account>,
    note: String,
    busy: Spring,
    glide: Glide,
    hop: f32,
    motion: bool,
}

impl LimitsFlap {
    pub fn new(reports: &[Report], asking: Option<&Account>, note: &str, motion: bool) -> Self {
        let mut flap = Self {
            frame: Frame::new(WIDTH, 0.0, motion),
            rows: Vec::new(),
            asking: None,
            note: String::new(),
            busy: Spring::new(f32::from(asking.is_some()), 16.0),
            glide: Glide::default(),
            hop: 0.0,
            motion,
        };
        flap.set(reports, asking, note);
        flap.frame = Frame::new(WIDTH, flap.height(), motion);
        flap
    }

    pub fn set(&mut self, reports: &[Report], asking: Option<&Account>, note: &str) {
        let mut old = std::mem::take(&mut self.rows);
        for (_, block) in blocks(reports) {
            for report in block {
                let known = old.iter().position(|row| row.report.account == report.account);
                let mut row = known.map(|place| old.swap_remove(place)).unwrap_or_else(|| Entry {
                    report: report.clone(),
                    ring: Spring::new(0.0, 7.0),
                    meters: Vec::new(),
                });
                row.report = report.clone();
                row.follow();
                self.rows.push(row);
            }
        }
        self.asking = asking.cloned();
        note.clone_into(&mut self.note);
        self.busy.to(f32::from(asking.is_some()));
        self.frame.set_height(self.height());
    }

    fn height(&self) -> f32 {
        let last = self.lines().last().map_or(MARGIN + HEAD, |(_, rect)| rect.y + rect.h);
        last - MARGIN + 6.0
    }

    fn lines(&self) -> Vec<(Line, Rect)> {
        let (x, w) = (MARGIN + PAD, WIDTH - PAD * 2.0);
        let mut y = MARGIN + HEAD;
        let mut maker = None;
        let mut lines = Vec::new();
        for (index, row) in self.rows.iter().enumerate() {
            let provider = row.report.account.provider;
            if maker != Some(provider) {
                maker = Some(provider);
                lines.push((Line::Maker(provider), Rect { x, y, w, h: MAKER }));
                y += MAKER;
            }
            lines.push((Line::Account(index), Rect { x, y, w, h: row.height() }));
            y += row.height();
        }
        lines
    }

    fn arrow(&self) -> Rect {
        Rect { x: MARGIN + WIDTH - PAD - 24.0, y: MARGIN + 14.0, w: 28.0, h: 28.0 }
    }

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        let rows = self.rows.iter_mut().flat_map(|row| std::iter::once(&mut row.ring).chain(&mut row.meters));
        std::iter::once(&mut self.busy).chain(rows)
    }

    fn paint_head(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        let (x, y) = (MARGIN + PAD, MARGIN + 34.0);
        painter.text(canvas, "AI usage", (x, y), 16.0, (TEXT, 1.0), scale);
        let back = self.arrow();
        let busy = self.busy.value.clamp(0.0, 1.0);
        let calm = clear(busy);
        let note = x + painter.measure("AI usage", 16.0) + 12.0;
        painter.text(canvas, &self.note, (note, y), 11.5, (TEXT, 0.5 * calm), scale);
        let icon = Rect { x: back.x + 6.0, y: back.y + 6.0, w: ICON, h: ICON };
        painter.glyph(canvas, REFRESH, icon, calm * 0.9, scale);
        dots(canvas, (back.x + 14.0, back.y + 14.0), self.hop, rgba(WHITE, 0.85 * clear(1.0 - busy)), scale);
    }

    fn paint_row(&self, painter: &Painter, canvas: &mut PixmapMut, row: &Entry, place: Rect, scale: f32) {
        let report = &row.report;
        let seen = if report.is_old() { 0.6 } else { 1.0 };
        let share = row.ring.value.clamp(0.0, 1.0);
        let color = render::heat(report.account.provider.color(), share);
        let middle = (place.x + RING / 2.0, place.y + RING / 2.0 + 2.0);
        let radius = RING / 2.0 - 3.0;
        render::arc(canvas, middle, radius, 4.0, 1.0, rgba(WHITE, 0.12 * seen), scale);
        render::arc(canvas, middle, radius, 4.0, share, rgba(color, seen), scale);
        let number = report.percent().map_or_else(|| "–".to_owned(), |_| format!("{:.0}", share * 100.0));
        let at = (middle.0 - painter.measure(&number, 13.0) / 2.0, middle.1 + 4.6);
        painter.text(canvas, &number, at, 13.0, (TEXT, seen), scale);

        let x = place.x + TEXT_X;
        painter.text(canvas, report.account.shown(), (x, place.y + 15.0), 13.5, (TEXT, seen), scale);
        let right = place.x + place.w;
        let first = place.y + NAME + 11.0;
        if report.windows.is_empty() {
            let waiting = if self.asking.is_some() { say!("Checking") } else { say!("Not checked yet") };
            let text = render::shortened(painter, report.trouble.as_deref().unwrap_or(waiting), 11.5, right - x);
            painter.text(canvas, &text, (x, first), 11.5, (TEXT, 0.6 * seen), scale);
        }
        for (line, (window, meter)) in report.windows.iter().zip(&row.meters).enumerate() {
            let baseline = first + LINE * line as f32;
            painter.text(canvas, &window.name, (x, baseline), 11.5, (TEXT, 0.65 * seen), scale);
            let track_x = x + LABEL_W;
            let percent_x = right - RESETS_W;
            let track = Rect { x: track_x, y: baseline - 6.5, w: percent_x - PERCENT_W - track_x, h: 5.0 };
            let share = meter.value.clamp(0.0, 1.0);
            render::fill(canvas, track, 2.5, rgba(WHITE, 0.13 * seen), scale);
            let color = render::heat(report.account.provider.color(), share);
            render::fill(
                canvas,
                Rect { w: (track.w * share).max(if share > 0.0 { 5.0 } else { 0.0 }), ..track },
                2.5,
                rgba(color, seen),
                scale,
            );
            let percent = format!("{:.0}%", share * 100.0);
            let percent_at = percent_x - 8.0 - painter.measure(&percent, 11.5);
            painter.text(canvas, &percent, (percent_at, baseline), 11.5, (TEXT, 0.9 * seen), scale);
            let resets = render::shortened(painter, &window.resets, 11.5, RESETS_W);
            let resets_at = right - painter.measure(&resets, 11.5);
            painter.text(canvas, &resets, (resets_at, baseline), 11.5, (TEXT, 0.5 * seen), scale);
        }
    }
}

impl Flap for LimitsFlap {
    fn piece(&self) -> Piece {
        Piece::Limits
    }

    fn is_closing(&self) -> bool {
        self.frame.is_closing()
    }

    fn tell(&mut self, facts: &Facts) {
        self.set(&facts.reports, facts.asking.as_ref(), &facts.note);
    }

    fn point(&mut self, at: Option<(f32, f32)>) -> Option<Deed> {
        let over = at.and_then(|(x, y)| {
            if self.arrow().has(x, y) {
                return self.asking.is_none().then(|| (self.arrow(), 14.0));
            }
            let mut lines = self.lines().into_iter().filter(|(line, _)| matches!(line, Line::Account(_)));
            let (_, r) = lines.find(|(_, rect)| rect.has(x, y))?;
            Some((Rect { x: r.x - 8.0, y: r.y - 5.0, w: r.w + 16.0, h: r.h - 1.0 }, 14.0))
        });
        self.glide.aim(over);
        None
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Deed> {
        (self.asking.is_none() && self.arrow().has(x, y)).then_some(Deed::AskLimits)
    }
}

impl Sheet for LimitsFlap {
    fn size(&self) -> (f32, f32) {
        (WIDTH + MARGIN * 2.0, TALLEST)
    }

    fn step(&mut self, dt: f32) -> bool {
        let motion = self.motion;
        let mut moving = self.frame.step(dt) | self.glide.step(dt, motion);
        for spring in self.springs() {
            if !motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        }
        let hopping = self.busy.value > 0.0 && motion;
        self.hop = if hopping { self.hop + dt } else { 0.0 };
        moving || hopping
    }

    fn at_rest(&self) -> bool {
        let rows = self.rows.iter().all(|row| row.ring.resting() && row.meters.iter().all(Spring::resting));
        self.frame.at_rest() && rows && self.glide.at_rest() && self.busy.resting() && self.busy.value == 0.0
    }

    fn close(&mut self) {
        self.frame.close();
    }

    fn reopen(&mut self) {
        self.frame.reopen();
    }

    fn is_gone(&self) -> bool {
        self.frame.is_gone()
    }

    fn seen(&self) -> f32 {
        self.frame.seen()
    }

    fn plates(&self) -> Option<Vec<Row>> {
        Some(self.frame.plates())
    }

    fn takes_touch(&self) -> bool {
        true
    }

    fn paint(&self, painter: &Painter, canvas: &mut PixmapMut, scale: f32) {
        self.glide.paint(canvas, (0.0, 0.0), 0.08, scale);
        self.paint_head(painter, canvas, scale);
        for (line, place) in self.lines() {
            match line {
                Line::Maker(provider) => {
                    let dot = Rect { x: place.x, y: place.y + 6.0, w: 7.0, h: 7.0 };
                    render::fill(canvas, dot, 3.5, rgba(provider.color(), 1.0), scale);
                    let at = (place.x + 14.0, place.y + 14.0);
                    painter.text(canvas, provider.name(), at, 12.0, (TEXT, 0.6), scale);
                }
                Line::Account(index) => self.paint_row(painter, canvas, &self.rows[index], place, scale),
            }
        }
        self.frame.paint(painter, canvas, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Window;

    fn report(name: &str, provider: Provider, windows: &[(&str, u8)]) -> Report {
        let mut report = Report::new(Account::named(name, provider));
        if !windows.is_empty() {
            let window =
                |(name, percent): &(&str, u8)| Window { name: (*name).into(), percent: *percent, resets: "6pm".into() };
            report.take(Ok(windows.iter().map(window).collect()));
        }
        report
    }

    fn reports() -> Vec<Report> {
        let mut broken = report("claude3", Provider::Claude, &[]);
        broken.take(Err("Please run /login".into()));
        let first = report("claude", Provider::Claude, &[("Session", 18), ("Week", 53), ("Week (Fable)", 22)]);
        vec![first, broken, report("codex", Provider::Codex, &[("Session", 0), ("Week", 18)])]
    }

    fn settled(mut flap: LimitsFlap) -> LimitsFlap {
        for _ in 0..200 {
            flap.step(1.0 / 60.0);
        }
        flap
    }

    #[test]
    fn every_account_has_its_place_under_its_maker() {
        let flap = settled(LimitsFlap::new(&reports(), None, "", true));
        let lines = flap.lines();
        let kinds: Vec<String> = lines
            .iter()
            .map(|(line, _)| match line {
                Line::Maker(provider) => provider.name().to_owned(),
                Line::Account(index) => flap.rows[*index].report.account.name.clone(),
            })
            .collect();
        assert_eq!(kinds, ["Claude", "claude", "claude3", "Codex", "codex"]);
        assert!(lines.windows(2).all(|pair| pair[0].1.y + pair[0].1.h <= pair[1].1.y));
        let panel = flap.frame.rect();
        assert!(
            lines
                .iter()
                .all(|(_, r)| r.x >= panel.x && r.x + r.w <= panel.x + panel.w && r.y + r.h <= panel.y + panel.h)
        );
    }

    #[test]
    fn new_numbers_glide_and_the_panel_grows() {
        let mut flap = settled(LimitsFlap::new(&reports(), None, "", true));
        let before = flap.frame.rect().h;
        assert!((flap.rows[0].meters[1].value - 0.53).abs() < 0.01);
        let mut fresh = reports();
        fresh[1] = report("claude3", Provider::Claude, &[("Session", 40), ("Week", 80)]);
        flap.set(&fresh, None, "");
        flap.step(1.0 / 60.0);
        assert!(flap.rows[1].meters[1].value < 0.4 && flap.frame.rect().h < before + 19.0);
        let flap = settled(flap);
        assert!((flap.rows[1].meters[1].value - 0.8).abs() < 0.01 && (flap.frame.rect().h - before - LINE).abs() < 0.5);
    }

    #[test]
    fn the_dots_hop_only_while_asking() {
        let mut flap = settled(LimitsFlap::new(&reports(), Some(&Account::named("codex", Provider::Codex)), "", true));
        assert!(flap.step(1.0 / 60.0));
        flap.set(&reports(), None, "Updated 01:41");
        let mut flap = settled(flap);
        assert!(!flap.step(1.0 / 60.0) && flap.at_rest());
    }

    #[test]
    fn the_arrow_asks_again() {
        let mut flap = settled(LimitsFlap::new(&reports(), None, "", true));
        let arrow = flap.arrow();
        assert_eq!(flap.click(arrow.x + 4.0, arrow.y + 4.0), Some(Deed::AskLimits));
        assert_eq!(flap.click(60.0, 120.0), None);
        flap.set(&reports(), Some(&Account::named("claude", Provider::Claude)), "");
        assert_eq!(flap.click(arrow.x + 4.0, arrow.y + 4.0), None);
    }
}
