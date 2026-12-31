//! Keeping the list of all files fresh inside an isolated worker process so
//! indexing, metadata extraction and OCR never bloat the launcher daemon's RAM.

use super::eyes;
use crate::item::Mode;
use crate::launcher::App;
use crate::load;
use crate::prefs;
use crate::run::worker;
use crate::work::Done;
use engine::files;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

/// Only one index worker runs at a time.
static RUNNING: AtomicBool = AtomicBool::new(false);

impl App {
    /// Whether OCR indexing is allowed right now according to `files.ocr_when`.
    fn ocr_allowed(&self, background: bool) -> bool {
        if !crate::models::ocr_enabled(&self.world.set) || !prefs::on(&self.world.set, crate::models::ON) {
            return false;
        }
        match prefs::get(&self.world.set, "files.ocr_when") {
            "Always in background" => true,
            "While Zeph is open" => !background,
            // Default: "Only in Files"
            _ => !background && self.mode == Mode::Files,
        }
    }

    /// List every file again, without getting in anyone's way.
    pub fn index_background(&mut self){self.spawn_index(None,self.ocr_allowed(true));}

    pub fn index(&mut self) {
        let allow_ocr = self.ocr_allowed(false);
        self.spawn_index(None, allow_ocr);
    }

    /// Put what changed since into the list, or make it again when nothing
    /// can tell what that is. Places that take long are looked through again
    /// when the last time is so long ago.
    pub fn follow(&mut self, after: Duration) {
        let allow_ocr = self.ocr_allowed(false);
        self.spawn_index(Some(after), allow_ocr);
    }

    /// Background periodic refresh while the launcher is closed.
    pub fn follow_background(&mut self, after: Duration) {
        let allow_ocr = self.ocr_allowed(true);
        self.spawn_index(Some(after), allow_ocr);
    }

    /// Run indexing + details + optional OCR in a sandboxed child process
    /// (falling back to an in-process thread only in unit tests / pretend mode).
    fn spawn_index(&mut self, follow: Option<Duration>, allow_ocr: bool) {
        if RUNNING.swap(true, Relaxed) {
            return;
        }
        let (tx, wake) = self.kit.work.sender();
        let ticket=worker::index_ticket();
        let started = std::thread::Builder::new().name("index".into()).stack_size(sys::guard::STACK).spawn(move || {
            let send = |d: fn(&mut App)| {
                let _ = tx.send(Box::new(d) as Done);
                wake();
            };
            let tell = || send(|a| a.find_files());
            let changed = match worker::spawn_index(ticket,follow, allow_ocr, &tell) {
                Ok(c) => c,
                Err(()) if !cfg!(test) && !crate::desk::pretending()=>false,
                Err(()) => {
                    // Fallback when not running as a standalone binary (tests / pretend).
                    sys::lower_priority();
                    let new = load::billed_to(Mode::Files, || match follow {
                        Some(after) => files::catch_up(after).unwrap_or_else(|_| files::build_index(&tell).is_ok()),
                        None => files::build_index(&tell).is_ok(),
                    })();
                    if new {
                        tell();
                    }
                    sys::lowest_priority();
                    let read = (files::has_details() || !sys::on_battery()) && load::billed_to(Mode::Files, || files::read_details(new))();
                    if read {
                        tell();
                    }
                    let seen = allow_ocr && eyes::read(new);
                    if seen {
                        tell();
                    }
                    new || read || seen
                }
            };
            RUNNING.store(false, Relaxed);
            if changed {
                send(|a| a.gives_back = true);
            }
        });
        if started.is_err(){RUNNING.store(false,Relaxed);}
    }
}
