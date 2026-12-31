#[cfg(feature = "nhip")]
mod kept {
    use std::{cell::RefCell, collections::HashMap, time::Instant};

    thread_local! {
        static LAST: RefCell<HashMap<usize, Instant>> = RefCell::default();
    }

    pub fn note(what: &str, id: usize, began: Instant, moving: bool) {
        let work = began.elapsed().as_micros();
        let last = LAST.with_borrow_mut(|last| if moving { last.insert(id, began) } else { last.remove(&id) });
        let gap = last.map_or(0, |last| (began - last).as_micros());
        eprintln!("nhip {what} {id} {gap} {work}");
    }
}

#[cfg(feature = "nhip")]
pub(super) use kept::note;

#[cfg(not(feature = "nhip"))]
pub(super) fn note(_: &str, _: usize, _: std::time::Instant, _: bool) {}
