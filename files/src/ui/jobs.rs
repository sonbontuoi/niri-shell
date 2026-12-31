use super::{
    desk::{News, desk},
    fade, questions,
};
use crate::{
    core::{
        format,
        history::{Deed, Step},
    },
    work::{self, Answer, Done, Progress, Question, Reply, Task, Ticket},
};
use adw::prelude::*;
use futures_channel::{mpsc, oneshot};
use gtk::{gio, glib};
use niri_shell_tongue::say;
use std::{
    cell::Cell,
    rc::Rc,
    sync::{Arc, Mutex, mpsc as line},
    time::{Duration, Instant},
};

const TICK: Duration = Duration::from_millis(120);
const PATIENCE: Duration = Duration::from_millis(500);

pub struct Job {
    title: String,
    ticket: Arc<Ticket>,
    start: Instant,
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    New,
    Undo,
    Redo,
}

fn many(files: &[gio::File]) -> String {
    match files {
        [one] => format!("“{}”", work::title(one)),
        more => say!("{} items", more.len()),
    }
}

fn describe(task: &Task) -> (String, &'static str) {
    match task {
        Task::Copy { files, into } => (say!("Copying {} to “{}”", many(files), work::title(into)), say!("Copy")),
        Task::Move { files, into } => (say!("Moving {} to “{}”", many(files), work::title(into)), say!("Move")),
        Task::Link { files, .. } => (say!("Linking {}", many(files)), say!("Create Link")),
        Task::Trash(files) => (say!("Trashing {}", many(files)), say!("Move to Trash")),
        Task::Delete(files) => (say!("Deleting {}", many(files)), say!("Delete")),
        Task::Restore(items) => (say!("Restoring {}", format::items(items.len() as u32)), say!("Restore From Trash")),
        Task::Make { from: None, .. } => (say!("Creating a folder").into(), say!("Create Folder")),
        Task::Make { .. } => (say!("Creating a document").into(), say!("Create Document")),
        Task::Rename(_) => (say!("Renaming").into(), say!("Rename")),
        Task::Pack { target, .. } => (say!("Compressing into “{}”", work::title(target)), say!("Compress")),
        Task::Unpack { files, .. } => (say!("Extracting {}", many(files)), say!("Extract")),
        Task::Revert(_) => (say!("Working").into(), say!("Undo")),
    }
}

pub fn start(task: Task) {
    glib::spawn_future_local(run(task));
}

pub async fn run(task: Task) -> bool {
    let (title, label) = describe(&task);
    let trashing = matches!(task, Task::Trash(_));
    let done = perform(task, title).await;
    let whole = done.trouble.is_none() && !done.stopped && done.refused.is_empty();
    settle(done, label.into(), Way::New, trashing).await;
    whole
}

pub fn undo(back: bool) {
    let deed = if back { desk().history.borrow_mut().undo() } else { desk().history.borrow_mut().redo() };
    let Some(deed) = deed else { return };
    desk().tell(News::History);
    desk().windows.borrow().iter().for_each(|win| win.drop_toasts());
    glib::spawn_future_local(async move {
        let title = if back { say!("Undoing: {}", deed.label) } else { say!("Redoing: {}", deed.label) };
        let done = perform(Task::Revert(deed.steps.clone()), title).await;
        if done.steps.is_empty() {
            let mut history = desk().history.borrow().clone();
            if back {
                history.redone(deed)
            } else {
                history.undone(deed)
            }
            desk().history.replace(history);
            settle(Done { steps: vec![], ..done }, String::new(), Way::New, false).await;
        } else {
            settle(done, deed.label, if back { Way::Undo } else { Way::Redo }, false).await;
        }
    });
}

async fn perform(task: Task, title: String) -> Done {
    let desk = desk();
    let _open = desk.app.hold();
    let (send, mut asked) = mpsc::unbounded::<(Question, line::Sender<Reply>)>();
    let ask = move |question| {
        let (reply, answer) = line::channel();
        let stop = Reply { answer: Answer::Stop, all: false };
        if send.unbounded_send((question, reply)).is_err() {
            return stop;
        }
        answer.recv().unwrap_or(stop)
    };
    let ticket = Arc::new(Ticket {
        cancel: gio::Cancellable::new(),
        progress: Mutex::default(),
        bin: desk.bin(),
        ask: Box::new(ask),
    });
    let job = Rc::new(Job { title, ticket: ticket.clone(), start: Instant::now() });
    desk.jobs.borrow_mut().push(job.clone());
    desk.tell(News::Jobs);
    let questions = glib::spawn_future_local(async move {
        while let Ok((question, reply)) = asked.recv().await {
            let _ = reply.send(questions::ask(question).await);
        }
    });
    let (finish, finished) = oneshot::channel();
    std::thread::spawn(move || drop(finish.send(work::run(task, &ticket))));
    let done = finished
        .await
        .unwrap_or_else(|_| Done { trouble: Some(say!("The job was cut short").into()), ..Done::default() });
    questions.abort();
    desk.jobs.borrow_mut().retain(|kept| !Rc::ptr_eq(kept, &job));
    desk.tell(News::Jobs);
    done
}

async fn settle(done: Done, label: String, way: Way, trashing: bool) {
    let desk = desk();
    let mut starred = false;
    for step in &done.steps {
        if let Step::Moved { from, to } = step {
            starred |= desk.stars.borrow_mut().moved(from, to);
        }
    }
    if starred {
        desk.tell(News::Stars);
    }
    let made: Vec<gio::File> = done
        .steps
        .iter()
        .filter_map(|step| match step {
            Step::Present(file) | Step::Moved { to: file, .. } => Some(file.clone()),
            Step::Absent { .. } => None,
        })
        .collect();
    for win in desk.windows.borrow().iter() {
        let Some(view) = win.view() else { continue };
        let here: Vec<gio::File> = match view.folder() {
            Some(folder) => made.iter().filter(|file| file.has_parent(Some(&folder))).cloned().collect(),
            None => vec![],
        };
        if !here.is_empty() {
            view.choose(&here);
        }
    }
    let gone: Vec<gio::File> = done
        .steps
        .iter()
        .filter_map(|step| match step {
            Step::Absent { file, .. } => Some(file.clone()),
            _ => None,
        })
        .collect();
    let deed = Deed { label, steps: done.steps };
    match way {
        Way::New => desk.history.borrow_mut().add(deed),
        Way::Undo => desk.history.borrow_mut().undone(deed),
        Way::Redo => desk.history.borrow_mut().redone(deed),
    }
    desk.tell(News::History);
    if trashing
        && !gone.is_empty()
        && let Some(win) = desk.active()
    {
        win.toast_undo(&say!("{} moved to trash", many(&gone)));
    }
    if let Some(trouble) = done.trouble {
        questions::fail(say!("Something Went Wrong"), &trouble);
    }
    if !done.refused.is_empty() && !done.stopped && questions::no_trash(&many(&done.refused)).await {
        Box::pin(run(Task::Delete(done.refused))).await;
    }
}

fn share(progress: &Progress) -> f64 {
    let part = |now: u64, all: u64| (now as f64 / all.max(1) as f64).min(1.0);
    if progress.total_bytes > 0 {
        part(progress.bytes, progress.total_bytes)
    } else {
        part(progress.files, progress.total_files)
    }
}

fn detail(progress: &Progress, start: Instant) -> String {
    let spent = start.elapsed().as_secs_f64();
    let share = share(progress);
    let left = || format::left((spent * (1.0 - share) / share).round() as u64);
    let sizes = || format!("{} / {}", glib::format_size(progress.bytes), glib::format_size(progress.total_bytes));
    match (progress.total_bytes, progress.total_files) {
        (0, 0) => progress.name.clone(),
        (0, all) => format!("{} / {all}", progress.files),
        _ if share > 0.02 && spent > 2.0 => format!("{} — {}", sizes(), left()),
        _ => sizes(),
    }
}

fn row(job: &Rc<Job>) -> (gtk::Widget, impl Fn() + 'static) {
    let label = |classes: &[&str]| {
        let label = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).hexpand(true);
        label.css_classes(classes.to_vec()).build()
    };
    let (title, words) = (label(&[]), label(&["caption", "dim-label", "numeric"]));
    title.set_text(&job.title);
    let bar = gtk::ProgressBar::builder().hexpand(true).valign(gtk::Align::Center).build();
    let stop = gtk::Button::builder().icon_name("window-close-symbolic").tooltip_text(say!("Cancel")).build();
    stop.set_css_classes(&["flat", "circular"]);
    stop.set_valign(gtk::Align::Center);
    let ticket = job.ticket.clone();
    stop.connect_clicked(move |stop| {
        ticket.cancel.cancel();
        stop.set_sensitive(false);
    });
    let grid = gtk::Grid::builder().column_spacing(8).row_spacing(4).width_request(300).build();
    grid.attach(&title, 0, 0, 1, 1);
    grid.attach(&bar, 0, 1, 1, 1);
    grid.attach(&stop, 1, 0, 1, 2);
    grid.attach(&words, 0, 2, 2, 1);
    let job = job.clone();
    let tick = move || {
        let progress = job.ticket.progress.lock().map(|progress| progress.clone()).unwrap_or_default();
        if progress.total_bytes + progress.total_files == 0 {
            bar.pulse()
        } else {
            bar.set_fraction(share(&progress))
        }
        words.set_text(&detail(&progress, job.start));
    };
    tick();
    (grid.upcast(), tick)
}

pub fn panel() -> gtk::Widget {
    let bar = gtk::ProgressBar::builder().hexpand(true).build();
    let title = gtk::Label::builder()
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .label(say!("File Operations"))
        .build();
    let face = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
    face.append(&title);
    face.append(&bar);
    let rows = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).css_classes(["jobs"]).build();
    let popover = gtk::Popover::builder().child(&rows).build();
    let button = gtk::MenuButton::builder().child(&face).popover(&popover).css_classes(["flat", "jobs-button"]);
    let button = button.direction(gtk::ArrowType::Up).tooltip_text(say!("Show File Operations")).build();
    let revealer =
        gtk::Revealer::builder().child(&button).transition_type(gtk::RevealerTransitionType::SlideUp).build();
    let ticking = Rc::new(Cell::new(false));
    type Line = (Rc<Job>, gtk::Widget, Box<dyn Fn()>);
    let lines: Rc<std::cell::RefCell<Vec<Line>>> = Rc::default();
    let weak = revealer.downgrade();
    let tick = Rc::new(move || {
        let Some(revealer) = weak.upgrade() else { return false };
        let jobs = desk().jobs.borrow().clone();
        let old: Vec<Rc<Job>> = jobs.iter().filter(|job| job.start.elapsed() > PATIENCE).cloned().collect();
        revealer.set_reveal_child(!old.is_empty());
        if old.is_empty() {
            popover.popdown();
        }
        lines.borrow_mut().retain(|(job, widget, _)| {
            let stays = old.iter().any(|kept| Rc::ptr_eq(kept, job));
            if !stays && !old.is_empty() {
                let (rows, gone) = (rows.clone(), widget.clone());
                fade::fade_out(widget, move || rows.remove(&gone));
            } else if !stays {
                rows.remove(widget);
            }
            stays
        });
        for job in &old {
            if !lines.borrow().iter().any(|(kept, ..)| Rc::ptr_eq(kept, job)) {
                let (widget, tick) = row(job);
                rows.append(&widget);
                fade::fade_in(&widget);
                lines.borrow_mut().push((job.clone(), widget, Box::new(tick)));
            }
        }
        lines.borrow().iter().for_each(|(.., tick)| tick());
        let all: Vec<Progress> = old.iter().filter_map(|job| Some(job.ticket.progress.lock().ok()?.clone())).collect();
        if !all.is_empty() {
            let blind = all.iter().all(|progress| progress.total_bytes + progress.total_files == 0);
            if blind {
                bar.pulse()
            } else {
                bar.set_fraction(all.iter().map(share).sum::<f64>() / all.len() as f64)
            }
            title.set_text(&if old.len() == 1 { old[0].title.clone() } else { say!("{} File Operations", old.len()) });
        }
        !jobs.is_empty()
    });
    desk().hear({
        let weak = revealer.downgrade();
        move |news| {
            if weak.upgrade().is_none() {
                return false;
            }
            if news == News::Jobs && !ticking.replace(true) {
                let (tick, ticking) = (tick.clone(), ticking.clone());
                glib::timeout_add_local(TICK, move || {
                    if tick() {
                        return glib::ControlFlow::Continue;
                    }
                    ticking.set(false);
                    glib::ControlFlow::Break
                });
            }
            true
        }
    });
    revealer.upcast()
}
