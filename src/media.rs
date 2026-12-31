use crate::{
    ears::{Ears, look},
    picture,
    status::News,
    system::{Words, words},
};
use std::{collections::HashMap, path::PathBuf, sync::Arc, thread::sleep, time::Duration};
use tiny_skia::Pixmap;
use zbus::{Connection, MatchRule, Message, OwnedVariant, connection::Builder, fdo::DBusProxy, message::Type};

const PREFIX: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PROXY: &str = "org.mpris.MediaPlayer2.playerctld";
const AGAIN: Duration = Duration::from_secs(10);
const PATIENCE: Duration = Duration::from_secs(2);

type Facts = HashMap<String, OwnedVariant>;
type Art = Option<(PathBuf, Option<Arc<Pixmap>>)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Back,
    Play,
    Next,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    pub player: String,
    pub title: String,
    pub artist: String,
    pub art: Option<Arc<Pixmap>>,
    pub playing: bool,
    pub back: bool,
    pub next: bool,
}

fn told<T: TryFrom<OwnedVariant>>(facts: &Facts, key: &str) -> Option<T> {
    T::try_from(facts.get(key)?.clone()).ok()
}

impl Track {
    fn of(player: &str, facts: &Facts) -> Option<Self> {
        let status: String = told(facts, "PlaybackStatus")?;
        let about: Facts = told(facts, "Metadata")?;
        let title = told::<String>(&about, "xesam:title").filter(|title| !title.trim().is_empty())?;
        let flag = |key| told(facts, key).unwrap_or(false);
        (status != "Stopped").then(|| Self {
            player: player.to_owned(),
            title: title.replace('\n', " "),
            artist: told::<Vec<String>>(&about, "xesam:artist").unwrap_or_default().join(", "),
            art: None,
            playing: status == "Playing",
            back: flag("CanGoPrevious"),
            next: flag("CanGoNext"),
        })
    }

    pub fn press(&self, press: Press) -> Words {
        let what = match press {
            Press::Back => "Previous",
            Press::Play => "PlayPause",
            Press::Next => "Next",
        };
        words(&["busctl", "--user", "--timeout=2", "call", &self.player, PATH, PLAYER, what])
    }

    pub fn can(&self, press: Press) -> bool {
        match press {
            Press::Back => self.back,
            Press::Play => true,
            Press::Next => self.next,
        }
    }
}

fn chosen<'a>(tracks: &'a [Track], last: Option<&str>) -> Option<&'a Track> {
    let playing = tracks.iter().find(|track| track.playing);
    playing.or_else(|| tracks.iter().find(|track| Some(track.player.as_str()) == last)).or(tracks.first())
}

pub fn listen(tell: &dyn Fn(News) -> bool) {
    loop {
        match zbus::block_on(follow(tell)) {
            Ok(()) => return,
            Err(error) => eprintln!("could not listen to media players: {error}"),
        }
        sleep(AGAIN);
    }
}

async fn follow(tell: &dyn Fn(News) -> bool) -> zbus::Result<()> {
    let signals = || MatchRule::builder().msg_type(Type::Signal);
    let changed = signals().interface("org.freedesktop.DBus.Properties").member("PropertiesChanged").path(PATH);
    let owners = signals().interface("org.freedesktop.DBus").member("NameOwnerChanged").arg0ns(PREFIX);
    let session = || Builder::session().method_timeout(PATIENCE);
    let mut ears = Ears::open(session, vec![changed.build()?, owners.build()?]).await?;
    let daemon = DBusProxy::new(&ears.ask).await?;
    let (mut last, mut art): (Option<Track>, Art) = (None, None);
    loop {
        let now = playing(&ears.ask, &daemon, last.as_ref().map(|track| track.player.as_str()), &mut art).await?;
        if now != last {
            last.clone_from(&now);
            if !tell(News::Media(now)) {
                return Ok(());
            }
        }
        while !ears.news().await?.iter().any(is_news) {}
    }
}

fn is_news(message: &Message) -> bool {
    message.header().member().is_some_and(|name| matches!(name.as_str(), "PropertiesChanged" | "NameOwnerChanged"))
}

async fn playing(
    bus: &Connection,
    daemon: &DBusProxy<'_>,
    last: Option<&str>,
    art: &mut Art,
) -> zbus::Result<Option<Track>> {
    let names = daemon.list_names().await?;
    let mut tracks = Vec::new();
    let mut pictures = HashMap::new();
    for name in names.iter().map(|name| name.as_str()).filter(|name| name.starts_with(PREFIX) && *name != PROXY) {
        let player = look(bus, name, PATH, "org.freedesktop.DBus.Properties").await?;
        let Ok(facts) = player.call::<_, _, Facts>("GetAll", &(PLAYER,)).await else { continue };
        if let Some(track) = Track::of(name, &facts) {
            let about: Facts = told(&facts, "Metadata").unwrap_or_default();
            let file = told::<String>(&about, "mpris:artUrl").and_then(|url| picture::file_of(&url));
            pictures.insert(name.to_owned(), file);
            tracks.push(track);
        }
    }
    let Some(mut track) = chosen(&tracks, last).cloned() else { return Ok(None) };
    if let Some(file) = pictures.remove(&track.player).flatten() {
        if art.as_ref().is_none_or(|(known, _)| *known != file) {
            *art = Some((file.clone(), picture::load(&file).map(Arc::new)));
        }
        track.art = art.as_ref().and_then(|(_, picture)| picture.clone());
    }
    Ok(Some(track))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use zbus::{OwnedVariant, Variant};

    fn owned(value: Variant<'static>) -> OwnedVariant {
        value.try_to_owned().unwrap()
    }

    fn facts(status: &str, title: &str) -> HashMap<String, OwnedVariant> {
        let about = HashMap::from([
            ("xesam:title".to_owned(), owned(title.to_owned().into())),
            ("xesam:artist".to_owned(), owned(vec!["An".to_owned(), "Lan".to_owned()].into())),
            ("mpris:artUrl".to_owned(), owned("https://example.com/a.png".into())),
        ]);
        HashMap::from([
            ("PlaybackStatus".to_owned(), owned(status.to_owned().into())),
            ("CanGoNext".to_owned(), owned(true.into())),
            ("Metadata".to_owned(), owned(about.into())),
        ])
    }

    #[test]
    fn a_player_tells_what_it_plays() {
        let track = Track::of("org.mpris.MediaPlayer2.a", &facts("Playing", "Song")).unwrap();
        assert_eq!((track.title.as_str(), track.artist.as_str()), ("Song", "An, Lan"));
        assert!(track.playing && track.next && !track.back && track.art.is_none());
        assert!(Track::of("org.mpris.MediaPlayer2.a", &facts("Stopped", "Song")).is_none());
        assert!(Track::of("org.mpris.MediaPlayer2.a", &facts("Paused", " ")).is_none());
    }

    #[test]
    fn whoever_plays_goes_first_then_whoever_played_last() {
        let track = |player: &str, playing| Track { player: player.into(), playing, ..Track::default() };
        let all = [track("a", false), track("b", true), track("c", false)];
        assert_eq!(chosen(&all, None).unwrap().player, "b");
        let quiet = [track("a", false), track("c", false)];
        assert_eq!(chosen(&quiet, Some("c")).unwrap().player, "c");
        assert_eq!(chosen(&quiet, Some("gone")).unwrap().player, "a");
        assert!(chosen(&[], None).is_none());
        assert_eq!(
            track("p", true).press(Press::Next).join(" "),
            "busctl --user --timeout=2 call p /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player Next"
        );
    }
}
