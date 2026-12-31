use super::News;
use crate::{
    ears::{Ears, look},
    tray::bus::WATCHER,
};
use std::{collections::HashMap, thread::sleep, time::Duration};
use zbus::{Connection, MatchRule, OwnedVariant, connection::Builder, fdo::DBusProxy, message::Type};

const FCITX: &str = "org.fcitx.Fcitx5";
const PLAIN: &str = "EN";
const NEWS: [&str; 3] = ["NewIcon", "NameOwnerChanged", "StatusNotifierItemRegistered"];
const AGAIN: Duration = Duration::from_secs(10);
const PATIENCE: Duration = Duration::from_secs(2);

type Method = (String, String, String, String, String, String, String, bool, String, HashMap<String, OwnedVariant>);

pub fn short(language: &str) -> Option<String> {
    let short = language.split(['_', '-']).next()?.to_uppercase();
    (!short.is_empty()).then_some(short)
}

pub fn listen(tell: &dyn Fn(News) -> bool) {
    loop {
        match zbus::block_on(follow(tell)) {
            Ok(()) => return,
            Err(error) => eprintln!("lost the session bus: {error}"),
        }
        sleep(AGAIN);
    }
}

async fn follow(tell: &dyn Fn(News) -> bool) -> zbus::Result<()> {
    let signals = || MatchRule::builder().msg_type(Type::Signal);
    let owner = signals().interface("org.freedesktop.DBus").member("NameOwnerChanged").arg(0, FCITX).build()?;
    let icon = signals().interface("org.kde.StatusNotifierItem").member("NewIcon").build()?;
    let arrived = signals().interface(WATCHER).member("StatusNotifierItemRegistered").build()?;
    let session = || Builder::session().method_timeout(PATIENCE);
    let mut ears = Ears::open(session, vec![owner, icon, arrived]).await?;

    let mut last = None;
    loop {
        let now = match language(&ears.ask).await {
            Ok(Some(language)) => short(&language).or_else(|| last.clone().flatten()).or_else(|| Some(PLAIN.into())),
            Ok(None) => None,
            Err(error) => {
                eprintln!("could not ask the input method: {error}");
                None
            }
        };
        if last.as_ref() != Some(&now) {
            last = Some(now.clone());
            if !tell(News::Typing(now)) {
                return Ok(());
            }
        }
        while !ears.news().await?.iter().any(is_news) {}
    }
}

fn is_news(message: &zbus::Message) -> bool {
    message.header().member().is_some_and(|member| NEWS.contains(&member.as_str()))
}

async fn language(bus: &Connection) -> zbus::Result<Option<String>> {
    if !DBusProxy::new(bus).await?.name_has_owner(FCITX.try_into()?).await? {
        return Ok(None);
    }
    let controller = look(bus, FCITX, "/controller", "org.fcitx.Fcitx.Controller1").await?;
    let method: Method = controller.call("CurrentInputMethodInfo", &()).await?;
    Ok(Some(method.5))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_two_capital_letters() {
        assert_eq!(short("vi").as_deref(), Some("VI"));
        assert_eq!(short("en_US").as_deref(), Some("EN"));
        assert_eq!(short(""), None);
    }
}
