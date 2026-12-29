//! Keeping the list of all files fresh.

use crate::item::Mode;
use crate::launcher::App;
use crate::load;
use crate::work::Done;
use engine::files;

impl App {
    /// List every file again, without getting in anyone's way.
    pub fn index(&mut self) {
        self.lists(|| files::build_index().is_ok());
    }

    /// Put what changed since into the list, or make it again when nothing
    /// can tell what that is.
    pub fn follow(&mut self) {
        self.lists(|| files::catch_up().unwrap_or_else(|_| files::build_index().is_ok()));
    }

    /// Search again when this gave another list.
    fn lists(&mut self, job: impl FnOnce() -> bool + Send + 'static) {
        let (tx, wake) = self.kit.work.sender();
        let held = self.kit.work.hold();
        let _ = std::thread::Builder::new().name("index".into()).stack_size(1 << 20).spawn(move || {
            let _held = held;
            sys::lower_priority();
            if load::billed_to(Mode::Files, job)() {
                let _ = tx.send(Box::new(|a: &mut App| a.find_files()) as Done);
                wake();
            }
        });
    }
}
