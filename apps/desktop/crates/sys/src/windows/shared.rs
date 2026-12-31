//! The calls that every system has, as `unix.rs` has them for Linux.

use super::{Handle, Owned, text, wide};
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io;
use std::ops::Deref;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::ptr::null;
use std::sync::OnceLock;
use super::registry::{self, Root};

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateFileMappingW(file: Handle, security: *const u8, protect: u32, high: u32, low: u32, name: *const u16) -> Handle;
    fn MapViewOfFile(map: Handle, access: u32, high: u32, low: u32, len: usize) -> *mut c_void;
    fn UnmapViewOfFile(p: *const c_void) -> i32;
    fn VirtualUnlock(p: *const c_void, len: usize) -> i32;
    fn GetCurrentThread() -> Handle;
    fn GetCurrentProcess() -> Handle;
    fn QueryThreadCycleTime(thread: Handle, cycles: *mut u64) -> i32;
    fn SetThreadPriority(thread: Handle, priority: i32) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn TerminateProcess(process: Handle, code: u32) -> i32;
    fn GetLocaleInfoEx(name: *const u16, what: u32, out: *mut u16, len: i32) -> i32;
    fn ExpandEnvironmentStringsW(from: *const u16, to: *mut u16, len: u32) -> u32;
    fn GetProcessHeap() -> Handle;
    fn HeapCompact(heap: Handle, flags: u32) -> usize;
    fn K32EmptyWorkingSet(process: Handle) -> i32;
    fn GetSystemPowerStatus(out: *mut Power) -> i32;
}

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn EnumWindows(each: unsafe extern "system" fn(Handle, isize) -> i32, data: isize) -> i32;
    fn GetWindowThreadProcessId(window: Handle, pid: *mut u32) -> u32;
    fn IsWindowVisible(window: Handle) -> i32;
    fn PostMessageW(window: Handle, message: u32, w: usize, l: isize) -> i32;
}

#[repr(C)]
struct Power {
    states: [u8; 4],
    seconds: [u32; 2],
}

/// Whether it is plugged in, how full the battery is, and whether it is saved.
fn power() -> [u8; 4] {
    let mut p = Power { states: [0xff, 0xff, 0xff, 0], seconds: [0; 2] };
    unsafe { GetSystemPowerStatus(&mut p) };
    p.states
}

/// Whether the computer runs from its battery.
pub fn on_battery() -> bool {
    power()[0] == 0
}

/// Whether Windows does less to make the battery last.
pub fn saves_battery() -> bool {
    power()[3] != 0
}

/// How long the processor worked for the calling thread.
pub fn thread_time() -> std::time::Duration {
    // The other clocks for this only count every 16 milliseconds.
    static SPEED: OnceLock<u64> = OnceLock::new();
    let mhz = *SPEED.get_or_init(|| registry::number(Root::Machine, "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0", "~MHz").map_or(3000, |n| u64::from(n).max(1)));
    let mut cycles = 0;
    unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut cycles) };
    std::time::Duration::from_nanos((u128::from(cycles) * 1000 / u128::from(mhz)) as u64)
}

/// Ask a process to end, by closing its windows, or force it to.
pub fn end_process(pid: i32, force: bool) -> bool {
    if pid <= 4 {
        return false;
    }
    if force {
        return Owned::new(unsafe { OpenProcess(1, 0, pid as u32) }).is_some_and(|p| unsafe { TerminateProcess(p.0, 1) != 0 });
    }
    unsafe extern "system" fn each(window: Handle, data: isize) -> i32 {
        unsafe {
            let data = &mut *(data as *mut (u32, bool));
            let mut pid = 0;
            GetWindowThreadProcessId(window, &mut pid);
            if pid == data.0 && IsWindowVisible(window) != 0 {
                data.1 |= PostMessageW(window, 0x10, 0, 0) != 0; // WM_CLOSE
            }
        }
        1
    }
    let mut data = (pid as u32, false);
    unsafe { EnumWindows(each, &mut data as *mut _ as isize) };
    data.1
}

/// The code of the money of the user's region: "EUR".
pub fn money_of_region() -> Option<String> {
    locale(0x15).filter(|c| c.len() == 3)
}

/// One fact about the user's region, by its LOCALE_ number.
pub fn locale(what: u32) -> Option<String> {
    let mut out = [0u16; 128];
    let n = unsafe { GetLocaleInfoEx(null(), what, out.as_mut_ptr(), out.len() as i32) };
    (n > 0).then(|| text(&out))
}

/// Fill in %NAMES% of the environment.
pub fn expand(s: &str) -> String {
    let from = wide(s);
    let mut out = vec![0u16; 2048];
    let n = unsafe { ExpandEnvironmentStringsW(from.as_ptr(), out.as_mut_ptr(), out.len() as u32) };
    if n == 0 || n as usize > out.len() { s.to_string() } else { text(&out) }
}

/// The heap of Windows needs no tuning.
pub fn tune_memory() {}

/// Give freed memory back to the system.
pub fn trim_memory() {
    unsafe {
        HeapCompact(GetProcessHeap(), 0);
        K32EmptyWorkingSet(GetCurrentProcess());
    }
}

/// Apply worker priority/limits on Windows.
pub fn sandbox_worker(_policy: &crate::Sandbox) -> bool {
    lower_priority();
    true
}

/// Run the calling thread only when nothing else wants the processor.
pub fn lower_priority() {
    unsafe { SetThreadPriority(GetCurrentThread(), -2) };
}

/// The same, and for the drive as well: for work that nobody waits for.
pub fn lowest_priority() {
    // THREAD_MODE_BACKGROUND_BEGIN
    unsafe { SetThreadPriority(GetCurrentThread(), 0x10000) };
}

// ---- memory maps -------------------------------------------------------

/// A file, seen as memory.
pub struct Map {
    ptr: *const u8,
    len: usize,
    /// Or it is no file, but this.
    own: Vec<u8>,
}

unsafe impl Send for Map {}
unsafe impl Sync for Map {}

impl Map {
    /// What was read already, in the place of a file.
    pub fn of(own: Vec<u8>) -> Map {
        Map { ptr: own.as_ptr(), len: own.len(), own }
    }

    pub fn file(path: &Path) -> io::Result<Map> {
        // Others may still write, replace or delete it.
        let f: File = OpenOptions::new().read(true).share_mode(7).open(path)?;
        let len = f.metadata()?.len() as usize;
        if len == 0 {
            return Ok(Map { ptr: null(), len, own: Vec::new() });
        }
        unsafe {
            let map = Owned::new(CreateFileMappingW(f.as_raw_handle() as Handle, null(), 2, 0, 0, null())).ok_or_else(io::Error::last_os_error)?;
            let ptr = MapViewOfFile(map.0, 4, 0, 0, 0);
            if ptr.is_null() { Err(io::Error::last_os_error()) } else { Ok(Map { ptr: ptr.cast(), len, own: Vec::new() }) }
        }
    }

    /// Let go of the pages read so far; they come back from the file.
    pub fn forget_pages(&self) {
        if self.own.is_empty() {
            // Unlocking pages that are not locked takes them out of the working set.
            unsafe { VirtualUnlock(self.ptr.cast(), self.len) };
        }
    }
}

impl Deref for Map {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        if self.len == 0 { &[] } else { unsafe { std::slice::from_raw_parts(self.ptr, self.len) } }
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        if self.len > 0 && self.own.is_empty() {
            unsafe { UnmapViewOfFile(self.ptr.cast()) };
        }
    }
}

// ---- programs ----------------------------------------------------------

const NO_WINDOW: u32 = 0x0800_0000;

/// Keep a program from opening a console of its own.
pub fn windowless(cmd: &mut Command) -> &mut Command {
    cmd.creation_flags(NO_WINDOW)
}

/// Let `end_group` reach a program and all that it starts, which on Windows it
/// can anyway. It gets no console either.
pub fn own_group(cmd: &mut Command) -> &mut Command {
    windowless(cmd)
}

pub fn end_group(pid: u32) {
    crate::quietly(Command::new("taskkill").args(["/T", "/F", "/PID", &pid.to_string()]));
}

/// Start a program that outlives this one. Returns its process id.
pub fn spawn_detached(cmd: &mut Command) -> io::Result<u32> {
    let child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    let pid = child.id();
    crate::remember_child(child);
    Ok(pid)
}
