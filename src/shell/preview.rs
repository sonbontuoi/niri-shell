use super::Shell;
use crate::{
    config::{self, Config},
    kdl,
    message::Message,
    system::look::Look,
};
use calloop::{Interest, Mode, PostAction, RegistrationToken, generic::Generic};
use rustix::process::{Pid, PidfdFlags, pidfd_open};
use serde_json::json;

pub(super) struct Preview {
    pub draft: Config,
    before: Look,
    from: i32,
    watch: RegistrationToken,
}

impl Shell {
    pub(super) fn keep(&mut self, config: Config) {
        self.saved = config;
        self.show_wanted();
    }

    pub(super) fn edit_config(&mut self, change: impl Fn(&mut Config)) {
        match Config::edit(&self.config_path, &change) {
            Ok(config) => {
                if let Some(preview) = &mut self.preview {
                    change(&mut preview.draft);
                }
                self.keep(config);
            }
            Err(error) => eprintln!("{}: {error}", self.config_path.display()),
        }
    }

    fn show_wanted(&mut self) {
        let wanted = match &self.preview {
            Some(preview) => self.saved.seen_with(&preview.draft),
            None => self.saved.clone(),
        };
        self.adopt(wanted);
    }

    pub(super) fn try_out(&mut self, draft: Config, before: Look, from: i32) {
        if let Some(preview) = self.preview.as_mut().filter(|preview| preview.from == from) {
            preview.draft = draft;
        } else if let Some(watch) = self.watch_sender(from)
            && let Some(old) = self.preview.replace(Preview { draft, before, from, watch })
        {
            self.handle.remove(old.watch);
        }
        self.show_wanted();
    }

    pub(super) fn preview_over(&mut self) {
        if let Some(preview) = self.preview.take() {
            self.handle.remove(preview.watch);
            self.keep_file();
        }
    }

    fn keep_file(&mut self) {
        let config = Config::read(&self.config_path).unwrap_or_else(|| self.saved.clone());
        self.keep(config);
    }

    fn watch_sender(&self, from: i32) -> Option<RegistrationToken> {
        let sender = pidfd_open(Pid::from_raw(from)?, PidfdFlags::empty()).ok()?;
        let gone = Generic::new(sender, Interest::READ, Mode::Level);
        let watch = self.handle.insert_source(gone, |_, _, shell: &mut Shell| {
            shell.sender_gone();
            Ok(PostAction::Remove)
        });
        watch.ok()
    }

    fn sender_gone(&mut self) {
        let Some(preview) = self.preview.take() else { return };
        self.keep_file();
        let config = Config { look: preview.before.clone(), ..self.saved.clone() };
        match kdl::apply(&config, &config::dir().join("niri")) {
            Ok(()) => self.socket.act("LoadConfigFile", json!({})),
            Err(error) => eprintln!("could not put back {}: {error}", kdl::FILE),
        }
        std::thread::spawn(move || {
            let now = Look::read().unwrap_or_default();
            if now != preview.before && preview.before.apply(&now).is_ok() {
                let _ = Message::Look.send();
            }
        });
    }
}
