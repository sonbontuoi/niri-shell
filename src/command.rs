pub const COMMANDS: [(&str, &str); 17] = [
    ("minimize", "thu-nho"),
    ("restore", "hien"),
    ("toggle-layout", "doi-kieu"),
    ("open", "mo"),
    ("apps", "ung-dung"),
    ("clipboard", "clipboard"),
    ("capture", "chup"),
    ("record", "quay"),
    ("project", "chieu"),
    ("volume", "am"),
    ("brightness", "sang"),
    ("lock", "khoa"),
    ("power", "nguon"),
    ("write-niri", "ghi-niri"),
    ("mirror", "soi"),
    ("greet", "dang-nhap"),
    ("ask-password", "hoi-mat-khau"),
];
const HOW: [(&str, &str); 4] = [("up", "to"), ("down", "nho"), ("mute", "tat"), ("video", "phim")];
const WITH_HOW: [&str; 3] = ["volume", "brightness", "capture"];
#[cfg(test)]
const INNER: [&str; 3] = ["mirror", "greet", "ask-password"];

pub const HELP: &str = "\
niri-shell                        start the shell
niri-shell <command>

  minimize                        put the focused window away
  restore                         bring back the last window put away
  toggle-layout                   tile the windows of this workspace or set them free
  open <number>                   open the pinned app at that place on the dock
  apps                            show or hide all apps
  clipboard                       show or hide the clipboard history
  capture [video]                 take a screenshot or record a video
  record                          stop recording, or choose what to record
  project                         choose how to use the displays
  volume <up|down|mute|mic>       change the volume
  brightness <up|down>            change the brightness
  lock                            lock the screen
  power                           show the power menu
  write-niri                      write niri-shell.kdl again from config.toml";

fn renamed<'a>(names: &[(&'a str, &str)], word: &'a str) -> &'a str {
    names.iter().find(|(_, old)| *old == word).map_or(word, |(new, _)| new)
}

pub fn current<S: AsRef<str>>(words: &[S]) -> Vec<&str> {
    let mut words: Vec<&str> = words.iter().map(AsRef::as_ref).collect();
    if let [name, rest @ ..] = &mut words[..] {
        *name = renamed(&COMMANDS, name);
        if let Some(how) = rest.first_mut().filter(|_| WITH_HOW.contains(name)) {
            *how = renamed(&HOW, how);
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(line: &str) -> String {
        let words: Vec<String> = line.split(' ').map(str::to_owned).collect();
        current(&words).join(" ")
    }

    #[test]
    fn old_names_still_lead_to_the_same_command() {
        for (old, new) in [
            ("thu-nho", "minimize"),
            ("doi-kieu", "toggle-layout"),
            ("am to", "volume up"),
            ("am tat", "volume mute"),
            ("sang nho", "brightness down"),
            ("chup phim", "capture video"),
            ("mo 3", "open 3"),
        ] {
            assert_eq!((told(old), told(new)), (new.to_owned(), new.to_owned()));
        }
    }

    #[test]
    fn words_that_are_not_ours_are_left_alone() {
        assert_eq!(told("mirror to nho"), "mirror to nho");
        assert_eq!(told("soi HDMI-A-1 to"), "mirror HDMI-A-1 to");
        assert_eq!((told("lạ to"), current::<&str>(&[]).len()), ("lạ to".to_owned(), 0));
    }

    #[test]
    fn every_name_is_plain_english_and_used_once() {
        let mut names: Vec<&str> = COMMANDS.iter().flat_map(|(new, old)| [*new, *old]).collect();
        assert!(names.iter().all(|name| name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')));
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), COMMANDS.iter().map(|(new, old)| 1 + usize::from(new != old)).sum::<usize>());
    }

    #[test]
    fn help_names_every_command_people_may_bind() {
        for (name, _) in COMMANDS.iter().filter(|(name, _)| !INNER.contains(name)) {
            assert!(HELP.lines().any(|line| line.trim_start().starts_with(name)), "{name}");
        }
    }
}
