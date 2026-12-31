//! Files from anywhere are read by a lot of code of our own. A mistake in it
//! ends that work, and not the program.

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, set_hook, take_hook};

thread_local! {
    static GUARDED: Cell<bool> = const { Cell::new(false) };
}

/// Everywhere else a mistake ends the program, as nobody could tell what is
/// left of it.
pub fn begin() {
    let say = take_hook();
    set_hook(Box::new(move |i| {
        if !GUARDED.try_with(Cell::get).unwrap_or(false) {
            say(i);
            std::process::abort();
        }
    }));
}

/// None when it went wrong.
pub fn guarded<R>(job: impl FnOnce() -> R) -> Option<R> {
    let before = GUARDED.replace(true);
    let r = catch_unwind(AssertUnwindSafe(job)).ok();
    GUARDED.set(before);
    r
}

/// The same, on a thread that is large enough for files within files.
pub fn apart<R: Send>(job: impl FnOnce() -> Option<R> + Send) -> Option<R> {
    std::thread::scope(|s| std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, || guarded(job)).ok()?.join().ok()??)
}

/// Only what is used of it takes memory.
pub const STACK: usize = 8 << 20;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mistake_ends_only_what_is_guarded() {
        assert_eq!(guarded(|| Vec::<u8>::new()[std::hint::black_box(3)]), None);
        assert!(!GUARDED.get());
        assert_eq!(apart(|| -> Option<u8> { panic!("on purpose") }), None);
        assert_eq!(apart(|| Some(7)), Some(7));
    }
}
