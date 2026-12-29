//! Lock, sleep, restart and the rest, and what is said about each.

use crate::item::Session;
use crate::ui::glyphs::Glyph;

pub struct Power {
    pub what: Session,
    pub name: &'static str,
    pub words: &'static str,
    pub about: &'static str,
    pub glyph: Glyph,
    /// What it takes for the machine to be able to.
    pub needs: &'static str,
    pub call: &'static str,
    /// The question before it is done, if it needs one.
    pub ask: &'static str,
}

#[rustfmt::skip]
pub const POWER: [Power; 8] = [
    Power { what: Session::Lock, name: "Lock", words: "lock screen", about: "Ask for the password to come back", glyph: Glyph::Lock, needs: "", call: "Lock", ask: "" },
    Power { what: Session::Sleep, name: "Sleep", words: "suspend standby", about: "Keep everything open and use almost no power", glyph: Glyph::Moon, needs: "Suspend", call: "Suspend", ask: "Put the computer to sleep?" },
    Power { what: Session::Hibernate, name: "Hibernate", words: "suspend to disk", about: "Save everything to disk and switch off", glyph: Glyph::Leaf, needs: "Hibernate", call: "Hibernate", ask: "Hibernate now?" },
    Power { what: Session::SwitchUser, name: "Switch user", words: "account login", about: "Let someone else log in", glyph: Glyph::User, needs: "", call: "SwitchUser", ask: "" },
    Power { what: Session::LogOut, name: "Log out", words: "logout sign out exit leave", about: "Close every application and end the session", glyph: Glyph::Exit, needs: "", call: "LogOut", ask: "Log out and close every application?" },
    Power { what: Session::Restart, name: "Restart", words: "reboot", about: "Close every application and start again", glyph: Glyph::Restart, needs: "", call: "Restart", ask: "Restart the computer?" },
    Power { what: Session::ShutDown, name: "Shut down", words: "shutdown power off turn off poweroff", about: "Close every application and switch off", glyph: Glyph::Power, needs: "", call: "ShutDown", ask: "Shut the computer down?" },
    Power { what: Session::Firmware, name: "Restart to firmware settings", words: "bios uefi reboot setup", about: "Open the BIOS or UEFI settings at the next start", glyph: Glyph::Bolt, needs: "Firmware", call: "Firmware", ask: "Restart into the firmware settings?" },
];
pub fn power(s: Session) -> &'static Power {
    POWER.iter().find(|p| p.what == s).unwrap_or(&POWER[0])
}
