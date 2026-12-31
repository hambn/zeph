//! Keeping the list of all files fresh.

use super::eyes;
use crate::item::Mode;
use crate::launcher::App;
use crate::load;
use crate::work::Done;
use engine::files;
use std::time::Duration;

impl App {
    /// List every file again, without getting in anyone's way.
    pub fn index(&mut self) {
        self.lists(|tell| files::build_index(tell).is_ok());
    }

    /// Put what changed since into the list, or make it again when nothing
    /// can tell what that is. Places that take long are looked through again
    /// when the last time is so long ago.
    pub fn follow(&mut self, after: Duration) {
        self.lists(move |tell| files::catch_up(after).unwrap_or_else(|_| files::build_index(tell).is_ok()));
    }

    /// Search again when this gave another list, and each time it tells that a
    /// part of it is ready. Then go on with what the files say.
    fn lists(&mut self, job: impl FnOnce(&dyn Fn()) -> bool + Send + 'static) {
        let (tx, wake) = self.kit.work.sender();
        let held = self.kit.work.hold();
        let _ = std::thread::Builder::new().name("index".into()).stack_size(sys::guard::STACK).spawn(move || {
            sys::lower_priority();
            let send = |d: fn(&mut App)| {
                let _ = tx.send(Box::new(d) as Done);
                wake();
            };
            let tell = || send(|a| a.find_files());
            let new = load::billed_to(Mode::Files, || job(&tell))();
            if new {
                tell();
            }
            // Nothing is lost when the program ends during this.
            drop(held);
            sys::lowest_priority();
            // The first time it takes a while, which no battery is to pay for.
            let read = (files::has_details() || !sys::on_battery()) && load::billed_to(Mode::Files, || files::read_details(new))();
            if read {
                tell();
            }
            let seen = eyes::read(new);
            if seen {
                tell();
            }
            if new || read || seen {
                send(|a| a.gives_back = true);
            }
        });
    }
}
