use super::News;
use crate::system::{
    self, Words, bluetooth,
    brightness::{self, Light, Way},
    look,
};
use std::{
    io,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::{Duration, Instant},
};

const LIGHTS_KEEP: Duration = Duration::from_secs(60);
const LET_GO: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    Sound,
    Light,
    System,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Chore {
    Look,
    Order(Words),
    Latest(Words),
    Light(Light),
    Bluetooth(bool),
    Dark(bool),
}

impl Chore {
    fn replaces(&self, older: &Self) -> bool {
        match (self, older) {
            (Self::Latest(new), Self::Latest(old)) => new[..new.len() - 1] == old[..old.len() - 1],
            (Self::Light(new), Self::Light(old)) => new.output == old.output,
            (Self::Look, Self::Look) => true,
            _ => false,
        }
    }
}

pub fn start(tell: impl Fn(News) -> bool + Clone + Send + 'static) -> io::Result<[Sender<Chore>; 3]> {
    let lane = |lane: Lane, name: &str| -> io::Result<Sender<Chore>> {
        let (order, chores) = channel();
        let tell = tell.clone();
        thread::Builder::new().name(name.into()).spawn(move || work(lane, &chores, tell))?;
        Ok(order)
    };
    Ok([lane(Lane::Sound, "chores-sound")?, lane(Lane::Light, "chores-light")?, lane(Lane::System, "chores")?])
}

fn newest(chores: Vec<Chore>) -> Vec<Chore> {
    let old = |place: usize| chores[place + 1..].iter().any(|later| later.replaces(&chores[place]));
    let kept: Vec<bool> = (0..chores.len()).map(|place| !old(place)).collect();
    chores.into_iter().zip(kept).filter_map(|(chore, kept)| kept.then_some(chore)).collect()
}

fn shine(light: &Light) -> News {
    match brightness::put(&light.way, light.percent) {
        Ok(()) => News::Light(light.clone()),
        Err(error) => News::Refused(error),
    }
}

fn work(lane: Lane, chores: &Receiver<Chore>, tell: impl Fn(News) -> bool + Clone + Send + 'static) {
    let mut lights_read: Option<Instant> = None;
    let mut loose: Vec<Light> = Vec::new();
    loop {
        let first = match if loose.is_empty() { chores.recv().map_err(Into::into) } else { chores.recv_timeout(LET_GO) }
        {
            Ok(first) => first,
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                for light in loose.drain(..) {
                    if !tell(shine(&light)) {
                        return;
                    }
                }
                continue;
            }
        };
        for chore in newest(std::iter::once(first).chain(chores.try_iter()).collect()) {
            let done = match chore {
                Chore::Look if lane == Lane::Light => {
                    if lights_read.is_none_or(|read| read.elapsed() > LIGHTS_KEEP) {
                        lights_read = Some(Instant::now());
                        let tell = tell.clone();
                        thread::spawn(move || tell(News::Lights(brightness::read().unwrap_or_default())));
                    }
                    Ok(())
                }
                Chore::Look => {
                    tell(News::Dark(look::is_dark()));
                    Ok(())
                }
                Chore::Order(words) | Chore::Latest(words) => system::tell(&words),
                Chore::Light(light) => {
                    loose.retain(|known| known.output != light.output);
                    tell(shine(&light));
                    if matches!(light.way, Way::Cable { .. }) {
                        loose.push(light);
                    }
                    Ok(())
                }
                Chore::Bluetooth(on) => bluetooth::power(on),
                Chore::Dark(on) => look::set_dark(on).map(|()| {
                    tell(News::Dark(look::is_dark()));
                }),
            };
            if let Err(error) = done
                && !tell(News::Refused(error))
            {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::words;

    #[test]
    fn only_the_last_step_of_a_drag_is_sent() {
        let volume = |percent: &str| Chore::Latest(words(&["wpctl", "set-volume", "sink", percent]));
        let mic = Chore::Latest(words(&["wpctl", "set-volume", "mic", "5%"]));
        let mute = Chore::Order(words(&["wpctl", "set-mute", "sink", "toggle"]));
        let list = vec![volume("10%"), mic.clone(), mute.clone(), volume("20%"), mute.clone(), volume("30%")];
        assert_eq!(newest(list), [mic, mute.clone(), mute, volume("30%")]);
    }
}
