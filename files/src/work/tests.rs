use super::*;
use crate::core::scratch::{Scratch, path};
use gtk::glib;
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

fn ticket(scratch: &Scratch, answer: Answer, all: bool) -> (Ticket, Arc<AtomicU32>) {
    let asked = Arc::new(AtomicU32::new(0));
    let count = asked.clone();
    let ticket = Ticket {
        cancel: gio::Cancellable::new(),
        progress: Mutex::default(),
        bin: Bin::at(scratch.at("Trash"), vec![], 1000),
        ask: Box::new(move |_| {
            count.fetch_add(1, Ordering::Relaxed);
            Reply { answer, all }
        }),
    };
    (ticket, asked)
}

fn go(scratch: &Scratch, task: Task) -> Done {
    let never = |question: Question| -> Reply { panic!("asked {question:?}") };
    run(task, &Ticket { ask: Box::new(never), ..ticket(scratch, Answer::Stop, false).0 })
}

fn copy(scratch: &Scratch, names: &[&str], into: &str) -> Task {
    Task::Copy { files: names.iter().map(|name| scratch.gio(name)).collect(), into: scratch.gio(into) }
}

fn shift(scratch: &Scratch, names: &[&str], into: &str) -> Task {
    Task::Move { files: names.iter().map(|name| scratch.gio(name)).collect(), into: scratch.gio(into) }
}

#[test]
fn copies_a_whole_tree_with_links_and_modes() {
    let scratch = Scratch::new();
    scratch.write("in/tree/a.txt", "one");
    scratch.write("in/tree/deep/run.sh", "two");
    scratch.folder("in/tree/empty");
    fs::set_permissions(scratch.at("in/tree/deep/run.sh"), fs::Permissions::from_mode(0o750)).unwrap();
    symlink("a.txt", scratch.at("in/tree/link")).unwrap();
    symlink("nowhere", scratch.at("in/tree/broken")).unwrap();
    scratch.folder("out");
    let done = go(&scratch, copy(&scratch, &["in/tree"], "out"));
    assert_eq!(done.steps, [Step::Present(scratch.gio("out/tree"))]);
    assert_eq!(scratch.read("out/tree/a.txt"), "one");
    assert_eq!(fs::metadata(scratch.at("out/tree/deep/run.sh")).unwrap().mode() & 0o777, 0o750);
    assert_eq!(fs::read_link(scratch.at("out/tree/link")).unwrap().to_str(), Some("a.txt"));
    assert_eq!(fs::read_link(scratch.at("out/tree/broken")).unwrap().to_str(), Some("nowhere"));
    assert!(scratch.has("out/tree/empty") && scratch.has("in/tree/a.txt"));
}

#[test]
fn copying_in_place_makes_a_numbered_copy() {
    let scratch = Scratch::new();
    scratch.write("in/a.txt", "one");
    go(&scratch, copy(&scratch, &["in/a.txt"], "in"));
    go(&scratch, copy(&scratch, &["in/a.txt"], "in"));
    assert_eq!(scratch.names("in"), ["a (Copy 2).txt", "a (Copy).txt", "a.txt"]);
}

#[test]
fn a_clash_does_what_the_user_picked() {
    for (answer, there, names) in [
        (Answer::Replace, "new", vec!["a.txt"]),
        (Answer::KeepBoth, "old", vec!["a (1).txt", "a.txt"]),
        (Answer::Skip, "old", vec!["a.txt"]),
        (Answer::Stop, "old", vec!["a.txt"]),
    ] {
        let scratch = Scratch::new();
        scratch.write("in/a.txt", "new");
        scratch.write("out/a.txt", "old");
        let (ticket, asked) = ticket(&scratch, answer, false);
        let done = run(copy(&scratch, &["in/a.txt"], "out"), &ticket);
        assert_eq!(asked.load(Ordering::Relaxed), 1);
        assert_eq!(
            (scratch.read("out/a.txt").as_str(), scratch.names("out")),
            (there, names.iter().map(ToString::to_string).collect()),
            "{answer:?}"
        );
        assert_eq!(done.stopped, answer == Answer::Stop);
        assert_eq!(scratch.read("in/a.txt"), "new");
    }
}

#[test]
fn for_all_asks_only_once() {
    let scratch = Scratch::new();
    for name in ["a", "b", "c"] {
        scratch.write(&format!("in/{name}"), "new");
        scratch.write(&format!("out/{name}"), "old");
    }
    let (ticket, asked) = ticket(&scratch, Answer::Replace, true);
    run(copy(&scratch, &["in/a", "in/b", "in/c"], "out"), &ticket);
    assert_eq!(asked.load(Ordering::Relaxed), 1);
    assert_eq!((scratch.read("out/a"), scratch.read("out/c")), ("new".into(), "new".into()));
}

#[test]
fn replacing_a_folder_merges_and_keeps_what_was_there() {
    let scratch = Scratch::new();
    scratch.write("in/dir/a.txt", "new");
    scratch.write("in/dir/sub/new.txt", "new");
    scratch.write("out/dir/a.txt", "old");
    scratch.write("out/dir/mine.txt", "mine");
    let (ticket, _) = ticket(&scratch, Answer::Replace, true);
    run(copy(&scratch, &["in/dir"], "out"), &ticket);
    assert_eq!(scratch.names("out/dir"), ["a.txt", "mine.txt", "sub"]);
    assert_eq!((scratch.read("out/dir/a.txt"), scratch.read("out/dir/mine.txt")), ("new".into(), "mine".into()));
}

#[test]
fn a_file_never_replaces_a_folder() {
    let scratch = Scratch::new();
    scratch.write("in/x", "file");
    scratch.write("out/x/keep.txt", "keep");
    let (ticket, _) = ticket(&scratch, Answer::Replace, true);
    run(copy(&scratch, &["in/x"], "out"), &ticket);
    assert_eq!(scratch.read("out/x/keep.txt"), "keep");
    assert_eq!(scratch.read("out/x (1)"), "file");
}

#[test]
fn a_folder_cannot_go_into_itself() {
    let scratch = Scratch::new();
    scratch.write("in/dir/sub/a.txt", "one");
    for task in [copy(&scratch, &["in/dir"], "in/dir/sub"), shift(&scratch, &["in/dir"], "in/dir")] {
        let (ticket, asked) = ticket(&scratch, Answer::Skip, false);
        let done = run(task, &ticket);
        assert!(done.steps.is_empty() && asked.load(Ordering::Relaxed) == 1);
        assert_eq!((scratch.names("in/dir"), scratch.names("in/dir/sub")), (vec!["sub".into()], vec!["a.txt".into()]));
    }
}

#[test]
fn moving_leaves_nothing_behind_and_moving_in_place_does_nothing() {
    let scratch = Scratch::new();
    scratch.write("in/dir/a.txt", "one");
    scratch.folder("out");
    let done = go(&scratch, shift(&scratch, &["in/dir"], "out"));
    assert_eq!(done.steps, [Step::Moved { from: scratch.gio("in/dir"), to: scratch.gio("out/dir") }]);
    assert!(scratch.names("in").is_empty() && scratch.read("out/dir/a.txt") == "one");
    assert!(go(&scratch, shift(&scratch, &["out/dir"], "out")).steps.is_empty());
    assert_eq!(scratch.names("out"), ["dir"]);
}

#[test]
fn moving_with_a_skipped_file_keeps_that_file() {
    let scratch = Scratch::new();
    scratch.write("in/dir/a.txt", "new");
    scratch.write("in/dir/b.txt", "new");
    scratch.write("out/dir/a.txt", "old");
    let ask = |question: Question| match question {
        Question::Clash { from, .. } if from.folder => Reply { answer: Answer::Replace, all: false },
        _ => Reply { answer: Answer::Skip, all: false },
    };
    let ticket = Ticket { ask: Box::new(ask), ..ticket(&scratch, Answer::Stop, false).0 };
    run(shift(&scratch, &["in/dir"], "out"), &ticket);
    assert_eq!(scratch.names("in/dir"), ["a.txt"]);
    assert_eq!((scratch.read("out/dir/a.txt"), scratch.read("out/dir/b.txt")), ("old".into(), "new".into()));
}

#[test]
fn moving_to_another_drive_copies_then_removes() {
    let far = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target");
    let scratch = Scratch::new();
    if fs::metadata(&far).map(|meta| meta.dev()).ok() == fs::metadata(&scratch.0).map(|meta| meta.dev()).ok() {
        return;
    }
    let other = Scratch(far.canonicalize().unwrap().join(format!("nsf-xa-{}", std::process::id())));
    fs::create_dir_all(&other.0).unwrap();
    scratch.write("in/dir/deep/a.txt", "one");
    symlink("deep", scratch.at("in/dir/link")).unwrap();
    let files = vec![scratch.gio("in/dir")];
    let done = go(&scratch, Task::Move { files, into: gio::File::for_path(&other.0) });
    assert_eq!(done.steps, [Step::Moved { from: scratch.gio("in/dir"), to: other.gio("dir") }]);
    assert!(!scratch.has("in/dir") && other.read("dir/deep/a.txt") == "one");
    assert!(fs::symlink_metadata(other.at("dir/link")).unwrap().is_symlink());
}

#[test]
fn deleting_does_not_follow_links() {
    let scratch = Scratch::new();
    scratch.write("keep/a.txt", "keep");
    scratch.write("in/dir/sub/b.txt", "bye");
    symlink(scratch.at("keep"), scratch.at("in/dir/link")).unwrap();
    let done = go(&scratch, Task::Delete(vec![scratch.gio("in/dir")]));
    assert!(done.steps.is_empty() && done.trouble.is_none());
    assert!(scratch.names("in").is_empty());
    assert_eq!(scratch.read("keep/a.txt"), "keep");
}

#[test]
fn trash_undo_and_redo() {
    let scratch = Scratch::new();
    scratch.write("in/a.txt", "one");
    let trashed = go(&scratch, Task::Trash(vec![scratch.gio("in/a.txt")]));
    assert!(!scratch.has("in/a.txt"));
    let back = go(&scratch, Task::Revert(trashed.steps));
    assert_eq!(scratch.read("in/a.txt"), "one");
    let again = go(&scratch, Task::Revert(back.steps));
    assert!(!scratch.has("in/a.txt") && matches!(again.steps[..], [Step::Absent { .. }]));
}

#[test]
fn undoing_a_copy_keeps_the_copy_in_the_trash() {
    let scratch = Scratch::new();
    scratch.write("in/a.txt", "one");
    scratch.folder("out");
    let done = go(&scratch, copy(&scratch, &["in/a.txt"], "out"));
    fs::write(scratch.at("out/a.txt"), "edited since").unwrap();
    let undone = go(&scratch, Task::Revert(done.steps));
    assert!(!scratch.has("out/a.txt") && scratch.read("in/a.txt") == "one");
    go(&scratch, Task::Revert(undone.steps));
    assert_eq!(scratch.read("out/a.txt"), "edited since");
}

#[test]
fn undoing_a_move_never_overwrites() {
    let scratch = Scratch::new();
    scratch.write("in/a.txt", "one");
    scratch.folder("out");
    let done = go(&scratch, shift(&scratch, &["in/a.txt"], "out"));
    scratch.write("in/a.txt", "someone else");
    let undone = go(&scratch, Task::Revert(done.steps.clone()));
    assert!(undone.trouble.is_some());
    assert_eq!((scratch.read("in/a.txt"), scratch.read("out/a.txt")), ("someone else".into(), "one".into()));
    fs::remove_file(scratch.at("in/a.txt")).unwrap();
    go(&scratch, Task::Revert(done.steps));
    assert_eq!(scratch.read("in/a.txt"), "one");
}

#[test]
fn restoring_from_the_trash_picks_a_free_name() {
    let scratch = Scratch::new();
    scratch.write("in/a.txt", "old");
    let done = go(&scratch, Task::Trash(vec![scratch.gio("in/a.txt")]));
    scratch.write("in/a.txt", "new");
    let [Step::Absent { file, kept }] = &done.steps[..] else { panic!() };
    let back = go(&scratch, Task::Restore(vec![(kept.clone(), path(file))]));
    assert_eq!(back.steps, [Step::Present(scratch.gio("in/a (1).txt"))]);
    assert_eq!((scratch.read("in/a.txt"), scratch.read("in/a (1).txt")), ("new".into(), "old".into()));
}

#[test]
fn files_the_trash_cannot_take_are_handed_back() {
    let scratch = Scratch::new();
    scratch.write("Trash/files/a", "x");
    let done = go(&scratch, Task::Trash(vec![scratch.gio("Trash")]));
    assert!(done.refused.len() == 1 && done.refused[0].equal(&scratch.gio("Trash")));
}

#[test]
fn swapping_names_works_both_ways() {
    let scratch = Scratch::new();
    scratch.write("in/a", "A");
    scratch.write("in/b", "B");
    let pairs = vec![(scratch.gio("in/a"), "b".into()), (scratch.gio("in/b"), "a".into())];
    let done = go(&scratch, Task::Rename(pairs));
    assert_eq!((scratch.read("in/a"), scratch.read("in/b")), ("B".into(), "A".into()));
    go(&scratch, Task::Revert(done.steps));
    assert_eq!((scratch.read("in/a"), scratch.read("in/b")), ("A".into(), "B".into()));
    assert_eq!(scratch.names("in"), ["a", "b"]);
}

#[test]
fn renaming_onto_another_file_is_refused() {
    let scratch = Scratch::new();
    scratch.write("in/a", "A");
    scratch.write("in/b", "B");
    let done = go(&scratch, Task::Rename(vec![(scratch.gio("in/a"), "b".into())]));
    assert!(done.trouble.is_some() && done.steps.is_empty());
    assert_eq!((scratch.read("in/a"), scratch.read("in/b")), ("A".into(), "B".into()));
}

#[test]
fn makes_folders_and_documents() {
    let scratch = Scratch::new();
    scratch.write("Templates/Letter.odt", "Dear");
    let make = |name: &str, from| go(&scratch, Task::Make { into: scratch.gio(""), name: name.into(), from });
    assert_eq!(make("New", None).steps, [Step::Present(scratch.gio("New"))]);
    assert!(scratch.at("New").is_dir());
    assert!(make("New", None).trouble.is_some());
    make("Mine.odt", Some(scratch.gio("Templates/Letter.odt")));
    assert_eq!(scratch.read("Mine.odt"), "Dear");
}

#[test]
fn links_point_at_the_original() {
    let scratch = Scratch::new();
    scratch.write("in/a.txt", "one");
    let link = || Task::Link { files: vec![scratch.gio("in/a.txt")], into: scratch.gio("in") };
    go(&scratch, link());
    go(&scratch, link());
    assert_eq!(scratch.names("in"), ["Link to a (1).txt", "Link to a.txt", "a.txt"]);
    assert_eq!(fs::read_link(scratch.at("in/Link to a.txt")).unwrap(), scratch.at("in/a.txt"));
}

#[test]
fn an_unreadable_file_is_reported_and_the_rest_goes_on() {
    let scratch = Scratch::new();
    for name in ["a", "b", "c"] {
        scratch.write(&format!("in/{name}"), name);
    }
    fs::set_permissions(scratch.at("in/b"), fs::Permissions::from_mode(0)).unwrap();
    if fs::read(scratch.at("in/b")).is_ok() {
        return;
    }
    scratch.folder("out");
    let (ticket, asked) = ticket(&scratch, Answer::Skip, false);
    let done = run(copy(&scratch, &["in/a", "in/b", "in/c"], "out"), &ticket);
    assert_eq!((asked.load(Ordering::Relaxed), done.steps.len()), (1, 2));
    assert_eq!(scratch.names("out"), ["a", "c"]);
}

#[test]
fn cancelling_leaves_no_half_file() {
    let scratch = Scratch::new();
    let big = 300 << 20;
    scratch.folder("out");
    scratch.folder("in");
    fs::File::create(scratch.at("in/big")).unwrap().set_len(big).unwrap();
    let (ticket, _) = ticket(&scratch, Answer::Stop, false);
    let done = std::thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..5000 {
                if ticket.progress.lock().unwrap().bytes > 0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            ticket.cancel.cancel();
        });
        run(copy(&scratch, &["in/big"], "out"), &ticket)
    });
    match fs::metadata(scratch.at("out/big")) {
        Ok(meta) => assert_eq!(meta.len(), big),
        Err(_) => assert!(done.stopped),
    }
    assert!(scratch.has("in/big"));
}

#[test]
fn a_cancelled_ticket_changes_nothing() {
    let scratch = Scratch::new();
    scratch.write("in/a", "A");
    scratch.folder("out");
    for task in [
        copy(&scratch, &["in/a"], "out"),
        shift(&scratch, &["in/a"], "out"),
        Task::Delete(vec![scratch.gio("in/a")]),
        Task::Trash(vec![scratch.gio("in/a")]),
    ] {
        let (ticket, _) = ticket(&scratch, Answer::Skip, false);
        ticket.cancel.cancel();
        assert!(run(task, &ticket).stopped);
        assert_eq!((scratch.names("in"), scratch.names("out")), (vec!["a".into()], vec![]));
    }
}

#[test]
fn progress_reaches_the_end() {
    let scratch = Scratch::new();
    scratch.write("in/dir/a", "12345");
    scratch.write("in/dir/b", "123");
    scratch.folder("out");
    let (ticket, _) = ticket(&scratch, Answer::Stop, false);
    run(copy(&scratch, &["in/dir"], "out"), &ticket);
    let progress = ticket.progress.lock().unwrap().clone();
    assert_eq!((progress.bytes, progress.total_bytes), (8, 8));
    assert_eq!(progress.files, progress.total_files);
}

#[test]
fn packs_and_unpacks_as_tasks() {
    let scratch = Scratch::new();
    scratch.write("in/a.txt", "one");
    scratch.write("in/b.txt", "two");
    let files = vec![scratch.gio("in/a.txt"), scratch.gio("in/b.txt")];
    let done = go(&scratch, Task::Pack { files, target: scratch.gio("in/both.zip") });
    assert_eq!(done.steps, [Step::Present(scratch.gio("in/both.zip"))]);
    let done = go(&scratch, Task::Unpack { files: vec![scratch.gio("in/both.zip")], into: scratch.gio("in") });
    assert_eq!(done.steps, [Step::Present(scratch.gio("in/both"))]);
    assert_eq!(scratch.names("in/both"), ["a.txt", "b.txt"]);
    let _ = glib::home_dir();
}

#[test]
fn home_and_all_that_holds_it_are_precious() {
    let scratch = Scratch::new();
    scratch.folder("top/home/me/work");
    scratch.folder("top/other");
    symlink(scratch.at("top/home"), scratch.at("top/way")).unwrap();
    let home = scratch.at("top/way/me");
    let precious = |name: &str| transfer::is_precious(&scratch.gio(name), &home);
    assert!(precious("top/home/me") && precious("top/home") && precious("top") && precious("top/way/me"));
    assert!(!precious("top/home/me/work") && !precious("top/other") && !precious("top/way"));
    assert!(transfer::is_precious(&gio::File::for_path("/"), &home));
}
