pub mod sheet;

use std::{
    io::{self, Write},
    process::{Command, Stdio},
};
use tiny_skia::{Pixmap, PremultipliedColorU8};

pub const LINK_ICON: &str = "insert-link-symbolic";
pub const EMPTY_ICON: &str = "edit-paste-symbolic";
const WIDEST: u32 = 8192;

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Text,
    Link,
    Color([u8; 3]),
    Picture { w: u32, h: u32, note: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub id: String,
    pub words: String,
    pub kind: Kind,
}

fn color(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#').filter(|digits| digits.chars().all(|c| c.is_ascii_hexdigit()))?;
    let long: String = match digits.len() {
        3 => digits.chars().flat_map(|c| [c, c]).collect(),
        6 => digits.to_owned(),
        _ => return None,
    };
    let part = |place: usize| u8::from_str_radix(&long[place..place + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

fn picture(text: &str) -> Option<Kind> {
    let inside = text.strip_prefix("[[ binary data ")?.strip_suffix(" ]]")?;
    let (note, size) = inside.rsplit_once(' ')?;
    let (w, h) = size.split_once('x')?;
    let (size, format) = note.rsplit_once(' ')?;
    let note = format!("{}, {size}", format.to_uppercase());
    Some(Kind::Picture { w: w.parse().ok()?, h: h.parse().ok()?, note })
}

fn is_link(text: &str) -> bool {
    let rest = ["https://", "http://"].iter().find_map(|start| text.strip_prefix(start));
    rest.is_some_and(|rest| !rest.is_empty() && !rest.contains(char::is_whitespace))
}

pub fn parse(list: &str) -> Vec<Clip> {
    let clip = |line: &str| {
        let (id, words) = line.split_once('\t')?;
        let words = words.trim();
        let kind = picture(words).or_else(|| color(words).map(Kind::Color)).unwrap_or(if is_link(words) {
            Kind::Link
        } else {
            Kind::Text
        });
        id.parse::<u64>().ok()?;
        Some(Clip { id: id.to_owned(), words: words.to_owned(), kind })
    };
    list.lines().filter_map(clip).collect()
}

pub fn list() -> Vec<Clip> {
    let output = Command::new("cliphist").args(["-preview-width", "300", "list"]).stderr(Stdio::null()).output();
    output.map(|output| parse(&String::from_utf8_lossy(&output.stdout))).unwrap_or_default()
}

fn told(what: &str, id: &str, out: Stdio) -> io::Result<std::process::Child> {
    let mut child =
        Command::new("cliphist").arg(what).stdin(Stdio::piped()).stdout(out).stderr(Stdio::null()).spawn()?;
    if let Some(mut line) = child.stdin.take() {
        write!(line, "{id}\t")?;
    }
    Ok(child)
}

pub fn copy(id: &str) -> io::Result<()> {
    let mut source = told("decode", id, Stdio::piped())?;
    let Some(content) = source.stdout.take() else { return Ok(()) };
    let mut copying = Command::new("wl-copy");
    copying.stdin(content).stdout(Stdio::null()).stderr(Stdio::null()).status()?;
    source.wait().map(drop)
}

pub fn forget(id: &str) -> io::Result<()> {
    told("delete", id, Stdio::null())?.wait().map(drop)
}

pub fn forget_all() -> io::Result<()> {
    Command::new("cliphist").arg("wipe").stdin(Stdio::null()).stdout(Stdio::null()).status().map(drop)
}

pub fn look(id: &str, room: (u32, u32)) -> Option<Pixmap> {
    let content = told("decode", id, Stdio::piped()).ok()?.wait_with_output().ok()?.stdout;
    small(&content, room)
}

fn small(content: &[u8], (w, h): (u32, u32)) -> Option<Pixmap> {
    let reader = image::ImageReader::new(io::Cursor::new(content)).with_guessed_format().ok()?;
    let (wide, high) = reader.into_dimensions().ok()?;
    if wide.max(high) > WIDEST {
        return None;
    }
    let picture = image::load_from_memory(content).ok()?.thumbnail_exact(w.max(1), h.max(1)).into_rgba8();
    let mut out = Pixmap::new(picture.width(), picture.height())?;
    for (target, pixel) in out.pixels_mut().iter_mut().zip(picture.pixels()) {
        let [red, green, blue, seen] = pixel.0;
        let part = |value: u8| (u16::from(value) * u16::from(seen) / 255) as u8;
        *target = PremultipliedColorU8::from_rgba(part(red), part(green), part(blue), seen)?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_knows_text_links_colors_and_pictures_apart() {
        let list = "9\t#ff8800\n8\t[[ binary data 346 KiB png 640x480 ]]\n7\thttps://a.b/c?d=1\n6\thttps://a.b and more\n5\t [[ binary data ]] \nrubbish\nx\ty\n4\t#abc\n3\t#abcd";
        let clips = parse(list);
        let kinds: Vec<&Kind> = clips.iter().map(|clip| &clip.kind).collect();
        assert_eq!(kinds[0], &Kind::Color([255, 136, 0]));
        assert_eq!(kinds[1], &Kind::Picture { w: 640, h: 480, note: "PNG, 346 KiB".into() });
        assert_eq!(kinds[2..5], [&Kind::Link, &Kind::Text, &Kind::Text]);
        assert_eq!(kinds[5..], [&Kind::Color([170, 187, 204]), &Kind::Text]);
        assert_eq!(clips[4].words, "[[ binary data ]]");
        assert_eq!(clips.iter().map(|clip| clip.id.as_str()).collect::<String>(), "9876543");
    }

    #[test]
    fn pictures_are_made_small_and_rubbish_is_refused() {
        let mut content = io::Cursor::new(Vec::new());
        let picture = image::RgbaImage::from_pixel(64, 32, image::Rgba([200, 100, 0, 128]));
        picture.write_to(&mut content, image::ImageFormat::Png).unwrap();
        let out = small(content.get_ref(), (16, 8)).unwrap();
        assert_eq!((out.width(), out.height()), (16, 8));
        let pixel = out.pixels()[20];
        assert_eq!((pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()), (100, 50, 0, 128));
        assert!(small(b"rubbish", (16, 8)).is_none());
    }
}
