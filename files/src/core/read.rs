use super::{
    facts::Facts,
    order::Order,
    search::{self, Query},
    trash::Bin,
};
use gtk::{gio, glib, prelude::*};
use std::time::{Duration, Instant};

const FIRST: Duration = Duration::from_millis(120);
const LATER: Duration = Duration::from_millis(400);

#[derive(Clone)]
pub enum Source {
    Folder(gio::File),
    Files(Vec<(gio::File, i64)>),
    Trash(Bin),
    Search { root: gio::File, query: Query },
}

#[derive(Default)]
pub struct Detail {
    pub uri: String,
    pub count: Option<u32>,
    pub kind: Option<(String, Vec<String>)>,
}

pub enum News {
    Found(Vec<Facts>),
    Detail(Vec<Detail>),
    End(Option<glib::Error>),
}

pub fn read(source: &Source, (hidden, order): (bool, Order), cancel: &gio::Cancellable, tell: &mut dyn FnMut(News)) {
    let mut details = Vec::new();
    let mut found = |mut some: Vec<Facts>| {
        some.sort_by(|a, b| order.compare(a, b));
        details.extend(some.iter().filter(|facts| facts.folder || facts.vague()).cloned());
        tell(News::Found(some));
    };
    let error = match source {
        Source::Folder(folder) => list(folder, cancel, &mut found).err(),
        Source::Files(files) => {
            found(files.iter().filter_map(|(file, stamp)| recalled(file, *stamp)).collect());
            None
        }
        Source::Trash(bin) => {
            found(trashed(bin));
            None
        }
        Source::Search { root, query } => {
            search::walk(root, query, cancel, found);
            None
        }
    };
    tell(News::End(error));
    let mut ready = Vec::new();
    let mut last = Instant::now();
    for facts in details {
        if cancel.is_cancelled() {
            return;
        }
        ready.extend(look_closer(&facts, hidden));
        if last.elapsed() > FIRST {
            tell(News::Detail(std::mem::take(&mut ready)));
            last = Instant::now();
        }
    }
    if !ready.is_empty() {
        tell(News::Detail(ready));
    }
}

fn list(folder: &gio::File, cancel: &gio::Cancellable, found: &mut dyn FnMut(Vec<Facts>)) -> Result<(), glib::Error> {
    let items = folder.enumerate_children(super::facts::WANTED, gio::FileQueryInfoFlags::NONE, Some(cancel))?;
    let mut ready = Vec::new();
    let (mut last, mut wait) = (Instant::now(), FIRST);
    for info in items {
        let info = info?;
        ready.push(Facts::read(folder.child(info.name()), &info));
        if last.elapsed() > wait {
            found(std::mem::take(&mut ready));
            (last, wait) = (Instant::now(), LATER);
        }
    }
    found(ready);
    Ok(())
}

fn near(file: &gio::File) -> String {
    let Some(folder) = file.parent() else { return String::new() };
    let name = folder.parse_name().to_string();
    let home = glib::home_dir().to_string_lossy().into_owned();
    match name.strip_prefix(&home).filter(|rest| rest.is_empty() || rest.starts_with('/')) {
        Some(rest) => format!("~{rest}"),
        None => name,
    }
}

fn recalled(file: &gio::File, stamp: i64) -> Option<Facts> {
    Facts::ask(file).map(|facts| Facts { stamp, place: near(file), hidden: false, ..facts })
}

pub fn trashed(bin: &Bin) -> Vec<Facts> {
    let items = bin.items().into_iter().filter_map(|item| {
        let facts = Facts::ask(&gio::File::for_path(&item.kept.file))?;
        let name =
            item.origin.file_name().map_or_else(|| facts.name.clone(), |name| name.to_string_lossy().into_owned());
        Some(Facts {
            key: glib::FilenameCollationKey::from(&name),
            hidden: false,
            name,
            stamp: item.when,
            kept: Some(item.kept),
            origin: Some(item.origin),
            ..facts
        })
    });
    items.collect()
}

pub fn look_closer(facts: &Facts, hidden: bool) -> Option<Detail> {
    let uri = facts.file.uri().to_string();
    if facts.folder {
        let inside = std::fs::read_dir(facts.file.path()?).ok()?.flatten();
        let seen = inside.filter(|entry| hidden || !entry.file_name().as_encoded_bytes().starts_with(b"."));
        return Some(Detail { uri, count: u32::try_from(seen.count()).ok(), kind: None });
    }
    let info = facts.file.query_info(
        "standard::content-type,standard::icon",
        gio::FileQueryInfoFlags::NONE,
        gio::Cancellable::NONE,
    );
    let info = info.ok()?;
    let icon = info.icon().and_downcast::<gio::ThemedIcon>()?;
    let icons = icon.names().iter().map(ToString::to_string).collect();
    Some(Detail { uri, count: None, kind: Some((info.content_type()?.into(), icons)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{order::By, scratch::Scratch};

    const BY_NAME: Order = Order { by: By::Name, back: false, folders_first: false };

    fn all(source: &Source, hidden: bool) -> (Vec<Facts>, Vec<Detail>, Option<glib::Error>) {
        let (mut facts, mut details, mut error) = (vec![], vec![], None);
        read(source, (hidden, BY_NAME), &gio::Cancellable::new(), &mut |news| match news {
            News::Found(some) => facts.extend(some),
            News::Detail(some) => details.extend(some),
            News::End(end) => error = end,
        });
        facts.sort_by(|a, b| a.name.cmp(&b.name));
        (facts, details, error)
    }

    #[test]
    fn lists_a_folder_and_counts_what_is_inside() {
        let scratch = Scratch::new();
        scratch.write("in/dir/a", "x");
        scratch.write("in/dir/.b", "x");
        scratch.write("in/script", "#!/bin/sh\necho hi\n");
        scratch.write("in/.dot", "x");
        let (facts, details, error) = all(&Source::Folder(scratch.gio("in")), false);
        assert!(error.is_none());
        assert_eq!(
            facts.iter().map(|f| (f.name.as_str(), f.hidden)).collect::<Vec<_>>(),
            [(".dot", true), ("dir", false), ("script", false)]
        );
        let of = |name: &str| details.iter().find(|detail| detail.uri.ends_with(name)).unwrap();
        assert_eq!(of("/dir").count, Some(1));
        assert!(of("/script").kind.as_ref().unwrap().0.ends_with("/x-shellscript"));
        let (_, details, _) = all(&Source::Folder(scratch.gio("in")), true);
        assert_eq!(details.iter().find(|detail| detail.uri.ends_with("/dir")).unwrap().count, Some(2));
    }

    #[test]
    fn a_batch_arrives_already_sorted() {
        let scratch = Scratch::new();
        for name in ["b10", "a", "b9", "c"] {
            scratch.write(&format!("in/{name}"), name);
        }
        let names = |order: Order| {
            let mut names = Vec::new();
            read(&Source::Folder(scratch.gio("in")), (false, order), &gio::Cancellable::new(), &mut |news| {
                if let News::Found(some) = news {
                    names.extend(some.into_iter().map(|facts| facts.name));
                }
            });
            names
        };
        assert_eq!(names(BY_NAME), ["a", "b9", "b10", "c"]);
        assert_eq!(names(Order { back: true, ..BY_NAME }), ["c", "b10", "b9", "a"]);
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let scratch = Scratch::new();
        let (_, _, error) = all(&Source::Folder(scratch.gio("nope")), false);
        assert!(error.unwrap().matches(gio::IOErrorEnum::NotFound));
    }

    #[test]
    fn trash_shows_the_old_name_and_recent_skips_missing_files() {
        let scratch = Scratch::new();
        let bin = Bin::at(scratch.at("Trash"), vec![], 1000);
        for text in ["one", "two"] {
            scratch.write("in/a.txt", text);
            bin.put(&scratch.at("in/a.txt")).unwrap();
        }
        let (facts, ..) = all(&Source::Trash(bin), false);
        assert_eq!(facts.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["a.txt", "a.txt"]);
        assert!(facts.iter().all(|f| f.kept.is_some() && f.origin.as_ref() == Some(&scratch.at("in/a.txt"))));
        scratch.write("in/b.txt", "x");
        let files = vec![(scratch.gio("in/b.txt"), 5), (scratch.gio("in/gone"), 6)];
        let (facts, ..) = all(&Source::Files(files), false);
        assert_eq!((facts.len(), facts[0].stamp), (1, 5));
    }
}
