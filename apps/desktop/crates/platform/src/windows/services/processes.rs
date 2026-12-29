//! What runs, and what it takes.

use host::system::{Figures, Processes};
use sys::windows::{Handle, Owned, slashes, text};

#[repr(C)]
struct Entry {
    size: u32,
    used: u32,
    pid: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    name: [u16; 260],
}

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(what: u32, pid: u32) -> Handle;
    fn Process32FirstW(h: Handle, e: *mut Entry) -> i32;
    fn Process32NextW(h: Handle, e: *mut Entry) -> i32;
    fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn K32GetProcessMemoryInfo(h: Handle, out: *mut u64, size: u32) -> i32;
    fn GetProcessTimes(h: Handle, made: *mut u64, ended: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    fn GetSystemTimeAsFileTime(out: *mut u64);
    fn QueryFullProcessImageNameW(h: Handle, kind: u32, out: *mut u16, len: *mut u32) -> i32;
}

/// Every process: its id, how many threads it has, and its name.
fn all() -> Vec<(u32, u32, String)> {
    let mut v = Vec::new();
    let Some(s) = Owned::new(unsafe { CreateToolhelp32Snapshot(2, 0) }) else { return v };
    let mut e = Entry { size: size_of::<Entry>() as u32, used: 0, pid: 0, heap: 0, module: 0, threads: 0, parent: 0, priority: 0, flags: 0, name: [0; 260] };
    let mut more = unsafe { Process32FirstW(s.0, &mut e) };
    while more != 0 {
        v.push((e.pid, e.threads, text(&e.name)));
        more = unsafe { Process32NextW(s.0, &mut e) };
    }
    v
}

fn session(pid: u32) -> Option<u32> {
    let mut s = 0;
    (unsafe { ProcessIdToSessionId(pid, &mut s) } != 0).then_some(s)
}

/// The right to ask about a process, which those of others do not give.
fn open(pid: u32) -> Option<Owned> {
    Owned::new(unsafe { OpenProcess(0x1000, 0, pid) })
}

/// Bytes that are its own, as the Task Manager counts them.
fn private(p: &Owned) -> u64 {
    let mut m = [0u64; 12];
    // Older ones only know the shorter answer, and what was set aside.
    let ask = |m: &mut [u64; 12], size: u32| {
        m[0] = size.into();
        unsafe { K32GetProcessMemoryInfo(p.0, m.as_mut_ptr(), size) != 0 }
    };
    if ask(&mut m, 96) && m[10] > 0 {
        m[10]
    } else if ask(&mut m, 80) {
        m[9]
    } else {
        0
    }
}

/// What runs for this user, by name, with process ids and the memory in use.
pub fn processes() -> Processes {
    let me = std::process::id();
    let mine = session(me);
    let mut out: Processes = Vec::new();
    for (pid, _, name) in all() {
        if pid == me || session(pid) != mine {
            continue;
        }
        let Some(p) = open(pid) else { continue };
        let name = match name.len().checked_sub(4).and_then(|n| name.get(n..)) {
            Some(end) if end.eq_ignore_ascii_case(".exe") => name[..name.len() - 4].to_string(),
            _ => name,
        };
        let size = private(&p);
        match out.iter_mut().find(|o| o.0 == name) {
            Some(o) => {
                o.1.push(pid as i32);
                o.2 += size;
            }
            None => out.push((name, vec![pid as i32], size)),
        }
    }
    out.sort_by(|a, b| b.2.cmp(&a.2));
    out
}

/// The other processes whose program is in this folder.
pub fn from_folder(folder: &str) -> Vec<i32> {
    let inside = |pid: u32| {
        let p = open(pid)?;
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let known = unsafe { QueryFullProcessImageNameW(p.0, 0, b.as_mut_ptr(), &mut n) } != 0;
        let path = slashes(&text(&b)).to_lowercase();
        known.then(|| path.strip_prefix(&slashes(folder).to_lowercase()).is_some_and(|rest| rest.starts_with('/')))
    };
    let me = std::process::id();
    all().into_iter().map(|a| a.0).filter(|pid| *pid != me && inside(*pid) == Some(true)).map(|pid| pid as i32).collect()
}

pub fn figures(pid: i32) -> Option<Figures> {
    let p = open(pid as u32)?;
    let (mut made, mut ended, mut kernel, mut user, mut now) = (0, 0, 0, 0, 0);
    if unsafe { GetProcessTimes(p.0, &mut made, &mut ended, &mut kernel, &mut user) } == 0 {
        return None;
    }
    unsafe { GetSystemTimeAsFileTime(&mut now) };
    // Times count in parts of 100 nanoseconds.
    let threads = all().iter().find(|a| a.0 == pid as u32).map_or(0, |a| a.1);
    Some(Figures { memory: private(&p), cpu: (kernel + user) as f64 / 1e7, age: now.saturating_sub(made) as f64 / 1e7, threads })
}

#[cfg(test)]
mod tests {
    #[test]
    fn leaves_itself_out() {
        let me = std::env::current_exe().unwrap();
        assert!(!super::from_folder(&me.parent().unwrap().to_string_lossy()).contains(&(std::process::id() as i32)));
        assert!(super::from_folder("C:/Windows").len() > 1);
    }

    #[test]
    fn knows_itself() {
        let f = super::figures(std::process::id() as i32).unwrap();
        assert!(f.memory > 100_000 && f.threads > 0 && f.age < 600.0, "{f:?}");
    }
}
