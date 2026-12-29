//! What differs from one desktop or window manager to the next. Each has its
//! own file, and only this one chooses between them.

pub mod gnome;
pub mod hyprland;
pub mod kde;

use crate::linux::bus::{Bus, V};
use host::system::Panel;
use host::keys::Shortcuts;
use std::time::SystemTime;

/// Whether the session says it is this desktop.
fn says(name: &str) -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().split(':').any(|d| d.eq_ignore_ascii_case(name))
}

pub fn shortcuts() -> Option<Box<dyn Shortcuts>> {
    if let Some(k) = kde::shortcuts() {
        return Some(Box::new(k));
    }
    let gnome = says("GNOME").then(gnome::shortcuts).flatten()?;
    Some(Box::new(gnome))
}

pub fn shortcut_page() -> Option<&'static [&'static str]> {
    if says("KDE") { Some(&["systemsettings", "kcm_keys"]) } else { Some(&["gnome-control-center", "keyboard"]) }
}

#[derive(Clone, Copy)]
pub enum End {
    LogOut,
    Restart,
    ShutDown,
}

/// Ask the desktop to do it, so that open programs may save first. False when
/// there is nobody to ask.
pub fn end(how: End) -> bool {
    let kde = ["logout", "logoutAndReboot", "logoutAndShutdown"][how as usize];
    let gnome: (&str, &[V]) = match how {
        End::LogOut => ("Logout", &[V::U32(1)]),
        End::Restart => ("Reboot", &[]),
        End::ShutDown => ("Shutdown", &[]),
    };
    let asked = politely(kde, gnome);
    asked || matches!(how, End::LogOut) && hyprland::running() && hyprland::log_out()
}

fn politely(kde: &str, gnome: (&str, &[V])) -> bool {
    let Ok(mut b) = Bus::session() else { return false };
    let names = b.names();
    let has = |n: &str| names.iter().any(|x| x == n);
    if has("org.kde.ksmserver") || has("org.kde.Shutdown") {
        return b.call("org.kde.Shutdown", "/Shutdown", "org.kde.Shutdown", kde, &[]).is_ok();
    }
    has("org.gnome.SessionManager") && b.call_with("org.gnome.SessionManager", "/org/gnome/SessionManager", "org.gnome.SessionManager", gnome.0, gnome.1, &[], 60_000).is_ok()
}

pub fn brightness(part: f64) -> bool {
    kde::brightness(part)
}

pub fn has_panels() -> bool {
    says("KDE") && kde::has_panels() || says("GNOME")
}

/// Tells when the pages changed.
pub fn panels_stamp() -> Option<SystemTime> {
    if says("KDE") { kde::stamp() } else { engine::apps::stamp() }
}

/// Every page, in the order of the settings. Takes a few milliseconds.
pub fn panels() -> Vec<Panel> {
    let mut v = if says("KDE") { kde::panels() } else if says("GNOME") { gnome::panels() } else { Vec::new() };
    v.sort_by(|a, b| a.place.cmp(&b.place).then_with(|| a.title.cmp(&b.title)));
    v
}
