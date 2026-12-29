//! Sleeping, leaving and switching off, through login1. A desktop that runs is
//! asked first, so that open programs may save.

use super::said;
use crate::linux::bus::{Bus, V};
use crate::linux::desktops;
use host::system::Outcome;

pub const LOGIN: (&str, &str, &str) = ("org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager");

/// Which of `Suspend`, `Hibernate`, `Firmware` this machine can do.
pub fn able() -> Vec<&'static str> {
    let Ok(mut b) = Bus::system() else { return Vec::new() };
    let ask = [("Suspend", "CanSuspend"), ("Hibernate", "CanHibernate"), ("Firmware", "CanRebootToFirmwareSetup")];
    ask.into_iter().filter(|a| b.call(LOGIN.0, LOGIN.1, LOGIN.2, a.1, &[]).is_ok_and(|r| r.first().is_some_and(|v| can(v.str())))).map(|a| a.0).collect()
}

/// A program that holds sleep off for now ("inhibited", "inhibitor-blocked")
/// does not make it a computer that cannot sleep.
fn can(answer: &str) -> bool {
    matches!(answer, "yes" | "challenge") || answer.contains("inhibit")
}

fn login(member: &str, arg: V) -> Outcome<()> {
    let mut b = Bus::system().map_err(said)?;
    b.call_with(LOGIN.0, LOGIN.1, LOGIN.2, member, &[arg], &[], 60_000).map(|_| ()).map_err(said)
}

fn own_session(member: &str) -> Outcome<()> {
    let mut b = Bus::system().map_err(said)?;
    b.call(LOGIN.0, "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session", member, &[]).map(|_| ()).map_err(said)
}

/// `Lock`, `Suspend`, `Hibernate`, `LogOut`, `Restart`, `ShutDown`,
/// `Firmware` or `SwitchUser`.
pub fn power(what: &str) -> Outcome<()> {
    match what {
        "Lock" => own_session("Lock"),
        "Suspend" => login("Suspend", V::Bool(true)),
        "Hibernate" => login("Hibernate", V::Bool(true)),
        "LogOut" => {
            if desktops::end(desktops::End::LogOut) {
                return Ok(());
            }
            own_session("Terminate")
        }
        "Restart" if desktops::end(desktops::End::Restart) => Ok(()),
        "Restart" => login("Reboot", V::Bool(true)),
        "ShutDown" if desktops::end(desktops::End::ShutDown) => Ok(()),
        "ShutDown" => login("PowerOff", V::Bool(true)),
        "Firmware" => {
            login("SetRebootToFirmwareSetup", V::Bool(true))?;
            power("Restart")
        }
        "SwitchUser" => {
            let mut b = Bus::system().map_err(said)?;
            let seat = std::env::var("XDG_SEAT_PATH").unwrap_or_else(|_| "/org/freedesktop/DisplayManager/Seat0".into());
            b.call("org.freedesktop.DisplayManager", &seat, "org.freedesktop.DisplayManager.Seat", "SwitchToGreeter", &[]).map(|_| ()).map_err(said)
        }
        _ => Err("nothing known by that name".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_off_is_not_unable() {
        assert!(["yes", "challenge", "inhibited", "inhibitor-blocked", "challenge-inhibitor-blocked"].iter().all(|a| can(a)));
        assert!(!["na", "no", ""].iter().any(|a| can(a)));
    }
}
