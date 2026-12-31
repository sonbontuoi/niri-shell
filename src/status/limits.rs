use super::News;
use crate::limits::{Account, ask};
use niri_shell_tongue::say;
use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::Duration,
};

const EVERY: Duration = Duration::from_secs(15 * 60);

#[derive(Debug)]
pub enum Order {
    Now,
    Accounts(Vec<Account>),
}

pub fn listen(orders: &Receiver<Order>, tell: impl Fn(News) -> bool) {
    let mut accounts = Vec::new();
    let mut wait = Duration::MAX;
    loop {
        let order = if wait == Duration::MAX {
            orders.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            orders.recv_timeout(wait)
        };
        match order {
            Ok(Order::Accounts(list)) => accounts = list,
            Ok(Order::Now) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        for account in &accounts {
            if !tell(News::Asking(account.clone())) || !tell(News::Limits(account.clone(), ask(account))) {
                return;
            }
        }
        tell(News::Asked(say!("Updated {}", chrono::Local::now().format("%H:%M"))));
        wait = EVERY;
    }
}
