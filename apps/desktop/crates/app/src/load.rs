//! What Zeph takes of the computer, and which tool takes it: measured
//! while it works, told to the settings window when that asks.

use crate::item::Mode;
use crate::launcher::App;
use crate::tools;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

/// Processor time by tool, in microseconds, and how often each was opened.
static TOOK: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
static OPENED: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];
/// Whose work is being done.
static NOW: AtomicUsize = AtomicUsize::new(WAITS);

const TOOLS: usize = Mode::Help as usize + 1;
/// Starting, and waiting in the background.
pub const WAITS: usize = TOOLS;
pub const SLOTS: usize = TOOLS + 1;

pub fn slot(m: Mode) -> usize {
    // Graphs are a side of maths.
    if m == Mode::Graph { Mode::Maths as usize } else { m as usize }
}

/// Bill what this thread did since the last time to who is at work, and say
/// who is from now on.
pub struct Meter(Duration);
impl Meter {
    pub fn new() -> Meter {
        Meter(sys::thread_time())
    }

    pub fn turn(&mut self, next: Option<Mode>) {
        let t = sys::thread_time();
        TOOK[NOW.load(Relaxed)].fetch_add((t - self.0).as_micros() as u64, Relaxed);
        self.0 = t;
        NOW.store(next.map_or(WAITS, slot), Relaxed);
    }
}

pub fn opened(m: Mode) {
    OPENED[slot(m)].fetch_add(1, Relaxed);
}

/// Work for another thread, billed to who asked for it.
pub fn billed<R>(job: impl FnOnce() -> R + Send) -> impl FnOnce() -> R + Send {
    to(NOW.load(Relaxed), job)
}

/// The same, for a tool that works also when another is open.
pub fn billed_to<R>(m: Mode, job: impl FnOnce() -> R + Send) -> impl FnOnce() -> R + Send {
    to(slot(m), job)
}

/// What a tool did on this thread since `from`, a time of the thread.
pub fn bill(m: Mode, from: Duration) {
    TOOK[slot(m)].fetch_add((sys::thread_time() - from).as_micros() as u64, Relaxed);
}

fn to<R>(who: usize, job: impl FnOnce() -> R + Send) -> impl FnOnce() -> R + Send {
    move || {
        let from = sys::thread_time();
        let r = job();
        TOOK[who].fetch_add((sys::thread_time() - from).as_micros() as u64, Relaxed);
        r
    }
}

// ---- memory ----------------------------------------------------------------

/// Bytes something holds besides itself.
pub trait Heap {
    fn heap(&self) -> usize;
}

/// What the allocator adds to each piece.
const PIECE: usize = 16;
impl Heap for String {
    fn heap(&self) -> usize {
        if self.capacity() == 0 { 0 } else { self.capacity() + PIECE }
    }
}

impl<T: Heap> Heap for Vec<T> {
    fn heap(&self) -> usize {
        if self.capacity() == 0 { 0 } else { self.capacity() * size_of::<T>() + PIECE + self.iter().map(Heap::heap).sum::<usize>() }
    }
}

impl<A: Heap, B: Heap> Heap for (A, B) {
    fn heap(&self) -> usize {
        self.0.heap() + self.1.heap()
    }
}
macro_rules! heap {
    ($($t:ty: $($f:ident)*;)*) => { $(impl Heap for $t { fn heap(&self) -> usize { 0 $(+ self.$f.heap())* } })* };
}
macro_rules! flat {
    ($($t:ty)*) => { $(impl Heap for $t { fn heap(&self) -> usize { 0 } })* };
}
flat! { u32 u64 f64 bool }
heap! {
    engine::apps::App: id name generic comment keywords icon exec dir mimes actions wm_class;
    engine::apps::Action: name exec;
    engine::files::Item: path name;
    engine::files::Hit: item line;
    engine::files::Found: files details;
    host::system::Panel: id name about icon group line;
    engine::clips::Clip: text;
    engine::library::Kept: word text;
    engine::pages::Found: title url text;
    engine::pages::Page: site title about date author picture text;
    engine::dict::Word: word syllables sounds audio origins entries same opposite notes near;
    engine::dict::Entry: senses;
    engine::dict::Sense: meaning examples;
}

fn bytes(a: &App) -> [usize; SLOTS] {
    let mut v = [0; SLOTS];
    for f in tools::ALL {
        v[slot(f.about().mode)] += f.bytes(a);
    }
    v
}

/// What the settings window is told.
pub fn report(a: &App) -> String {
    let mut s = format!("pid\t{}\n", std::process::id());
    let [index,ocr] = crate::run::worker::active_workers();
    s += &format!("workers\t{index}\t{ocr}\t{}\n", crate::run::recording::busy() as u8);
    let b = bytes(a);
    for i in 0..SLOTS {
        let helped = if i == slot(Mode::Files) { engine::files::helped() } else { 0 };
        s += &format!("slot\t{i}\t{}\t{}\t{}\n", TOOK[i].load(Relaxed) + helped, OPENED[i].load(Relaxed), b[i]);
    }
    s + &format!("letters\t{}\npictures\t{}\nmodels\t{}\n", a.kit.fonts.bytes(), a.kit.pics.bytes(), crate::models::hub().bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn work_is_billed_to_who_asked() {
        let busy = || (0..3_000_000u64).fold(0u64, |a, b| std::hint::black_box(a ^ b.wrapping_mul(31)));
        std::thread::spawn(billed_to(Mode::Emoji, busy)).join().unwrap();
        assert!(TOOK[slot(Mode::Emoji)].load(Relaxed) > 0);
        assert_eq!(TOOK[slot(Mode::Library)].load(Relaxed), 0);
    }
}
