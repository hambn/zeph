//! The pages of the desktop's own settings, and what runs.

use crate::desk;
use crate::item::Mode;
use crate::launcher::App;
use crate::work::{Done, Lane};
use host::system::Panel;
use std::time::{Duration, Instant, SystemTime};

#[derive(Default)]
pub struct State {
    /// The pages of the desktop's own settings.
    pub panels: Vec<Panel>,
    panels_stamp: Option<SystemTime>,
    pub processes: Vec<(String, Vec<i32>, u64)>,
    processes_at: Option<Instant>,
}

impl App {
    /// Read the pages of the desktop's settings, if they are not known or changed.
    pub fn load_panels(&mut self) {
        let s = if self.world.has(Mode::System) { desk::system().panels_stamp() } else { None };
        if s.is_none() || s == self.tools.system.panels_stamp {
            return;
        }
        self.tools.system.panels_stamp = s;
        self.kit.work.run(Lane::Slow, || {
            let v = desk::system().panels();
            Some(Box::new(|a: &mut App| {
                a.tools.system.panels = v;
                a.rebuild(true);
            }) as Done)
        });
    }

    pub fn read_processes(&mut self) {
        if self.tools.system.processes_at.is_none_or(|t| t.elapsed() > Duration::from_secs(3)) {
            self.tools.system.processes = desk::system().processes();
            self.tools.system.processes_at = Some(Instant::now());
        }
    }

    /// Read them afresh the next time.
    pub fn forget_processes(&mut self) {
        self.tools.system.processes_at = None;
    }
}

impl State {
    pub fn clear(&mut self) {
        self.panels = Vec::new();
        self.panels_stamp = None;
        self.processes = Vec::new();
        self.processes_at = None;
    }
}
