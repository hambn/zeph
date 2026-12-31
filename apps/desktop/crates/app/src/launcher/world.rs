//! What the launcher knows of the computer and of how it is used, whatever
//! is on the screen.

use super::rows::Names;
use crate::item::{About, Mode};
use crate::prefs;
use engine::apps::{self, App as Program};
use engine::settings::{self, Settings};
use engine::time::Zone;
use engine::usage::Usage;
use host::Clip;
use std::time::SystemTime;

pub struct World {
    pub apps: Vec<Program>,
    pub names: Vec<Names>,
    /// When the apps last changed, as far as was seen.
    apps_stamp: Option<SystemTime>,
    pub usage: Usage,
    /// What was used last, and when, to learn what follows what.
    pub last_used: Option<(String, u64)>,
    /// How often the window was opened since the start.
    pub opened: usize,
    pub set: Settings,
    set_stamp: u64,
    /// The tools that are turned on.
    pub modes: Vec<&'static About>,
    pub zone: Zone,
    /// What was copied last, here or elsewhere.
    pub clip: Option<Clip>,
    /// Something on this machine can read aloud.
    pub speaks: bool,
}

impl World {
    pub fn load() -> World {
        let set = Settings::load();
        let mut w = World {
            apps: Vec::new(),
            names: Vec::new(),
            apps_stamp: None,
            usage: Usage::load(),
            last_used: None,
            opened: 0,
            modes: prefs::modes(&set),
            set,
            set_stamp: settings::stamp(),
            zone: Zone::local(),
            clip: None,
            speaks: false,
        };
        w.read_apps();
        w
    }

    fn read_apps(&mut self) {
        self.apps_stamp = apps::stamp();
        self.apps = apps::load();
        self.names = self.apps.iter().map(Names::of).collect();
    }

    /// Read the apps again if some came or went.
    pub fn look_at_apps(&mut self) {
        if self.apps.is_empty() || apps::stamp() != self.apps_stamp {
            self.read_apps();
        }
    }

    /// Drop cached application entries while the launcher is closed to keep
    /// idle memory under the cap; reloaded on the next open.
    pub fn unload_apps(&mut self) {
        self.apps = Vec::new();
        self.names = Vec::new();
        self.apps_stamp = None;
    }

    pub fn read_settings(&mut self) {
        let new = Settings::load();
        // Somebody may be in the middle of writing it.
        if new.wrong().is_none() || self.set.wrong().is_some() {
            self.set = new;
        }
        self.set_stamp = settings::stamp();
        self.modes = prefs::modes(&self.set);
    }

    /// Whether the file of the settings is another than was read.
    pub fn settings_changed(&self) -> bool {
        settings::stamp() != self.set_stamp
    }

    /// Whether a tool is turned on.
    pub fn has(&self, m: Mode) -> bool {
        self.modes.iter().any(|x| x.mode == m)
    }

    /// Whether the launcher waits in the background while its window is closed.
    pub fn stays(&self) -> bool {
        self.set.get("launcher.stay") != Some("no")
    }
}
