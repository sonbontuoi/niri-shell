use niri_shell::{
    config::{self, Config},
    kdl,
    message::Message,
    niri::Socket,
    system::look::Look,
};
use serde_json::json;
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::Duration,
};

const BREATH: Duration = Duration::from_millis(30);

enum Order {
    Show { seen: Box<Config>, before: Option<Look> },
    Already(Box<Config>),
    Settle(Sender<Result<(), String>>),
    Rest(Sender<()>),
}

pub struct Preview(Sender<Order>);

impl Preview {
    pub fn start(shown: Config) -> Self {
        let (orders, heard) = channel();
        thread::spawn(move || work(&heard, shown));
        Self(orders)
    }

    pub fn show(&self, saved: &Config, draft: &Config) {
        let seen = Box::new(saved.seen_with(draft));
        let before = (*seen != *saved).then(|| saved.look.clone());
        let _ = self.0.send(Order::Show { seen, before });
    }

    pub fn already(&self, shown: Config) {
        let _ = self.0.send(Order::Already(Box::new(shown)));
    }

    pub fn rest(&self) -> Receiver<()> {
        let (done, rested) = channel();
        let _ = self.0.send(Order::Rest(done));
        rested
    }

    pub fn settle(&self) -> Result<(), String> {
        let (done, settled) = channel();
        let _ = self.0.send(Order::Settle(done));
        settled.recv().unwrap_or(Ok(()))
    }
}

fn work(orders: &Receiver<Order>, mut shown: Config) {
    let mut trying = false;
    let mut trouble = Ok(());
    while let Ok(first) = orders.recv() {
        let mut newest = None;
        let (mut waiting, mut resting) = (Vec::new(), Vec::new());
        for order in std::iter::once(first).chain(orders.try_iter()) {
            match order {
                Order::Show { seen, before } => newest = Some((seen, before)),
                Order::Already(config) => shown = *config,
                Order::Settle(done) => waiting.push(done),
                Order::Rest(done) => resting.push(done),
            }
        }
        if let Some((seen, before)) = newest.filter(|(seen, before)| **seen != shown || before.is_some() != trying) {
            trying = before.is_some();
            trouble = put_on(&seen, &shown, before);
            shown = *seen;
            if waiting.is_empty() && resting.is_empty() {
                thread::sleep(BREATH);
            }
        }
        for done in resting {
            let _ = done.send(());
        }
        for done in waiting {
            let _ = done.send(std::mem::replace(&mut trouble, Ok(())));
        }
    }
}

fn put_on(seen: &Config, shown: &Config, before: Option<Look>) -> Result<(), String> {
    let _ = match before {
        Some(before) => Message::Preview { config: Box::new(seen.clone()), before, from: std::process::id() as i32 },
        None => Message::PreviewOver,
    }
    .send();
    if kdl::write(seen) != kdl::write(shown) {
        kdl::apply(seen, &config::dir().join("niri")).map_err(|error| error.to_string())?;
        if let Ok(niri) = Socket::from_env() {
            niri.act("LoadConfigFile", json!({}));
        }
    }
    if seen.look != shown.look {
        seen.look.apply(&shown.look)?;
        let _ = Message::Look.send();
    }
    Ok(())
}
