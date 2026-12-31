use niri_shell::{
    apps::App,
    clips::{self, sheet::Clips},
    flap::{calendar::CalendarFlap, control::ControlFlap, limits::LimitsFlap, tray::TrayFlap},
    flip, icons,
    launcher::{Icons, Launcher},
    limits::{Account, Provider, Report, Window},
    notify::{
        Note,
        bubble::{self, Bubble},
        card::Card,
    },
    osd::{self, Kind, Level, Osd},
    picker::Picker,
    project::Tile,
    render::Painter,
    sheet::Sheet,
    status::Facts,
    tray::{Menu, menu},
};
use std::{path::Path, sync::Arc, time::Instant};
use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

const STEP: f32 = 1.0 / 144.0;
const SHOWN: usize = 8;
const LONGEST: usize = 400;
const HALF: usize = 9;

struct Ground {
    clear: Pixmap,
    blurred: Pixmap,
}

struct Shot {
    picture: Pixmap,
    change: f32,
    jump: f32,
}

fn soften(from: &Pixmap, reach: i32) -> Pixmap {
    let (w, h) = (from.width() as i32, from.height() as i32);
    let mut now = from.clone();
    for across in [true, false, true, false] {
        let old = now.data().to_vec();
        for y in 0..h {
            for x in 0..w {
                for part in 0..3 {
                    let near = |d: i32| {
                        let (x, y) = if across { ((x + d).clamp(0, w - 1), y) } else { (x, (y + d).clamp(0, h - 1)) };
                        u32::from(old[((y * w + x) * 4 + part) as usize])
                    };
                    let sum: u32 = (-reach..=reach).step_by(3).map(near).sum();
                    let count = (-reach..=reach).step_by(3).count() as u32;
                    now.data_mut()[((y * w + x) * 4 + part) as usize] = (sum / count) as u8;
                }
            }
        }
    }
    now
}

fn ground(w: u32, h: u32) -> Ground {
    let mut clear = Pixmap::new(w, h).unwrap();
    for (place, pixel) in clear.data_mut().chunks_exact_mut(4).enumerate() {
        let (x, y) = ((place as u32 % w) as i32, (place as u32 / w) as i32);
        let stripe = (x + y) / 26 % 2 == 0;
        let near = (x as f32 / w as f32, y as f32 / h as f32);
        let base = if stripe { [250.0, 190.0, 235.0] } else { [44.0, 34.0, 78.0] };
        let color = [base[0] * (0.7 + 0.3 * near.0), base[1] * (0.7 + 0.3 * near.1), base[2]];
        pixel.copy_from_slice(&[color[0] as u8, color[1] as u8, color[2] as u8, 255]);
    }
    let blurred = soften(&clear, 24);
    Ground { clear, blurred }
}

fn difference(a: &Pixmap, b: &Pixmap) -> f32 {
    let sum: u64 = a.data().iter().zip(b.data()).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    sum as f32 / (a.width() * a.height()) as f32
}

fn compose(sheet: &dyn Sheet, painter: &Painter, ground: &Ground) -> Pixmap {
    let mut out = ground.clear.clone();
    let seen = if flip::fades() { sheet.seen() } else { 1.0 };
    let (w, h) = (out.width() as i32, out.height() as i32);
    for (x, y, wide, high) in sheet.plates().unwrap_or_default() {
        for line in y.max(0)..(y + high).min(h) {
            for place in x.max(0)..(x + wide).min(w) {
                let at = ((line * w + place) * 4) as usize;
                for part in at..at + 3 {
                    let (from, to) = (f32::from(ground.clear.data()[part]), f32::from(ground.blurred.data()[part]));
                    out.data_mut()[part] = (from + (to - from) * seen) as u8;
                }
            }
        }
    }
    let mut own = Pixmap::new(w as u32, h as u32).unwrap();
    sheet.paint(painter, &mut own.as_mut(), 1.0);
    let paint = PixmapPaint { opacity: seen, ..PixmapPaint::default() };
    out.draw_pixmap(0, 0, own.as_ref(), &paint, Transform::identity(), None);
    out
}

fn film(sheet: &mut dyn Sheet, painter: &Painter, ground: &Ground, from: &Pixmap, most: usize) -> Vec<Shot> {
    let mut shots: Vec<Shot> = Vec::new();
    let mut last = from.clone();
    loop {
        sheet.measure(painter, 1.0);
        let moving = sheet.step(STEP);
        let picture = if sheet.is_gone() { ground.clear.clone() } else { compose(sheet, painter, ground) };
        let (change, jump) = (difference(&picture, &ground.clear), difference(&picture, &last));
        last = picture.clone();
        shots.push(Shot { picture, change, jump });
        if !moving || shots.len() >= most {
            return shots;
        }
    }
}

fn save(name: &str, shots: &[Shot], to: &Path) {
    let (w, h) = (shots[0].picture.width(), shots[0].picture.height());
    let mut strip = Pixmap::new((w + 6) * SHOWN as u32, h).unwrap();
    strip.fill(Color::BLACK);
    for place in 0..SHOWN {
        let shot = &shots[place * (shots.len() - 1) / (SHOWN - 1)];
        let x = place as i32 * (w as i32 + 6);
        strip.draw_pixmap(x, 0, shot.picture.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    strip.save_png(to.join(format!("{name}.png"))).unwrap();
}

fn judge(name: &str, way: &str, shots: &[Shot], whole: f32) {
    let percent = |value: f32| (value / whole * 100.0).round() as i32;
    let end = shots[shots.len() - 1].change;
    let settled = shots.iter().rposition(|shot| (shot.change - end).abs() > whole * 0.02).map_or(1, |last| last + 2);
    let time = (settled as f32 * STEP * 1000.0).round() as i32;
    let worst = shots.iter().map(|shot| percent(shot.jump)).max().unwrap_or(0);
    let (first, last) = (percent(shots[0].jump), percent(shots[shots.len() - 1].jump));
    let brightest = shots.iter().map(|shot| percent(shot.change)).max().unwrap_or(0);
    let halves = shots.iter().step_by((shots.len() / 8).max(1)).map(|shot| percent(shot.change).to_string());
    let path = halves.collect::<Vec<_>>().join(" ");
    let good = first <= 12 && last <= 12 && worst <= 16 && brightest <= 112 && (120..=420).contains(&time);
    println!(
        "{} {name} {way}: {time} ms, khung đầu {first}%, khung cuối {last}%, nhảy nhiều nhất {worst}%, đậm nhất {brightest}%, đường đi {path}",
        if good { "ĐẠT" } else { "HỎNG" }
    );
}

fn sheets(painter: &Painter) -> Vec<(&'static str, Box<dyn Sheet>)> {
    let apps: Vec<App> = (0..40)
        .map(|n| App { id: n.to_string(), name: format!("Some app {n}"), shown: true, ..App::default() })
        .collect();
    let mut icon = Pixmap::new(56, 56).unwrap();
    icon.fill(Color::from_rgba8(90, 120, 200, 255));
    let icon = Arc::new(icon);
    let icons: Icons = apps.iter().map(|app| (app.id.clone(), icon.clone())).collect();
    let mut report = Report::new(Account { name: "claude".into(), provider: Provider::Claude, label: String::new() });
    report.take(Ok(vec![Window { name: "Week".into(), percent: 60, resets: "in 2 days".into() }]));
    let tile =
        |label: &str| Tile { label: label.into(), note: String::new(), glyph: "", names: Vec::new(), mirror: false };
    let mut facts = Facts::default();
    for (id, title) in ["Backup finished", "An, 1 new message", "Download complete"].into_iter().enumerate() {
        let body = "38 files copied to the other disk".into();
        facts.book.take(Note { id: id as u32, title: title.into(), body, ..Note::default() }, true);
    }
    let told = Note { title: "Backup finished".into(), body: "38 files copied".into(), ..Note::default() };
    let row = |label: &str| menu::Entry::Item { id: 1, label: label.into(), on: true, mark: None, inside: None };
    let entries = ["Open", "Mute", "Settings", "Quit"].map(row).to_vec();
    let copied: String = (0..20).map(|n| format!("{n}\tsome copied text number {n}\n")).collect();
    vec![
        ("am-luong", Box::new(Osd::new(Level { kind: Kind::Speaker, percent: 60, muted: false }.into(), true))),
        ("chinh-nhanh", Box::new(ControlFlap::new(&Facts::default(), "DP-1", true))),
        ("lich", Box::new(CalendarFlap::new(chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap(), &facts, true))),
        ("han-muc", Box::new(LimitsFlap::new(&[report], None, "", true))),
        ("bang-app", Box::new(Launcher::new(&apps, &icons, 900.0, true))),
        ("clipboard", Box::new(Clips::new(clips::parse(&copied), 900.0, true))),
        ("menu-khay", Box::new(TrayFlap::new(Menu { key: "a".into(), entries }, painter, true))),
        ("bong-bong", Box::new(Bubble::new(Card::new(&told, bubble::WIDTH - 24.0, painter), 0.0, true))),
        ("chieu", Box::new(Picker::new(vec![tile("Join"), tile("Mirror")], 0, true))),
    ]
}

fn time(name: &str, sheet: &mut dyn Sheet, painter: &Painter) {
    let (w, h) = sheet.size();
    let mut own = Pixmap::new(w as u32, h as u32).unwrap();
    for way in ["mo", "dong"] {
        let mut spent = Vec::new();
        loop {
            let start = Instant::now();
            sheet.measure(painter, 1.0);
            let moving = sheet.step(STEP);
            if !sheet.is_gone() {
                own.fill(Color::TRANSPARENT);
                sheet.paint(painter, &mut own.as_mut(), 1.0);
            }
            spent.push(start.elapsed().as_secs_f32() * 1000.0);
            if !moving || spent.len() >= LONGEST {
                break;
            }
        }
        let late = spent.iter().filter(|one| **one > STEP * 1000.0).count();
        let (worst, mean) = (spent.iter().copied().fold(0.0, f32::max), spent.iter().sum::<f32>() / spent.len() as f32);
        println!(
            "{name} {way}: {} khung, trung bình {mean:.2} ms, chậm nhất {worst:.2} ms, trễ nhịp {late}",
            spent.len()
        );
        sheet.close();
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (kind, to) = (args.next().unwrap(), args.next().unwrap());
    let only = args.next();
    flip::compositor_fades(kind != "cu");
    std::fs::create_dir_all(&to).unwrap();
    let font = std::process::Command::new("fc-match").args(["-f", "%{file}", "Noto Sans"]).output().unwrap();
    let font = std::fs::read(String::from_utf8(font.stdout).unwrap()).unwrap();
    let mut painter = Painter { font: ab_glyph::FontVec::try_from_vec(font).ok(), tint: 0.43, ..Painter::default() };
    for name in osd::ICONS {
        let glyph = icons::symbolic(&["/usr/share/icons".into()], "Adwaita", name, osd::ICON as u32);
        painter.glyphs.extend(glyph.map(|glyph| ((name, osd::ICON as u32), glyph)));
    }
    for (name, mut sheet) in
        sheets(&painter).into_iter().filter(|(name, _)| only.as_ref().is_none_or(|only| only == name))
    {
        if kind == "do" {
            time(name, &mut *sheet, &painter);
            continue;
        }
        let (w, h) = sheet.size();
        let ground = ground(w as u32, h as u32);
        let opening = film(&mut *sheet, &painter, &ground, &ground.clear, LONGEST);
        let whole = opening[opening.len() - 1].change;
        sheet.close();
        let shown = opening[opening.len() - 1].picture.clone();
        let mut half = film(&mut *sheet, &painter, &ground, &shown, HALF);
        sheet.reopen();
        let turned = half[half.len() - 1].picture.clone();
        half.extend(film(&mut *sheet, &painter, &ground, &turned, LONGEST));
        let closing = if sheet.is_gone() {
            std::mem::take(&mut half)
        } else {
            sheet.close();
            film(&mut *sheet, &painter, &ground, &shown, LONGEST)
        };
        for (way, shots) in [("mo", &opening), ("quay-dau", &half), ("dong", &closing)] {
            if shots.is_empty() {
                continue;
            }
            judge(name, way, shots, whole);
            save(&format!("{name}-{way}"), shots, Path::new(&to));
        }
    }
}
