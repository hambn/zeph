//! What takes longer than a frame, done on a thread of its own.

use super::ControlApp;
use crate::work::Wake;
use std::sync::mpsc::Sender;

/// Whether it was the one that is waited for, and what to do with it.
pub(super) type Told = (bool, Done);
pub(super) type Done = Box<dyn FnOnce(&mut ControlApp) + Send>;

impl ControlApp {
    /// Do this while the page says `what`, one at a time.
    pub(super) fn later(&mut self, what: &'static str, job: impl FnOnce() -> Done + Send + 'static) {
        if self.busy.is_some() {
            return self.tell("One thing at a time");
        }
        self.busy = Some(what);
        let (out, wake) = (self.done.0.clone(), self.wake.clone());
        let _ = std::thread::Builder::new().name("work".into()).spawn(move || {
            let _ = out.send((true, job()));
            wake();
        });
    }

    /// The same for what nobody waits for.
    pub(super) fn aside(&self, job: impl FnOnce() -> Done + Send + 'static) {
        let (out, wake) = (self.done.0.clone(), self.wake.clone());
        let _ = std::thread::Builder::new().name("look".into()).spawn(move || {
            let _ = out.send((false, job()));
            wake();
        });
    }

    /// For what tells more than once how far it is.
    pub(super) fn teller(&self) -> (Sender<Told>, Wake) {
        (self.done.0.clone(), self.wake.clone())
    }

    /// Take in what other threads finished.
    pub fn finish(&mut self) {
        for (waited, d) in self.done.1.try_iter().collect::<Vec<_>>() {
            if waited {
                self.busy = None;
            }
            d(self);
            self.dirty = true;
        }
    }
}
