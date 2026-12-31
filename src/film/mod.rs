mod process;

pub use process::run;

use crate::system::Words;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FASTEST: u32 = 60;
const SLOWER: u32 = 30;
const SMALLEST: (i32, i32) = (160, 64);
const LEAST: i32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub whole: (i32, i32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum What {
    Screen { output: String, part: Option<Part> },
    Window(u64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub what: What,
    pub sound: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum News {
    Started,
    Saved(PathBuf),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Card,
    Plain,
}

impl Part {
    pub fn cut((x, y, w, h): (f32, f32, f32, f32), whole: (i32, i32)) -> Option<Self> {
        let side = |from: f32, long: f32, whole: i32| {
            let start = (from.round() as i32).clamp(0, (whole - LEAST).max(0));
            let end = ((from + long).round() as i32).min(whole);
            (start, (end - start).max(LEAST) & !1)
        };
        let ((x, w), (y, h)) = (side(x, w, whole.0), side(y, h, whole.1));
        ((w, h) != (whole.0 & !1, whole.1 & !1)).then_some(Self { x, y, w, h, whole })
    }
}

fn part(request: &Request) -> Option<&Part> {
    if let What::Screen { part, .. } = &request.what { part.as_ref() } else { None }
}

fn ways(request: &Request) -> Vec<(Way, bool)> {
    let small = part(request).is_some_and(|part| part.w < SMALLEST.0 || part.h < SMALLEST.1);
    let mut ways = Vec::new();
    if !small {
        ways.push((Way::Card, request.sound));
    }
    ways.push((Way::Plain, request.sound));
    if request.sound {
        ways.push((Way::Plain, false));
    }
    ways
}

fn pipeline(node: u32, request: &Request, way: Way, path: &Path) -> Words {
    let mut line = format!("pipewiresrc path={node} do-timestamp=true keepalive-time=100 ! ");
    match way {
        Way::Card => {
            line += &format!("glupload ! glcolorconvert ! videorate drop-only=true max-rate={FASTEST} ! ");
            if let Some(Part { x, y, w, h, .. }) = part(request) {
                line += &format!("glvideomixerelement sink_0::xpos=-{x} sink_0::ypos=-{y} ! ");
                line += &format!("video/x-raw(memory:GLMemory),width={w},height={h},framerate={FASTEST}/1 ! ");
            }
            line += "queue ! nvh264enc preset=p4 rc-mode=vbr const-quality=23 ! ";
        }
        Way::Plain => {
            line += &format!("videoconvert ! videorate drop-only=true max-rate={SLOWER} ! ");
            if let Some(Part { x, y, w, h, whole }) = part(request) {
                let (right, bottom) = (whole.0 - x - w, whole.1 - y - h);
                line += &format!("videocrop left={x} top={y} right={right} bottom={bottom} ! ");
            }
            line += "queue ! x264enc speed-preset=veryfast pass=qual quantizer=22 ! ";
        }
    }
    line += "h264parse ! mux. ";
    if request.sound {
        line += "pulsesrc device=@DEFAULT_MONITOR@ do-timestamp=true ! queue ! audioconvert ! audioresample ! ";
        line += "avenc_aac bitrate=160000 ! mux. ";
    }
    line += "mp4mux name=mux fragment-duration=500 fragment-mode=first-moov-then-finalise ! filesink";
    let location = format!("location={}", path.display());
    line.split(' ').map(str::to_owned).chain([location]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: (i32, i32) = (1920, 1080);

    fn part(x: i32, y: i32, w: i32, h: i32) -> Part {
        Part { x, y, w, h, whole: WHOLE }
    }

    fn screen(part: Option<Part>, sound: bool) -> Request {
        Request { what: What::Screen { output: "DP-1".into(), part }, sound }
    }

    fn line(request: &Request, way: Way) -> String {
        pipeline(7, request, way, Path::new("/v/a b.mp4")).join(" ")
    }

    #[test]
    fn a_part_is_cut_to_even_sides_inside_its_screen() {
        assert_eq!(Part::cut((10.4, 20.6, 301.0, 99.0), WHOLE), Some(part(10, 21, 300, 98)));
        assert_eq!(Part::cut((-50.0, 1000.0, 200.0, 200.0), WHOLE), Some(part(0, 1000, 150, 80)));
        assert_eq!(Part::cut((0.0, 0.0, 1920.0, 1080.0), WHOLE), None);
        assert_eq!(Part::cut((5.0, 5.0, 1.0, 1.0), WHOLE), Some(part(5, 5, 16, 16)));
        assert_eq!(Part::cut((1915.0, 1075.0, 5.0, 5.0), WHOLE), Some(part(1904, 1064, 16, 16)));
    }

    #[test]
    fn the_card_cuts_and_packs_without_touching_memory() {
        let whole = line(&screen(None, false), Way::Card);
        assert!(whole.contains("path=7") && whole.contains("nvh264enc") && whole.ends_with("location=/v/a b.mp4"));
        assert!(!whole.contains("mixer") && !whole.contains("pulsesrc") && !whole.contains("download"));
        let cut = line(&screen(Some(part(200, 150, 400, 300)), false), Way::Card);
        assert!(
            cut.contains("sink_0::xpos=-200 sink_0::ypos=-150") && cut.contains("width=400,height=300,framerate=60/1")
        );
    }

    #[test]
    fn without_the_card_the_processor_does_it() {
        let cut = line(&screen(Some(part(200, 150, 400, 300)), true), Way::Plain);
        assert!(cut.contains("videocrop left=200 top=150 right=1320 bottom=630") && cut.contains("x264enc"));
        assert!(!cut.contains("gl") && cut.contains("device=@DEFAULT_MONITOR@"));
    }

    #[test]
    fn ways_are_tried_from_best_to_surest() {
        assert_eq!(ways(&screen(None, true)), [(Way::Card, true), (Way::Plain, true), (Way::Plain, false)]);
        assert_eq!(ways(&screen(None, false)), [(Way::Card, false), (Way::Plain, false)]);
        assert_eq!(ways(&screen(Some(part(0, 0, 100, 300)), false)), [(Way::Plain, false)]);
    }
}
