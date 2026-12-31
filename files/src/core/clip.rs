use gtk::{gio, prelude::*};

pub const GNOME: &str = "x-special/gnome-copied-files";
pub const URIS: &str = "text/uri-list";

#[derive(Clone, Debug)]
pub struct Clip {
    pub cut: bool,
    pub files: Vec<gio::File>,
}

impl PartialEq for Clip {
    fn eq(&self, other: &Self) -> bool {
        let same = |(own, other): (&gio::File, &gio::File)| own.equal(other);
        self.cut == other.cut && self.files.len() == other.files.len() && self.files.iter().zip(&other.files).all(same)
    }
}

impl Clip {
    pub fn gnome(&self) -> String {
        let uris: Vec<String> = self.files.iter().map(|file| file.uri().to_string()).collect();
        format!("{}\n{}", if self.cut { "cut" } else { "copy" }, uris.join("\n"))
    }

    pub fn uris(&self) -> String {
        self.files.iter().map(|file| format!("{}\r\n", file.uri())).collect()
    }

    pub fn plain(&self) -> String {
        let names: Vec<String> = self.files.iter().map(|file| file.parse_name().to_string()).collect();
        names.join("\n")
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines().map(|line| line.trim_matches(['\r', '\0', ' '])).peekable();
        let first = *lines.peek()?;
        if matches!(first, "cut" | "copy") {
            lines.next();
        }
        let files: Vec<gio::File> =
            lines.filter(|line| !line.starts_with('#') && line.contains(":/")).map(gio::File::for_uri).collect();
        (!files.is_empty()).then_some(Self { cut: first == "cut", files })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(cut: bool) -> Clip {
        Clip { cut, files: vec![gio::File::for_path("/a/b c.txt"), gio::File::for_path("/a/ệ")] }
    }

    #[test]
    fn writes_what_nautilus_reads() {
        assert_eq!(clip(false).gnome(), "copy\nfile:///a/b%20c.txt\nfile:///a/%E1%BB%87");
        assert!(clip(true).gnome().starts_with("cut\n"));
        assert_eq!(clip(true).uris(), "file:///a/b%20c.txt\r\nfile:///a/%E1%BB%87\r\n");
        assert_eq!(clip(true).plain(), "/a/b c.txt\n/a/ệ");
    }

    #[test]
    fn reads_both_shapes_back() {
        assert_eq!(Clip::parse(&clip(true).gnome()), Some(clip(true)));
        assert_eq!(Clip::parse(&clip(false).gnome()), Some(clip(false)));
        assert_eq!(Clip::parse("# note\r\nfile:///a/b%20c.txt\r\nfile:///a/%E1%BB%87\r\n"), Some(clip(false)));
        assert_eq!(Clip::parse("copy\nfile:///a/b%20c.txt\nfile:///a/%E1%BB%87\n\0"), Some(clip(false)));
    }

    #[test]
    fn plain_words_are_not_files() {
        assert_eq!(Clip::parse("hello there"), None);
        assert_eq!(Clip::parse(""), None);
        assert_eq!(Clip::parse("copy\n"), None);
    }
}
