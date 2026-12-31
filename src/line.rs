use std::{
    collections::VecDeque,
    future::poll_fn,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::{Context, Poll, Waker},
};

struct Queue<T> {
    waiting: VecDeque<T>,
    reader: Option<Waker>,
}

pub struct Line<T>(Arc<Mutex<Queue<T>>>);

impl<T> Default for Line<T> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Queue { waiting: VecDeque::new(), reader: None })))
    }
}

impl<T> Clone for Line<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Line<T> {
    fn queue(&self) -> MutexGuard<'_, Queue<T>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn send(&self, one: T) {
        let mut queue = self.queue();
        queue.waiting.push_back(one);
        if let Some(reader) = queue.reader.take() {
            reader.wake();
        }
    }

    pub fn poll(&self, cx: &Context<'_>) -> Poll<T> {
        let mut queue = self.queue();
        match queue.waiting.pop_front() {
            Some(one) => Poll::Ready(one),
            None => {
                queue.reader = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }

    pub async fn next(&self) -> T {
        poll_fn(|cx| self.poll(cx)).await
    }
}
