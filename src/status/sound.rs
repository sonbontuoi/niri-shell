use super::News;
use crate::{osd::Kind, system::sound, volume};
use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    thread::sleep,
    time::Duration,
};

const AGAIN: Duration = Duration::from_secs(5);

pub fn listen(tell: &dyn Fn(News) -> bool) {
    let mut last = [None; 2];
    let mut look = || {
        [Kind::Speaker, Kind::Mic].into_iter().zip(&mut last).all(|(kind, last)| {
            let level = volume::read(kind).ok();
            let fresh = level.filter(|_| level != *last);
            *last = level;
            fresh.is_none_or(|level| tell(News::Level(level)))
        })
    };
    loop {
        if !look() {
            return;
        }
        let order = sound::listen();
        let ear = Command::new(&order[0]).args(&order[1..]).env("LC_ALL", "C").stdout(Stdio::piped()).spawn();
        if let Ok(mut ear) = ear {
            let lines = ear.stdout.take().map(|out| BufReader::new(out).lines());
            for line in lines.into_iter().flatten().map_while(Result::ok) {
                if sound::is_news(&line) && !look() {
                    let _ = ear.kill();
                    let _ = ear.wait();
                    return;
                }
            }
            let _ = ear.wait();
        }
        sleep(AGAIN);
    }
}
