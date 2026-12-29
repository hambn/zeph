//! Sleeping, leaving and switching off.

use host::system::Outcome;
use std::ptr::null;
use sys::windows::{Handle, Owned, wide};

#[repr(C)]
struct Privilege {
    count: u32,
    id: [u32; 2],
    on: u32,
}

#[link(name = "powrprof", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetPwrCapabilities(out: *mut u8) -> u8;
    fn SetSuspendState(hibernate: u8, force: u8, no_wake: u8) -> u8;
}

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn LockWorkStation() -> i32;
    fn ExitWindowsEx(how: u32, why: u32) -> i32;
    fn PostMessageW(h: Handle, what: u32, w: usize, l: isize) -> i32;
}

#[link(name = "wtsapi32", kind = "raw-dylib")]
unsafe extern "system" {
    fn WTSDisconnectSession(server: Handle, session: u32, wait: i32) -> i32;
}

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetFirmwareType(out: *mut u32) -> i32;
    fn GetCurrentProcess() -> Handle;
}

#[link(name = "advapi32", kind = "raw-dylib")]
unsafe extern "system" {
    fn OpenProcessToken(process: Handle, access: u32, out: *mut Handle) -> i32;
    fn LookupPrivilegeValueW(system: *const u16, name: *const u16, out: *mut [u32; 2]) -> i32;
    fn AdjustTokenPrivileges(token: Handle, none: i32, new: *const Privilege, len: u32, old: *mut Privilege, old_len: *mut u32) -> i32;
}

/// What this machine can do: sleep as machines used to, hibernate, and sleep
/// as phones do, with only the screen off.
fn states() -> (bool, bool, bool) {
    let mut c = [0u8; 128];
    unsafe { GetPwrCapabilities(c.as_mut_ptr()) };
    (c[3..6].iter().any(|s| *s != 0), c[6] != 0 && c[8] != 0, c[20] != 0)
}

/// Which of `Suspend`, `Hibernate`, `Firmware` this machine can do.
pub fn able() -> Vec<&'static str> {
    let (sleep, hibernate, screen) = states();
    let mut firmware = 0;
    unsafe { GetFirmwareType(&mut firmware) };
    [("Suspend", sleep || screen), ("Hibernate", hibernate), ("Firmware", firmware == 2)].into_iter().filter(|a| a.1).map(|a| a.0).collect()
}

/// Programs may switch the machine off, but have to say so first.
fn allow_off() {
    unsafe {
        let mut token = 0;
        OpenProcessToken(GetCurrentProcess(), 0x28, &mut token);
        let Some(token) = Owned::new(token) else { return };
        let mut p = Privilege { count: 1, id: [0; 2], on: 2 };
        LookupPrivilegeValueW(null(), wide("SeShutdownPrivilege").as_ptr(), &mut p.id);
        AdjustTokenPrivileges(token.0, 0, &p, 0, std::ptr::null_mut(), std::ptr::null_mut());
    }
}

/// `Lock`, `Suspend`, `Hibernate`, `LogOut`, `Restart`, `ShutDown`,
/// `Firmware` or `SwitchUser`.
pub fn power(what: &str) -> Outcome {
    // Planned, by whoever sits there.
    const WHY: u32 = 0x8000_0000;
    let done = unsafe {
        match what {
            "Lock" => LockWorkStation() != 0,
            "SwitchUser" => WTSDisconnectSession(0, u32::MAX, 0) != 0,
            "LogOut" => ExitWindowsEx(0, WHY) != 0,
            // Machines that sleep like a phone do so once the screen is off.
            "Suspend" if !states().0 => PostMessageW(0xffff, 0x112, 0xf170, 2) != 0,
            "Suspend" | "Hibernate" => {
                allow_off();
                SetSuspendState((what == "Hibernate").into(), 0, 0) != 0
            }
            "Restart" => {
                allow_off();
                ExitWindowsEx(2, WHY) != 0
            }
            // As the Start menu does it: the next start is a fast one.
            "ShutDown" => {
                allow_off();
                ExitWindowsEx(8 | 0x40_0000, WHY) != 0
            }
            // Only an administrator may choose where the next start goes.
            "Firmware" => return engine::apps::run("shutdown.exe".into(), "/r /fw /t 0".into(), String::new(), "runas").map(|_| ()).map_err(|e| e.to_string()),
            _ => return Err("nothing known by that name".into()),
        }
    };
    if done { Ok(()) } else { Err(std::io::Error::last_os_error().to_string()) }
}
