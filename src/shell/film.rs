use super::{Shell, launcher::Fetched};
use crate::{
    film::{News, Request},
    notify::{Note, Urgency},
    system::{self, beside},
};
use calloop::timer::{TimeoutAction, Timer};
use niri_shell_tongue::say;
use serde_json::json;
use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{ChildStdin, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const SECOND: Duration = Duration::from_secs(1);
const LASTS: Duration = Duration::from_secs(8);
const SHOW: &str = "show";

#[derive(Default)]
pub(super) struct Filming {
    busy: bool,
    leash: Option<ChildStdin>,
    since: Option<Instant>,
    films: HashMap<u32, PathBuf>,
}

impl Shell {
    pub(super) fn film(&mut self, request: &Request) {
        if self.filming.busy {
            return;
        }
        let mut order = Command::new(beside("niri-shell"));
        order.arg("record").arg(serde_json::to_string(request).unwrap_or_default());
        let mut child = match order.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn() {
            Ok(child) => child,
            Err(error) => return self.film_news(News::Failed(error.to_string())),
        };
        self.filming.leash = child.stdin.take();
        self.filming.busy = true;
        let (said, fetched) = (child.stdout.take(), self.fetched.clone());
        thread::spawn(move || {
            let mut last = None;
            for line in said.into_iter().flat_map(|said| BufReader::new(said).lines()).map_while(Result::ok) {
                last = serde_json::from_str(&line).ok();
                if last == Some(News::Started) {
                    let _ = fetched.send(Fetched::Film(News::Started));
                }
            }
            let _ = child.wait();
            let last = last.filter(|news| *news != News::Started);
            fetched.send(Fetched::Film(last.unwrap_or_else(|| News::Failed(say!("The recorder went away").into()))))
        });
    }

    pub(super) fn film_key(&mut self) {
        if self.filming.busy {
            return self.stop_filming();
        }
        self.socket.act("Spawn", json!({ "command": [beside("niri-shell").as_str(), "capture", "video"] }));
    }

    pub(super) fn stop_filming(&mut self) {
        self.filming.leash = None;
    }

    pub(super) fn film_news(&mut self, news: News) {
        if news == News::Started {
            self.filming.since = Some(Instant::now());
            self.status.facts.film = Some(0);
            let timer = Timer::from_duration(SECOND);
            let tick = self.handle.insert_source(timer, |_, (), shell: &mut Self| shell.film_tick());
            tick.map(drop).unwrap_or_else(|error| eprintln!("could not count the recording time: {error}"));
            return self.tell_facts();
        }
        (self.filming.busy, self.filming.leash, self.filming.since) = (false, None, None);
        self.status.facts.film = None;
        match news {
            News::Saved(path) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let id = self.film_note(say!("Screencast saved"), name, true);
                self.filming.films.insert(id, path);
            }
            News::Failed(reason) => drop(self.film_note(say!("Screencast failed"), reason, false)),
            News::Started => {}
        }
        self.tell_facts();
    }

    fn film_tick(&mut self) -> TimeoutAction {
        let Some(since) = self.filming.since else { return TimeoutAction::Drop };
        let gone = since.elapsed().as_secs();
        self.status.facts.film = Some(gone);
        self.tell_facts();
        TimeoutAction::ToInstant(since + Duration::from_secs(gone + 1))
    }

    fn film_note(&mut self, title: &str, body: String, opens: bool) -> u32 {
        let id = u32::MAX - self.filming.films.len() as u32;
        let button = |key: &str, label: &str| (key.to_owned(), label.to_owned());
        self.noted(Note {
            id,
            app: say!("Screen Recording").into(),
            entry: String::new(),
            icon: "video-x-generic".into(),
            picture: None,
            look: None,
            title: title.into(),
            body,
            actions: if opens {
                vec![button("default", say!("Open")), button(SHOW, say!("Show in Files"))]
            } else {
                Vec::new()
            },
            urgency: Urgency::Normal,
            passing: false,
            stays: false,
            hushed: true,
            lasts: Some(LASTS),
            at: chrono::Local::now(),
            seen: false,
        });
        id
    }

    pub(super) fn open_film(&self, id: u32, key: &str) {
        let Some(path) = self.filming.films.get(&id) else { return };
        let files = beside("niri-shell-files");
        let folder = path.parent().unwrap_or(path);
        let command = if key != SHOW {
            system::words(&["gio", "open", &path.to_string_lossy()])
        } else if Path::new(&files).exists() {
            system::words(&[&files, &path.to_string_lossy()])
        } else {
            system::words(&["gio", "open", &folder.to_string_lossy()])
        };
        self.socket.act("Spawn", json!({ "command": command }));
    }
}
