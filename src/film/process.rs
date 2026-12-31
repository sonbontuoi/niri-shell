use super::{News, Request, Way, What, pipeline, ways};
use crate::system;
use niri_shell_tongue::say;
use rustix::process::{Pid, Signal, kill_process};
use std::{
    collections::HashMap,
    fs,
    future::poll_fn,
    io::{Read, Write},
    path::Path,
    pin::pin,
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    task::Poll,
    thread,
    time::{Duration, Instant},
};
use zbus::{Connection, OwnedObjectPath, Proxy, Variant, export::futures_core::Stream};

const CAST: &str = "org.gnome.Mutter.ScreenCast";
const PATIENCE: Duration = Duration::from_secs(6);
const FINISHING: Duration = Duration::from_secs(15);
const TICK: Duration = Duration::from_millis(60);
const EMBEDDED: u32 = 1;

enum Event {
    Ready { node: u32, session: OwnedObjectPath },
    Over,
    Closed,
    Refused(String),
}

pub fn run(request: &str) -> Result<(), Box<dyn std::error::Error>> {
    let news = match serde_json::from_str::<Request>(request).map_err(|error| error.to_string()).and_then(|r| film(&r))
    {
        Ok(news) => news,
        Err(reason) => News::Failed(reason),
    };
    tell(&news);
    Ok(())
}

fn tell(news: &News) {
    let _ = writeln!(std::io::stdout(), "{}", serde_json::to_string(news).unwrap_or_default());
}

fn film(request: &Request) -> Result<News, String> {
    let (send, events) = channel();
    let asked = request.what.clone();
    let caster = send.clone();
    thread::spawn(move || {
        if let Err(error) = zbus::block_on(cast(&asked, &caster)) {
            let _ = caster.send(Event::Refused(error.to_string()));
        }
    });
    thread::spawn(move || {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        let _ = send.send(Event::Over);
    });
    let (node, session) = match events.recv_timeout(PATIENCE) {
        Ok(Event::Ready { node, session }) => (node, session),
        Ok(Event::Refused(reason)) => return Err(reason),
        Ok(Event::Over) => return Err(say!("Stopped before it began").into()),
        Ok(Event::Closed) | Err(_) => return Err(say!("niri gave no picture").into()),
    };
    let done = record(request, node, &events);
    let _ = zbus::block_on(stop(session));
    done
}

async fn cast(what: &What, tell: &Sender<Event>) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    let root = Proxy::new(&bus, CAST, "/org/gnome/Mutter/ScreenCast", CAST).await?;
    let path: OwnedObjectPath = root.call("CreateSession", &(HashMap::<&str, Variant>::new(),)).await?;
    let session = Proxy::new(&bus, CAST, path.clone(), format!("{CAST}.Session")).await?;
    let mut wishes = HashMap::from([("cursor-mode", Variant::from(EMBEDDED))]);
    let stream: OwnedObjectPath = match what {
        What::Screen { output, .. } => session.call("RecordMonitor", &(output.as_str(), wishes)).await?,
        What::Window(id) => {
            wishes.insert("window-id", Variant::from(*id));
            session.call("RecordWindow", &(wishes,)).await?
        }
    };
    let stream = Proxy::new(&bus, CAST, stream, format!("{CAST}.Stream")).await?;
    let mut added = pin!(stream.receive_signal("PipeWireStreamAdded").await?);
    let mut closed = pin!(session.receive_signal("Closed").await?);
    session.call::<_, _, ()>("Start", &()).await?;
    let first = poll_fn(|cx| match closed.as_mut().poll_next(cx) {
        Poll::Ready(_) => Poll::Ready(None),
        Poll::Pending => added.as_mut().poll_next(cx),
    });
    let Some(first) = first.await else {
        return Err(zbus::Error::Failure(say!("niri could not share the screen").into()));
    };
    let _ = tell.send(Event::Ready { node: first.body().deserialize()?, session: path });
    poll_fn(|cx| closed.as_mut().poll_next(cx)).await;
    let _ = tell.send(Event::Closed);
    Ok(())
}

async fn stop(session: OwnedObjectPath) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    Proxy::new(&bus, CAST, session, format!("{CAST}.Session")).await?.call("Stop", &()).await
}

fn has_begun(path: &Path) -> bool {
    path.metadata().is_ok_and(|file| file.len() > 0)
}

fn record(request: &Request, node: u32, events: &Receiver<Event>) -> Result<News, String> {
    let path = system::new_file("VIDEOS", "Screencasts", "Screencast from", "mp4")?;
    let mut reason = say!("Nothing here can record").to_owned();
    for (way, sound) in ways(request) {
        let asked = Request { sound, ..request.clone() };
        let mut maker = start(way, &asked, node, &path)?;
        let since = Instant::now();
        let mut wanted = true;
        while !has_begun(&path) && maker.is_alive() && since.elapsed() < PATIENCE && wanted {
            wanted = !is_over(events);
        }
        if has_begun(&path) || !wanted {
            if wanted {
                tell(&News::Started);
                while !is_over(events) && maker.is_alive() {}
            }
            maker.finish();
            if has_begun(&path) {
                return Ok(News::Saved(path));
            }
            break;
        }
        reason = maker.give_up();
        eprintln!("could not record with {way:?}: {reason}");
    }
    let _ = fs::remove_file(&path);
    Err(reason)
}

fn is_over(events: &Receiver<Event>) -> bool {
    !matches!(events.recv_timeout(TICK), Err(RecvTimeoutError::Timeout))
}

struct Maker {
    child: Child,
    said: thread::JoinHandle<String>,
}

fn start(way: Way, request: &Request, node: u32, path: &Path) -> Result<Maker, String> {
    let mut order = Command::new("setpriv");
    order.args(["--pdeathsig", "INT", "gst-launch-1.0", "-q", "-e"]).args(pipeline(node, request, way, path));
    let child = order.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn();
    let mut child = child.map_err(|error| format!("gst-launch-1.0: {error}"))?;
    let pipe = child.stderr.take();
    let said = thread::spawn(move || {
        let mut text = String::new();
        pipe.map(|mut pipe| pipe.read_to_string(&mut text));
        text
    });
    Ok(Maker { child, said })
}

impl Maker {
    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn finish(&mut self) {
        let _ = kill_process(Pid::from_child(&self.child), Signal::INT);
        let since = Instant::now();
        while self.is_alive() && since.elapsed() < FINISHING {
            thread::sleep(TICK);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn give_up(mut self) -> String {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let said = self.said.join().unwrap_or_default();
        let line = said.lines().find(|line| line.contains("ERROR")).or(said.lines().last());
        line.unwrap_or(say!("The recorder said nothing")).trim().to_owned()
    }
}
