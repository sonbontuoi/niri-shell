use niri_shell::status::watch;
use std::{sync::mpsc::channel, time::Duration};

fn main() {
    let (told, news) = channel();
    let started = std::time::Instant::now();
    watch(move |news| told.send(news).is_ok());
    let time: u64 = std::env::args().nth(1).and_then(|time| time.parse().ok()).unwrap_or(3);
    while let Some(left) = Duration::from_secs(time).checked_sub(started.elapsed()) {
        if let Ok(news) = news.recv_timeout(left) {
            println!("{:>6} ms {news:?}", started.elapsed().as_millis());
        }
    }
}
