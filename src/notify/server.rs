use super::{Note, Urgency, Why, lasting, plain};
use crate::{line::Line, picture, status::News};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};
use tiny_skia::Pixmap;
use zbus::{OwnedVariant, connection::Builder, interface, object_server::SignalEmitter};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const ABILITIES: [&str; 6] = ["actions", "body", "body-hyperlinks", "body-markup", "icon-static", "persistence"];

pub type Hints = HashMap<String, OwnedVariant>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Say {
    Closed(u32, Why),
    Acted(u32, String),
}

struct Server<T> {
    last: AtomicU32,
    tell: T,
}

pub struct Letter {
    pub id: u32,
    pub app: String,
    pub icon: String,
    pub title: String,
    pub body: String,
    pub actions: Vec<String>,
    pub lasts: i32,
}

pub fn open(letter: Letter, hints: &Hints) -> Note {
    let words = |key: &str| hints.get(key).and_then(|hint| String::try_from(hint.clone()).ok()).unwrap_or_default();
    let flag = |key: &str| hints.get(key).is_some_and(|hint| bool::try_from(hint.clone()).unwrap_or(false));
    let urgency = match hints.get("urgency").and_then(|hint| u8::try_from(hint.clone()).ok()) {
        Some(0) => Urgency::Low,
        Some(2) => Urgency::Critical,
        _ => Urgency::Normal,
    };
    let entry = words("desktop-entry");
    let path = |text: &str| picture::file_of(text).and_then(|file| picture::load(&file));
    let sent = ["image-data", "image_data", "icon_data"].iter().find_map(|key| pixels(hints.get(*key)?));
    let shown = sent.or_else(|| path(&words("image-path"))).or_else(|| path(&letter.icon));
    let name = [letter.app.as_str(), entry.as_str()].into_iter().find(|name| !name.is_empty()).unwrap_or("System");
    Note {
        id: letter.id,
        app: name.to_owned(),
        icon: if letter.icon.contains('/') { String::new() } else { letter.icon },
        picture: shown.map(Arc::new),
        look: None,
        title: plain(&letter.title).replace('\n', " "),
        body: plain(&letter.body),
        actions: letter.actions.chunks_exact(2).map(|pair| (pair[0].clone(), pair[1].clone())).collect(),
        urgency,
        passing: flag("transient"),
        stays: flag("resident"),
        hushed: flag("suppress-sound"),
        lasts: lasting(letter.lasts, urgency),
        at: chrono::Local::now(),
        seen: false,
        entry,
    }
}

fn pixels(hint: &OwnedVariant) -> Option<Pixmap> {
    type Raw = (i32, i32, i32, bool, i32, i32, Vec<u8>);
    let (width, height, line, _, bits, parts, bytes) = Raw::try_from(hint.clone()).ok()?;
    let sizes = [width, height, line, parts].map(|size| usize::try_from(size).ok());
    let [Some(width), Some(height), Some(line), Some(parts)] = sizes else { return None };
    if bits != 8 || !(3..=4).contains(&parts) || line < width * parts {
        return None;
    }
    picture::from_rows(width, height, |x, y| {
        let at = y * line + x * parts;
        let part = |place: usize| bytes.get(at + place).copied().unwrap_or(0);
        [part(0), part(1), part(2), if parts == 4 { part(3) } else { 255 }]
    })
}

#[interface(name = "org.freedesktop.Notifications")]
impl<T: Fn(News) -> bool + Send + Sync + 'static> Server<T> {
    fn get_capabilities(&self) -> Vec<&'static str> {
        ABILITIES.to_vec()
    }

    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("niri-shell", "niri-shell", env!("CARGO_PKG_VERSION"), "1.2")
    }

    #[expect(clippy::too_many_arguments)]
    fn notify(
        &self,
        app: String,
        replaces: u32,
        icon: String,
        title: String,
        body: String,
        actions: Vec<String>,
        hints: Hints,
        lasts: i32,
    ) -> u32 {
        let id = if replaces > 0 { replaces } else { self.last.fetch_add(1, Ordering::Relaxed) + 1 };
        self.last.fetch_max(id, Ordering::Relaxed);
        (self.tell)(News::Note(Box::new(open(Letter { id, app, icon, title, body, actions, lasts }, &hints))));
        id
    }

    fn close_notification(&self, id: u32) {
        (self.tell)(News::NoteClosed(id));
    }

    #[zbus(signal)]
    async fn notification_closed(emitter: &SignalEmitter<'_>, id: u32, reason: u32) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(emitter: &SignalEmitter<'_>, id: u32, key: &str) -> zbus::Result<()>;
}

pub fn listen<T: Fn(News) -> bool + Send + Sync + 'static>(orders: &Line<Say>, tell: T) {
    if let Err(error) = zbus::block_on(serve(orders, tell)) {
        eprintln!("could not receive notifications: {error}");
    }
}

async fn serve<T: Fn(News) -> bool + Send + Sync + 'static>(orders: &Line<Say>, tell: T) -> zbus::Result<()> {
    let server = Server { last: AtomicU32::new(0), tell };
    let bus = Builder::session().serve_at(PATH, server).name(NAME).build().await?;
    let emitter = SignalEmitter::new(&bus, PATH)?;
    loop {
        match orders.next().await {
            Say::Closed(id, why) => Server::<T>::notification_closed(&emitter, id, why as u32).await?,
            Say::Acted(id, key) => Server::<T>::action_invoked(&emitter, id, &key).await?,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::Variant;

    fn letter() -> Letter {
        let text = str::to_owned;
        let actions = ["default", "Mở", "reply", "Trả lời", "lẻ"].map(text).to_vec();
        let (app, icon, title, body) = (text(""), text("telegram"), text("Lan\nHoa"), text("<b>Chào</b>"));
        Letter { id: 7, app, icon, title, body, actions, lasts: -1 }
    }

    fn hints(list: Vec<(&str, Variant<'static>)>) -> Hints {
        list.into_iter().map(|(key, value)| (key.to_owned(), value.try_to_owned().unwrap())).collect()
    }

    #[test]
    fn what_is_said_later_wakes_the_line() {
        let line = Line::default();
        line.send(Say::Closed(1, Why::Expired));
        let other = line.clone();
        let later = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(30));
            other.send(Say::Acted(2, "ok".into()));
        });
        let heard = zbus::block_on(async { [line.next().await, line.next().await] });
        assert_eq!(heard, [Say::Closed(1, Why::Expired), Say::Acted(2, "ok".into())]);
        later.join().unwrap();
    }

    #[test]
    fn a_letter_becomes_a_note() {
        let hints = hints(vec![
            ("desktop-entry", "org.telegram.desktop".into()),
            ("urgency", 2u8.into()),
            ("transient", true.into()),
            ("suppress-sound", true.into()),
        ]);
        let note = open(letter(), &hints);
        assert_eq!((note.id, note.app.as_str(), note.icon.as_str()), (7, "org.telegram.desktop", "telegram"));
        assert_eq!((note.title.as_str(), note.body.as_str()), ("Lan Hoa", "Chào"));
        assert_eq!((note.actions.len(), note.urgency, note.passing), (2, Urgency::Critical, true));
        assert!(note.picture.is_none() && note.lasts.is_none() && note.hushed);
        assert_eq!(open(Letter { app: "Telegram".into(), ..letter() }, &hints).app, "Telegram");
    }

    #[test]
    fn a_picture_sent_as_bytes_is_shrunk_and_bad_ones_are_left_out() {
        let raw = |width: i32, height: i32, line: i32, bytes: usize| {
            let bytes: Vec<u8> = [200, 100, 50].into_iter().cycle().take(bytes).collect();
            hints(vec![("image-data", Variant::new((width, height, line, false, 8i32, 3i32, bytes)))])
        };
        let shown = open(letter(), &raw(300, 200, 900, 180_000)).picture.unwrap();
        assert_eq!((shown.width(), shown.height()), (picture::SIDE, picture::SIDE));
        let middle = shown.pixel(picture::SIDE / 2, picture::SIDE / 2).unwrap();
        assert_eq!((middle.red(), middle.green(), middle.blue(), middle.alpha()), (200, 100, 50, 255));
        assert!(open(letter(), &raw(300, 200, 10, 30)).picture.is_none());
        assert!(open(letter(), &raw(-1, 200, 900, 30)).picture.is_none());
        assert!(open(letter(), &raw(90_000, 90_000, 270_000, 30)).picture.is_none());
    }
}
