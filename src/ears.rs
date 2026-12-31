use std::{
    future::poll_fn,
    pin::Pin,
    task::{Context, Poll},
};
use zbus::{
    Connection, MatchRule, Message, MessageStream, Proxy,
    connection::Builder,
    export::futures_core::Stream,
    fdo::{self, DBusProxy},
    proxy::{self, CacheProperties},
};

const MOST: usize = 256;

pub struct Ears {
    pub hear: Connection,
    pub ask: Connection,
    heard: Pin<Box<MessageStream>>,
}

impl Ears {
    pub async fn open(bus: impl Fn() -> Builder<'static>, rules: Vec<MatchRule<'_>>) -> zbus::Result<Self> {
        let (hear, ask) = (bus().build().await?, bus().build().await?);
        let daemon = DBusProxy::new(&hear).await?;
        for rule in rules {
            daemon.add_match_rule(rule).await?;
        }
        let heard = Box::pin(MessageStream::from(&hear));
        Ok(Self { hear, ask, heard })
    }

    pub async fn news(&mut self) -> zbus::Result<Vec<Message>> {
        poll_fn(|cx| self.poll(cx)).await
    }

    pub fn poll(&mut self, cx: &mut Context<'_>) -> Poll<zbus::Result<Vec<Message>>> {
        let mut news = Vec::new();
        while news.len() < MOST {
            match self.heard.as_mut().poll_next(cx) {
                Poll::Ready(Some(message)) => news.push(message?),
                Poll::Ready(None) if news.is_empty() => return Poll::Ready(Err(zbus::Error::InvalidReply)),
                Poll::Ready(None) | Poll::Pending => break,
            }
        }
        if news.is_empty() { Poll::Pending } else { Poll::Ready(Ok(news)) }
    }
}

pub async fn look(bus: &Connection, service: &str, path: &str, interface: &str) -> zbus::Result<Proxy<'static>> {
    let look = proxy::Builder::new(bus).destination(service.to_owned()).path(path.to_owned());
    look.interface(interface.to_owned()).cache_properties(CacheProperties::No).build().await
}

pub fn went_silent(error: &zbus::Error) -> bool {
    match error {
        zbus::Error::InputOutput(_) => true,
        zbus::Error::FDO(error) => matches!(**error, fdo::Error::NoReply(_) | fdo::Error::TimedOut(_)),
        _ => false,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        process::{Child, Command, Stdio},
        sync::mpsc::channel,
        thread,
        time::Duration,
    };
    use zbus::{interface, message::Type, object_server::SignalEmitter};

    pub struct Bus {
        daemon: Child,
        pub address: zbus::Address,
    }

    impl Bus {
        pub fn start() -> Self {
            let mut daemon = Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--nopidfile", "--print-address=1"])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut address = String::new();
            BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
            Self { daemon, address: address.trim().try_into().unwrap() }
        }

        pub fn builder(&self) -> Builder<'static> {
            Builder::address(self.address.clone())
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    struct Crowd;

    #[interface(name = "thu.Crowd")]
    impl Crowd {
        async fn ask(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) -> u32 {
            for shout in 0..3000 {
                let _ = Self::shout(&emitter, shout).await;
            }
            7
        }

        #[zbus(signal)]
        async fn shout(emitter: &SignalEmitter<'_>, number: u32) -> zbus::Result<()>;
    }

    #[test]
    fn a_crowd_shouting_never_drowns_the_answer() {
        let bus = Bus::start();
        let talker =
            zbus::block_on(async { bus.builder().serve_at("/thu", Crowd).name("thu.Crowd").build().await.unwrap() });
        let (tell, told) = channel();
        let address = bus.address.clone();
        thread::spawn(move || {
            zbus::block_on(async move {
                let rule = MatchRule::builder().msg_type(Type::Signal).interface("thu.Crowd").build().unwrap();
                let mut ears = Ears::open(|| Builder::address(address.clone()), vec![rule]).await.unwrap();
                let answer = ears.ask.call_method(Some("thu.Crowd"), "/thu", Some("thu.Crowd"), "Ask", &()).await;
                let answer = answer.unwrap().body().deserialize::<u32>().unwrap();
                let mut heard = 0;
                while heard < 3000 {
                    let news = ears.news().await.unwrap();
                    heard += news.iter().filter(|m| m.header().member().is_some_and(|name| name == "Shout")).count();
                }
                let _ = tell.send((answer, heard));
            });
        });
        assert_eq!(told.recv_timeout(Duration::from_secs(4)), Ok((7, 3000)));
        drop(talker);
    }
}
