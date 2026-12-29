//! Newer versions that were published: looking for one, and the launcher
//! putting it in place by itself, for who wants that.

use crate::here::setup;
use crate::launcher::App;
use crate::{desk, run};
use engine::net::releases::Release;
use engine::settings::Settings;
use engine::{dirs, time};
use std::path::PathBuf;

/// The setting for updating by itself. It is off until it is turned on.
pub const AUTO: &str = "update.auto";

const DAY: u64 = 86400;
const HOUR: u64 = 3600;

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
pub fn look() -> Result<Option<Release>, String> {
    let ending = match setup::package() {
        Some(Package::Deb) => "deb",
        Some(Package::Rpm) => "rpm",
        Some(Package::Other) => return Err("Newer versions come with those of your system".into()),
        None if cfg!(windows) => "msi",
        None => "AppImage",
    };
    Ok(Some(Release::latest(ending)?).filter(|r| r.newer_than(env!("CARGO_PKG_VERSION"))))
}

/// Written when the launcher last asked.
fn stamp() -> PathBuf {
    dirs::state().join("update")
}

/// When to ask again: a day after the last time, and at once if there was none.
fn due() -> u64 {
    let last = std::fs::metadata(stamp()).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    last.map_or(0, |t| (t.as_secs() + DAY).min(time::now() + DAY))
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
    /// Fetched, and waiting for a moment when nobody uses Zeph.
    ready: Option<PathBuf>,
}

impl App {
    /// Look for a newer version when it is time, and put it in place while
    /// nobody sees Zeph. Gives after how many milliseconds to come back.
    pub fn keep_new(&mut self, unseen: bool) -> Option<u32> {
        if !on(&self.world.set) || desk::pretending() {
            self.auto.next = None;
            self.auto.ready = None;
            return None;
        }
        if self.auto.asking {
            return None;
        }
        if self.auto.ready.is_some() {
            if !unseen || self.kit.work.busy() || run::open() {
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
            // The clock of the wait stands still while the computer sleeps.
            return Some((next - now).min(HOUR) as u32 * 1000);
        }
        // One that was only built, or opened from a file, is left as it is.
        // One from a package takes the password of the user each time.
        if !setup::at_home() || !setup::installed() || setup::package().is_some() {
            self.auto.next = Some(now + DAY);
            return Some(HOUR as u32 * 1000);
        }
        self.auto.asking = true;
        self.kit.work.apart(|| {
            let found = look().and_then(|r| r.map(|r| r.download()).transpose());
            if found.is_ok() {
                let _ = std::fs::write(stamp(), "");
            }
            Some(Box::new(move |a: &mut App| {
                a.auto.asking = false;
                // Without a connection, sooner than after a day.
                a.auto.next = Some(time::now() + if found.is_ok() { DAY } else { HOUR });
                a.auto.ready = found.ok().flatten();
                sys::trim_memory();
            }))
        });
        None
    }
}
