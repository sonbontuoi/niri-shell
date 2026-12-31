use niri_shell::{
    apps::{self, Apps},
    arrange, capture, command,
    config::{self, Config},
    dock, film, kdl,
    message::Message,
    minimize, mirror, shell,
    system::{brightness, look::Look},
    volume,
};
use std::path::PathBuf;

fn main() {
    Config::read(&config::path()).unwrap_or_default().language.speak();
    let words: Vec<String> = std::env::args().skip(1).collect();
    let done = match command::current(&words)[..] {
        [] => shell::run(),
        ["minimize", ..] => minimize::run(|state| minimize::hide(state, None)).map_err(Into::into),
        ["restore", ..] => minimize::run(|state| minimize::show(state, None)).map_err(Into::into),
        ["toggle-layout", ..] => minimize::run(arrange::switch).map_err(Into::into),
        ["open", place, ..] => {
            let place = place.parse().unwrap_or(0);
            let config = Config::load(&config::path(), Config::default);
            let apps = Apps::scan(&apps::folders(&PathBuf::from(std::env::var_os("HOME").unwrap_or_default())));
            minimize::run(|state| dock::open(place, &config.pinned, &apps, state, config.dock.only_main))
                .map_err(Into::into)
        }
        ["volume", how] if let Some(key) = volume::Key::named(how) => volume::press(key).map_err(Into::into),
        ["brightness", "up"] => brightness::press(brightness::STEP).map_err(Into::into),
        ["brightness", "down"] => brightness::press(-brightness::STEP).map_err(Into::into),
        ["lock", ..] => niri_shell::lock::run(),
        ["greet", ..] => niri_shell::login::run(),
        ["ask-password", ..] => niri_shell::ask::run(),
        ["capture", ref how @ ..] => capture::run(how.first() == Some(&"video")),
        ["record", request, ..] => film::run(request),
        ["record"] => Message::FilmKey.send().map_err(Into::into),
        ["apps", ..] => Message::Apps.send().map_err(Into::into),
        ["clipboard", ..] => Message::Clipboard.send().map_err(Into::into),
        ["project", ..] => Message::Project.send().map_err(Into::into),
        ["power", ..] => Message::Power.send().map_err(Into::into),
        ["mirror", source, ref targets @ ..] => {
            mirror::run(source, &targets.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>())
        }
        ["write-niri", ..] => {
            let look = Look::read().unwrap_or_default();
            let config = Config { look, ..Config::load(&config::path(), Config::default) };
            kdl::apply(&config, &config::dir().join("niri")).map_err(Into::into)
        }
        ["help" | "--help" | "-h", ..] => {
            println!("{}", command::HELP);
            Ok(())
        }
        _ => Err(format!("unknown command: {}\n\n{}", words.join(" "), command::HELP).into()),
    };
    if let Err(error) = done {
        eprintln!("niri-shell: {error}");
        std::process::exit(1);
    }
}
