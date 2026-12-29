//! Newer versions that were published: looking for one, and the launcher
//! putting it in place by itself, for who wants that.

use crate::here::{GOES_ON, setup};
use crate::launcher::App;
use crate::{desk, prefs, run};
use engine::net::releases::{Release, numbers};
use engine::settings::Settings;
use engine::{dirs, time};
use std::path::PathBuf;

/// The setting for updating by itself. It is off until it is turned on.
pub const AUTO: &str = "update.auto";

/// The setting for which versions it takes.
pub const CHANNEL: &str = "update.channel";

/// This version. The workflow names it for a nightly one, which has a fourth
/// part: how many changes came after the stable one it begins with.
pub const VERSION: &str = match option_env!("ZEPH_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// How often the launcher asks, in seconds, whatever came of the last time.
const HOUR: u64 = 3600;

/// Whether this is a nightly one.
pub fn is_nightly() -> bool {
    numbers(VERSION).len() > 3
}

/// Whether nightly versions are wanted.
pub fn nightly(s: &Settings) -> bool {
    prefs::get(s, CHANNEL) == "Nightly"
}

pub fn on(s: &Settings) -> bool {
    s.get(AUTO) == Some("yes")
}

/// What put Zeph on this computer, if it was the system's own way to install.
#[derive(Clone, Copy, PartialEq)]
#[cfg_attr(windows, allow(dead_code))]
pub enum Package {
    Deb,
    Rpm,
    /// One that somebody else makes, and has newer versions of.
    Other,
}

/// The version that was published last, if it is newer than this one.
pub fn look(nightly: bool) -> Result<Option<Release>, String> {
    let ending = match setup::package() {
        Some(Package::Deb) => "deb",
        Some(Package::Rpm) => "rpm",
        Some(Package::Other) => return Err("Newer versions come with those of your system".into()),
        None if cfg!(windows) => "msi",
        None => "AppImage",
    };
    let r = if nightly { Release::newest(ending)? } else { Release::latest(ending)? };
    Ok(Some(r).filter(|r| r.newer_than(VERSION)))
}

/// Written when the launcher last asked.
fn stamp() -> PathBuf {
    dirs::state().join("update")
}

/// When to ask again: an hour after the last time, and at once if there was none.
fn due() -> u64 {
    let last = std::fs::metadata(stamp()).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    last.map_or(0, |t| (t.as_secs() + HOUR).min(time::now() + HOUR))
}

/// Have the launcher ask as soon as it hears that it should.
pub fn soon() {
    let _ = std::fs::remove_file(stamp());
}

/// What the launcher knows of the next version.
#[derive(Default)]
pub struct Auto {
    /// When to ask again, once that was looked up.
    next: Option<u64>,
    asking: bool,
    /// Whether that was for nightly versions too.
    nightly: bool,
    /// Fetched, and waiting for a moment when nobody uses Zeph.
    ready: Option<PathBuf>,
}

impl App {
    /// Look for a newer version when it is time, and put it in place while
    /// nobody sees the launcher. Gives after how many milliseconds to come back.
    pub fn keep_new(&mut self, unseen: bool) -> Option<u32> {
        if !on(&self.world.set) || desk::pretending() {
            self.auto.next = None;
            self.auto.ready = None;
            return None;
        }
        if self.auto.asking {
            return None;
        }
        let nightly = nightly(&self.world.set);
        if self.auto.nightly != nightly {
            self.auto = Auto { nightly, ..Auto::default() };
        }
        if self.auto.ready.is_some() {
            if !unseen || self.kit.work.busy() || !GOES_ON && run::open() {
                return Some(60_000);
            }
            if let Some(file) = self.auto.ready.take() {
                // This program ends on the way, if all goes well.
                self.kit.work.apart(move || {
                    let _ = setup::renew(&file, false);
                    None
                });
            }
        }
        let now = time::now();
        let next = *self.auto.next.get_or_insert_with(due);
        if now < next {
            return Some((next - now) as u32 * 1000);
        }
        // One that was only built, or opened from a file, is left as it is.
        // One from a package takes the password of the user each time.
        if !setup::at_home() || !setup::installed() || setup::package().is_some() {
            self.auto.next = Some(now + HOUR);
            return Some(HOUR as u32 * 1000);
        }
        self.auto.asking = true;
        self.kit.work.apart(move || {
            let found = look(nightly).and_then(|r| r.map(|r| r.download()).transpose());
            if found.is_ok() {
                let _ = std::fs::write(stamp(), "");
            }
            Some(Box::new(move |a: &mut App| {
                a.auto.asking = false;
                a.auto.next = Some(time::now() + HOUR);
                a.auto.ready = found.ok().flatten();
                sys::trim_memory();
            }))
        });
        None
    }
}
