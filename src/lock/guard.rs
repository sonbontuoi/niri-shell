use crate::{
    config::{self, Config},
    system::beside,
};
use std::{
    future::poll_fn,
    io::Read,
    pin::{Pin, pin},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    task::Poll,
    thread,
    time::Duration,
};
use zbus::{Connection, OwnedFd, OwnedObjectPath, Proxy, export::futures_core::Stream, proxy::SignalStream};

const LOGIN: &str = "org.freedesktop.login1";
const PATIENCE: Duration = Duration::from_secs(3);
const AGAIN: Duration = Duration::from_secs(10);

pub(crate) fn lock() -> Receiver<()> {
    let (tell, locked) = mpsc::channel();
    let own = beside("niri-shell");
    let started = Command::new(own).arg("lock").stdin(Stdio::null()).stdout(Stdio::piped()).spawn();
    match started {
        Ok(mut child) => drop(thread::spawn(move || {
            if let Some(mut said) = child.stdout.take() {
                let _ = said.read(&mut [0; 1]);
            }
            let _ = tell.send(());
            let _ = child.wait();
        })),
        Err(error) => eprintln!("could not lock the screen: {error}"),
    }
    locked
}

pub(crate) fn watch() {
    loop {
        if let Err(error) = zbus::block_on(follow()) {
            eprintln!("could not listen for sleep and lock: {error}");
        }
        thread::sleep(AGAIN);
    }
}

pub(super) fn until_released(released: Arc<AtomicBool>) {
    thread::spawn(move || {
        let heard = zbus::block_on(async {
            let bus = Connection::system().await?;
            let session = session(&bus, &manager(&bus).await?).await?;
            let mut orders = pin!(session.receive_signal("Unlock").await?);
            zbus::Result::Ok(next(&mut orders).await.is_some())
        });
        released.store(heard.unwrap_or(false), Ordering::Release);
    });
}

pub(crate) async fn session_id(bus: &Connection) -> zbus::Result<String> {
    let own = Proxy::new(bus, LOGIN, "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session").await?;
    own.get_property("Id").await
}

async fn manager(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, LOGIN, "/org/freedesktop/login1", "org.freedesktop.login1.Manager").await
}

async fn session(bus: &Connection, manager: &Proxy<'_>) -> zbus::Result<Proxy<'static>> {
    let path: OwnedObjectPath = manager.call("GetSession", &(session_id(bus).await?,)).await?;
    Proxy::new(bus, LOGIN, path, "org.freedesktop.login1.Session").await
}

async fn hold_sleep(manager: &Proxy<'_>) -> zbus::Result<OwnedFd> {
    manager.call("Inhibit", &("sleep", "niri-shell", "Locks the screen first", "delay")).await
}

async fn next(signals: &mut Pin<&mut SignalStream<'_>>) -> Option<zbus::Message> {
    poll_fn(|cx| signals.as_mut().poll_next(cx)).await
}

async fn follow() -> zbus::Result<()> {
    let bus = Connection::system().await?;
    let manager = manager(&bus).await?;
    let session = session(&bus, &manager).await?;
    let mut sleeps = pin!(manager.receive_signal("PrepareForSleep").await?);
    let mut locks = pin!(session.receive_signal("Lock").await?);
    let mut held = Some(hold_sleep(&manager).await?);
    loop {
        let (about_sleep, message) = poll_fn(|cx| match sleeps.as_mut().poll_next(cx) {
            Poll::Ready(message) => Poll::Ready((true, message)),
            Poll::Pending => locks.as_mut().poll_next(cx).map(|message| (false, message)),
        })
        .await;
        let Some(message) = message else { return Err(zbus::Error::InvalidReply) };
        if !about_sleep {
            drop(lock());
        } else if message.body().deserialize::<bool>()? {
            if Config::read(&config::path()).unwrap_or_default().power.lock_first {
                let _ = lock().recv_timeout(PATIENCE);
            }
            held = None;
        } else if held.is_none() {
            held = Some(hold_sleep(&manager).await?);
        }
    }
}
