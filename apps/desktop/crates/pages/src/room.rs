//! What a page may take. A file can ask for any amount of memory with a few
//! bytes, so all that is large is counted here before it is made.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// So many bytes may be in use at once.
pub const MOST: usize = 96 << 20;
/// After this long a page is shown as far as it came.
const LONGEST: Duration = Duration::from_secs(8);

thread_local! {
    static USED: Cell<usize> = const { Cell::new(0) };
}

/// Bytes that are in use, until it is dropped.
#[derive(Default, Debug)]
pub struct Room(usize);

impl Room {
    /// None when there is no room for so many.
    pub fn of(n: usize) -> Option<Room> {
        let all = USED.get().checked_add(n).filter(|a| *a <= MOST)?;
        USED.set(all);
        Some(Room(n))
    }

    /// The same for a list, by how many there are.
    pub fn list<T>(n: usize) -> Option<Room> {
        Room::of(n.checked_mul(size_of::<T>())?)
    }

    pub fn more(&mut self, n: usize) -> Option<()> {
        let mut o = Room::of(n)?;
        self.0 += std::mem::take(&mut o.0);
        Some(())
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        USED.set(USED.get() - self.0);
    }
}

/// Tells when a page has taken too long.
pub fn late() -> impl Fn() -> bool {
    let from = Instant::now();
    move || from.elapsed() > LONGEST
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_back_what_it_took() {
        let mut a = Room::of(MOST - 10).unwrap();
        assert!(Room::of(11).is_none() && a.more(11).is_none() && Room::list::<u32>(usize::MAX).is_none());
        a.more(4).unwrap();
        let b = Room::of(6).unwrap();
        assert!(Room::of(1).is_none());
        drop(a);
        assert_eq!(USED.get(), 6);
        drop(b);
        assert!(Room::of(MOST).is_some());
    }
}
