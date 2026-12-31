use niri_shell::limits::{Account, Provider, ask};

fn main() {
    for name in std::env::args().skip(1) {
        let provider = if name.starts_with("codex") { Provider::Codex } else { Provider::Claude };
        let started = std::time::Instant::now();
        println!("{name}: {:?} sau {:?}", ask(&Account::named(&name, provider)), started.elapsed());
    }
}
