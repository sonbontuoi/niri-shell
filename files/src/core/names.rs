use niri_shell_tongue::say;

pub const LONGEST: usize = 255;
const DOUBLE: [&str; 7] = [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst", ".tar.lz", ".tar.lzma", ".tar.Z"];

pub fn split(name: &str, folder: bool) -> (&str, &str) {
    if folder {
        return (name, "");
    }
    if let Some(end) = DOUBLE.iter().find(|end| name.len() > end.len() && name.ends_with(**end)) {
        return name.split_at(name.len() - end.len());
    }
    match name.rfind('.') {
        Some(at) if at > 0 && at + 1 < name.len() && !name[at..].contains(' ') => name.split_at(at),
        _ => (name, ""),
    }
}

fn joined(stem: &str, tail: &str) -> String {
    let mut end = stem.len().min(LONGEST.saturating_sub(tail.len()));
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{tail}", &stem[..end])
}

fn copied(stem: &str) -> (&str, u32) {
    let Some((base, number)) = stem.strip_suffix(')').and_then(|stem| stem.rsplit_once(" (Copy")) else {
        return (stem, 1);
    };
    match number.trim_start().parse::<u32>() {
        Ok(number) => (base, number + 1),
        Err(_) if number.is_empty() => (base, 2),
        Err(_) => (stem, 1),
    }
}

pub fn copy_of(name: &str, folder: bool, taken: impl Fn(&str) -> bool) -> String {
    let (stem, end) = split(name, folder);
    let (base, first) = copied(stem);
    let tails = (first..).map(|n| if n == 1 { " (Copy)".to_owned() } else { format!(" (Copy {n})") });
    let mut names = tails.map(|tail| joined(base, &(tail + end)));
    names.find(|name| !taken(name)).unwrap_or_default()
}

pub fn spare(name: &str, folder: bool, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }
    let (stem, end) = split(name, folder);
    let mut names = (1..).map(|n: u32| joined(stem, &format!(" ({n}){end}")));
    names.find(|name| !taken(name)).unwrap_or_default()
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Fine,
    Empty,
    Hint(&'static str),
    Bad(&'static str),
}

pub fn judge(name: &str, now: &str, folder: bool, taken: impl Fn(&str) -> bool) -> Verdict {
    let either = |a, b| Verdict::Bad(if folder { a } else { b });
    match name.trim() {
        "" => Verdict::Empty,
        "." => either(say!("A folder cannot be called “.”."), say!("A file cannot be called “.”.")),
        ".." => either(say!("A folder cannot be called “..”."), say!("A file cannot be called “..”.")),
        name if name.contains('/') => {
            either(say!("Folder names cannot contain “/”."), say!("File names cannot contain “/”."))
        }
        name if name.len() > LONGEST => either(say!("Folder name is too long."), say!("File name is too long.")),
        name if name != now && taken(name) => {
            either(say!("A folder with that name already exists."), say!("A file with that name already exists."))
        }
        name if name.starts_with('.') && !now.starts_with('.') => Verdict::Hint(if folder {
            say!("Folders with “.” at the beginning of their name are hidden.")
        } else {
            say!("Files with “.” at the beginning of their name are hidden.")
        }),
        _ => Verdict::Fine,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn among<'a>(names: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
        move |name| names.contains(&name)
    }

    #[test]
    fn splits_the_extension_but_not_for_folders_or_dot_files() {
        assert_eq!(split("notes.txt", false), ("notes", ".txt"));
        assert_eq!(split("stuff.tar.gz", false), ("stuff", ".tar.gz"));
        assert_eq!(split("v1.2 plan.pdf", false), ("v1.2 plan", ".pdf"));
        assert_eq!(split(".bashrc", false), (".bashrc", ""));
        assert_eq!(split("photo", false), ("photo", ""));
        assert_eq!(split("my.folder", true), ("my.folder", ""));
        assert_eq!(split("Mr. Bean episode", false), ("Mr. Bean episode", ""));
    }

    #[test]
    fn copies_are_numbered_like_nautilus() {
        assert_eq!(copy_of("notes.txt", false, among(&[])), "notes (Copy).txt");
        assert_eq!(copy_of("notes.txt", false, among(&["notes (Copy).txt"])), "notes (Copy 2).txt");
        assert_eq!(copy_of("notes (Copy).txt", false, among(&["notes (Copy).txt"])), "notes (Copy 2).txt");
        assert_eq!(copy_of("notes (Copy 2).txt", false, among(&["notes (Copy 2).txt"])), "notes (Copy 3).txt");
        assert_eq!(copy_of("Documents", true, among(&["Documents (Copy)"])), "Documents (Copy 2)");
        assert_eq!(copy_of("a.tar.xz", false, among(&[])), "a (Copy).tar.xz");
    }

    #[test]
    fn a_spare_name_is_the_first_free_number() {
        assert_eq!(spare("notes.txt", false, among(&[])), "notes.txt");
        assert_eq!(spare("notes.txt", false, among(&["notes.txt"])), "notes (1).txt");
        assert_eq!(spare("notes.txt", false, among(&["notes.txt", "notes (1).txt"])), "notes (2).txt");
        assert_eq!(spare("New Folder", true, among(&["New Folder"])), "New Folder (1)");
    }

    #[test]
    fn long_names_are_cut_so_the_result_still_fits() {
        let long = format!("{}.txt", "ệ".repeat(83));
        let copy = copy_of(&long, false, among(&[]));
        assert!(copy.len() <= LONGEST, "{}", copy.len());
        assert!(copy.ends_with("ệ (Copy).txt"));
    }

    #[test]
    fn judges_names_before_the_disk_does() {
        let judge = |name: &str| judge(name, "old", false, among(&["old", "used"]));
        assert_eq!(judge("new"), Verdict::Fine);
        assert_eq!(judge("old"), Verdict::Fine);
        assert_eq!(judge("  "), Verdict::Empty);
        assert_eq!(judge("used"), Verdict::Bad("A file with that name already exists."));
        assert_eq!(judge("a/b"), Verdict::Bad("File names cannot contain “/”."));
        assert_eq!(judge("."), Verdict::Bad("A file cannot be called “.”."));
        assert_eq!(judge(".."), Verdict::Bad("A file cannot be called “..”."));
        assert_eq!(judge(".x"), Verdict::Hint("Files with “.” at the beginning of their name are hidden."));
        assert_eq!(judge(&"x".repeat(256)), Verdict::Bad("File name is too long."));
        let folder = super::judge("used", "", true, among(&["used"]));
        assert_eq!(folder, Verdict::Bad("A folder with that name already exists."));
    }
}
