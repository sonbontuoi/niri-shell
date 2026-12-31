mod agent;
mod helper;

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    crate::lock::protect()?;
    let screen = smithay_client_toolkit::reexports::client::Connection::connect_to_env()?;
    std::thread::spawn(move || {
        let mut news = screen.new_event_queue::<()>();
        while news.blocking_dispatch(&mut ()).is_ok() {}
        std::process::exit(0);
    });
    zbus::block_on(agent::serve()).map_err(|_| "could not register the polkit agent for this session".into())
}

#[cfg(test)]
mod tests {
    use super::{
        agent::{identity, spoken},
        helper::converse,
    };
    use crate::lock::{Secret, Verdict};
    use std::collections::HashMap;

    #[test]
    fn helper_only_receives_a_password_after_its_private_prompt() {
        let test = |input: &str| {
            let mut sent = Vec::new();
            let mut secret = Secret::default();
            secret.push("sample");
            let result = converse(input.as_bytes(), &mut sent, secret);
            (result, sent)
        };
        assert_eq!(
            test("PAM_TEXT_INFO hello\nPAM_PROMPT_ECHO_OFF Password:\nSUCCESS\n"),
            (Verdict::Accepted, b"sample\n".to_vec())
        );
        assert_eq!(test("PAM_PROMPT_ECHO_OFF Password:\nFAILURE\n").0, Verdict::Rejected);
        assert_eq!(test("PAM_PROMPT_ECHO_OFF Password:\nSUCCESS").0, Verdict::Unavailable);
        for reply in ["PAM_PROMPT_ECHO_ON user\n", "PAM_PROMPT_ECHO_OFF incomplete", "SUCCESS\n", "", "unknown\n"] {
            assert_eq!(test(reply), (Verdict::Unavailable, Vec::new()));
        }
        assert_eq!(
            test("PAM_PROMPT_ECHO_OFF x\nPAM_PROMPT_ECHO_OFF y\nSUCCESS\n"),
            (Verdict::Unavailable, b"sample\n".to_vec())
        );
    }

    #[test]
    fn whoever_asks_is_named_the_way_people_say_it() {
        assert_eq!(spoken("/usr/bin/pacman"), "pacman");
        assert_eq!(spoken("org.freedesktop.NetworkManager.settings.modify.system"), "NetworkManager");
        assert_eq!(spoken("org.freedesktop.timedate1.set-timezone"), "timedate");
        assert_eq!(spoken("System Settings"), "System Settings");
        assert_eq!(spoken("org.telegram"), "org.telegram");
        assert_eq!(spoken("/"), "/");
    }

    #[test]
    fn use_only_an_offered_identity_and_prefer_the_user() {
        let user =
            |id: u32| ("unix-user".to_owned(), HashMap::from([("uid".to_owned(), zbus::OwnedVariant::from(id))]));
        let group = ("unix-group".to_owned(), user(1000).1);
        assert_eq!(identity(&[group], 1000), None);
        assert_eq!(identity(&[user(0), user(1000)], 1000), Some(1000));
        assert_eq!(identity(&[user(42)], 1000), Some(42));
    }
}
