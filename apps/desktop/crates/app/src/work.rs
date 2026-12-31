//! Work that would make the window wait, done on other threads.

use crate::item::Mode;
use crate::launcher::App;
use crate::load;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

/// What a job hands back: a change to the application's state.
pub type Done = Box<dyn FnOnce(&mut App) + Send>;
type Job = Box<dyn FnOnce() -> Option<Done> + Send>;
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Jobs of one kind run in order, and never hold up the other kinds.
#[derive(Clone, Copy)]
pub enum Lane {
    Find,
    Look,
    Slow,
    /// Reading files, which goes on for a while.
    Inside,
}

pub struct Work {
    lanes: [Option<Sender<Job>>; 4],
    done: (Sender<Done>, Receiver<Done>),
    wake: Wake,
    /// Jobs that have to be done before the program may leave.
    left: Arc<AtomicUsize>,
}

/// Held by work on a thread of its own, for as long as it should be waited for.
pub struct Held(Arc<AtomicUsize>);
impl Drop for Held {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Work {
    pub fn new(wake: Wake) -> Work {
        Work { lanes: [const { None }; 4], done: channel(), wake, left: Arc::default() }
    }

    pub fn waker(&self) -> Wake {
        self.wake.clone()
    }

    pub fn run(&mut self, lane: Lane, job: impl FnOnce() -> Option<Done> + Send + 'static) {
        let slot = &mut self.lanes[lane as usize];
        if slot.is_none() {
            let (tx, rx) = channel::<Job>();
            let (out, wake, left) = (self.done.0.clone(), self.wake.clone(), self.left.clone());
            let name = ["find", "look", "slow", "inside"][lane as usize];
            let _ = std::thread::Builder::new().name(name.into()).stack_size(1 << 20).spawn(move || {
                while let Ok(j) = rx.recv() {
                    if let Some(d) = j() {
                        let _ = out.send(d);
                        wake();
                    }
                    left.fetch_sub(1, Ordering::SeqCst);
                }
            });
            *slot = Some(tx);
        }
        if let Some(s) = slot {
            self.left.fetch_add(1, Ordering::SeqCst);
            let _ = match lane {
                Lane::Find | Lane::Inside => s.send(Box::new(load::billed_to(Mode::Files, job))),
                _ => s.send(Box::new(load::billed(job))),
            };
        }
    }

    /// A job that waits for the network, on a thread that ends with it.
    pub fn apart(&mut self, job: impl FnOnce() -> Option<Done> + Send + 'static) {
        let (out, wake) = self.sender();
        let job = load::billed(job);
        let held = self.hold();
        let _ = std::thread::Builder::new().name("far".into()).stack_size(1 << 20).spawn(move || {
            let _held = held;
            if let Some(d) = job() {
                let _ = out.send(d);
                wake();
            }
        });
    }

    /// A way for long jobs to report as they go.
    pub fn sender(&self) -> (Sender<Done>, Wake) {
        (self.done.0.clone(), self.wake.clone())
    }

    pub fn hold(&self) -> Held {
        self.left.fetch_add(1, Ordering::SeqCst);
        Held(self.left.clone())
    }

    /// Whether something that was started is still under way.
    pub fn busy(&self) -> bool {
        self.left.load(Ordering::SeqCst) > 0
    }

    pub fn finished(&self) -> Vec<Done> {
        self.done.1.try_iter().collect()
    }

    /// Drop idle lane senders so background worker threads exit and free their
    /// stacks/arenas while the launcher is closed. Lanes respawn on demand.
    pub fn retire(&mut self) {
        self.lanes = [const { None }; 4];
    }
}
