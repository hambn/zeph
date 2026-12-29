//! Keeping the list of all files fresh.

use crate::item::Mode;
use crate::launcher::App;
use crate::load;
use super::refresh;
use crate::work::Done;
use engine::files;

impl App {
    /// List every file again, without getting in anyone's way.
    pub fn index(&mut self) {
        self.lists(|tell| files::build_index(tell).is_ok());
    }

    /// Put what changed since into the list, or make it again when nothing
    /// can tell what that is.
    pub fn follow(&mut self) {
        let after = refresh::every(self);
        self.lists(move |tell| files::catch_up(after).unwrap_or_else(|_| files::build_index(tell).is_ok()));
    }

    /// Search again when this gave another list, and each time it tells that a
    /// part of it is ready.
    fn lists(&mut self, job: impl FnOnce(&dyn Fn()) -> bool + Send + 'static) {
        let (tx, wake) = self.kit.work.sender();
        let held = self.kit.work.hold();
        let _ = std::thread::Builder::new().name("index".into()).stack_size(1 << 20).spawn(move || {
            let _held = held;
            sys::lower_priority();
            let tell = move || {
                let _ = tx.send(Box::new(|a: &mut App| a.find_files()) as Done);
                wake();
            };
            if load::billed_to(Mode::Files, || job(&tell))() {
                tell();
            }
        });
    }
}
