//! Hyprland, which is the whole session: it ends by ending itself.

use std::process::Command;

pub fn running() -> bool {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
}

pub fn log_out() -> bool {
    Command::new("hyprctl").args(["dispatch", "exit"]).output().is_ok_and(|o| o.status.success())
}
