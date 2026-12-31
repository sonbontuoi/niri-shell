use super::{Secret, paint::Button};
use crate::{anim::Spring, caret::Caret, flip::Swing};
use niri_shell_tongue::say;
use std::sync::{Arc, mpsc};

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Verdict {
    Accepted,
    Rejected,
    Said(String),
    Unavailable,
}

pub(crate) trait Check: Send + Sync + 'static {
    fn check(&self, secret: Secret) -> Verdict;
    fn cancel(&self) {}
    fn may_be_empty(&self) -> bool {
        false
    }
    fn released(&self) -> bool {
        false
    }
}

pub(super) struct Form {
    check: Arc<dyn Check>,
    pending: Option<mpsc::Receiver<Verdict>>,
    passed: bool,
    pub secret: Secret,
    pub reveal: bool,
    pub dots: Vec<Spring>,
    pub error: Spring,
    pub reason: String,
    failed_for: f32,
    pub swing: Swing,
    pub visible: Spring,
    pub caps: Spring,
    pub waiting: Spring,
    pub hint: Spring,
    pub phase: f32,
    pub hover: [Spring; Button::COUNT],
    pub motion: bool,
    pub focused: bool,
    pub ring: Spring,
    pub caret: Caret,
}

impl Form {
    pub fn new(check: Arc<dyn Check>) -> Self {
        Self {
            check,
            pending: None,
            passed: false,
            secret: Secret::default(),
            reveal: false,
            dots: Vec::new(),
            error: Spring::new(0.0, 19.0),
            reason: String::new(),
            failed_for: f32::INFINITY,
            swing: Swing::new(16.0, 21.0),
            visible: Spring::new(0.0, 32.0),
            caps: Spring::new(0.0, 25.0),
            waiting: Spring::new(0.0, 28.0),
            hint: Spring::new(1.0, 32.0),
            phase: 0.0,
            hover: [Spring::new(0.0, 32.0); Button::COUNT],
            motion: true,
            focused: false,
            ring: Spring::new(0.0, 24.0),
            caret: Caret::default(),
        }
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn type_text(&mut self, text: &str) {
        if !self.busy() && !self.swing.is_closing() {
            if !self.reveal {
                self.hide();
            }
            self.secret.push(text);
            self.caret.touch();
            self.failed_for = f32::INFINITY;
        }
    }

    pub fn hide(&mut self) {
        self.reveal = false;
        self.visible.to(0.0);
        self.visible.snap();
    }

    pub fn erase(&mut self) {
        self.secret.clear();
        self.caret.touch();
        self.hide();
        self.failed_for = f32::INFINITY;
    }

    pub fn submit(&mut self) {
        if self.busy() || self.swing.is_closing() {
            return;
        }
        if self.secret.too_long() {
            self.erase();
            self.reason = say!("Password too long. Try again.").into();
            self.failed_for = 0.0;
            return;
        }
        if self.secret.text().is_empty() && !self.check.may_be_empty() {
            return;
        }
        let next = Secret::default();
        if !next.locked {
            self.erase();
            self.receive(Verdict::Unavailable);
            return;
        }
        let secret = std::mem::replace(&mut self.secret, next);
        self.erase();
        let check = self.check.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let _ = std::thread::Builder::new().spawn(move || {
            let _ = tx.send(check.check(secret));
        });
    }

    pub fn cancel(&mut self) {
        self.check.cancel();
        self.pending = None;
        self.passed = false;
        self.erase();
        self.swing.close();
    }

    fn receive(&mut self, verdict: Verdict) {
        self.pending = None;
        self.reason = match verdict {
            Verdict::Accepted => {
                self.passed = true;
                return self.swing.close();
            }
            Verdict::Rejected => say!("Incorrect password. Try again.").into(),
            Verdict::Said(reason) => reason,
            Verdict::Unavailable => say!("Authentication unavailable").into(),
        };
        self.failed_for = 0.0;
    }

    #[cfg(test)]
    pub fn wait(&mut self) {
        let verdict = self.pending.as_ref().unwrap().recv_timeout(std::time::Duration::from_secs(3)).unwrap();
        self.receive(verdict);
    }

    pub fn step(&mut self, dt: f32, motion: bool) -> bool {
        if let Some(result) = self.pending.as_ref().map(mpsc::Receiver::try_recv) {
            match result {
                Ok(verdict) => self.receive(verdict),
                Err(mpsc::TryRecvError::Disconnected) => self.receive(Verdict::Unavailable),
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if !self.swing.is_closing() && self.check.released() {
            self.erase();
            self.receive(Verdict::Accepted);
        }
        self.motion = motion;
        self.failed_for += dt;
        self.phase = if motion { (self.phase + dt * 9.0) % std::f32::consts::TAU } else { 0.0 };
        self.error.to(f32::from(self.failed_for < 2.6));
        self.waiting.to(f32::from(self.busy()));
        self.visible.to(f32::from(self.reveal));
        let count = self.secret.text().chars().count();
        self.hint.to(f32::from(count == 0 && !self.busy()));
        while self.dots.len() < count {
            self.dots.push(Spring::new(0.0, 28.0));
        }
        for (index, dot) in self.dots.iter_mut().enumerate() {
            dot.to(f32::from(index < count));
        }
        let listening = self.focused && !self.swing.is_closing();
        self.ring.to(f32::from(listening));
        let mut moving = self.caret.step(dt, listening && !self.busy(), count as f32, motion);
        moving |= self.swing.step(dt, motion) || (motion && (self.busy() || self.failed_for < 0.45));
        let parts =
            [&mut self.error, &mut self.visible, &mut self.caps, &mut self.waiting, &mut self.hint, &mut self.ring];
        for spring in parts.into_iter().chain(&mut self.dots).chain(&mut self.hover) {
            if !motion {
                spring.snap();
            }
            moving |= spring.step(dt);
        }
        while self.dots.len() > count && self.dots.last().is_some_and(Spring::resting) {
            self.dots.pop();
        }
        moving
    }

    pub fn shake(&self) -> f32 {
        if self.motion && self.failed_for < 0.45 {
            (self.failed_for * 52.0).sin() * 11.0 * (1.0 - self.failed_for / 0.45)
        } else {
            0.0
        }
    }

    pub fn finished(&self) -> bool {
        self.swing.is_gone()
    }

    pub fn accepted(&self) -> bool {
        self.passed
    }
}

impl Drop for Form {
    fn drop(&mut self) {
        if self.busy() {
            self.check.cancel();
        }
    }
}
