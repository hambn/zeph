//! The calls of Linux and its relatives.

use std::ffi::{CString, c_char, c_int, c_long, c_void};
use std::io;
use std::ops::Deref;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

unsafe extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, off: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
    fn madvise(addr: *mut c_void, len: usize, advice: c_int) -> c_int;
    fn memfd_create(name: *const c_char, flags: u32) -> c_int;
    fn ftruncate(fd: c_int, len: i64) -> c_int;
    fn poll(fds: *mut PollFd, n: u64, timeout: c_int) -> c_int;
    fn sendmsg(fd: c_int, msg: *const MsgHdr, flags: c_int) -> isize;
    fn recvmsg(fd: c_int, msg: *mut MsgHdr, flags: c_int) -> isize;
    fn pipe2(fds: *mut c_int, flags: c_int) -> c_int;
    fn setsid() -> c_int;
    fn getuid() -> u32;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn malloc_trim(pad: usize) -> c_int;
    fn mallopt(param: c_int, value: c_int) -> c_int;
    fn setpriority(which: c_int, who: u32, prio: c_int) -> c_int;
    fn syscall(num: c_long, ...) -> c_long;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn clock_gettime(clock: c_int, out: *mut [i64; 2]) -> c_int;
}

/// How long the processor worked for the calling thread.
pub fn thread_time() -> std::time::Duration {
    #[cfg(target_os = "linux")]
    const THREAD: c_int = 3;
    #[cfg(not(target_os = "linux"))]
    const THREAD: c_int = 16;
    let mut t = [0i64; 2];
    unsafe { clock_gettime(THREAD, &mut t) };
    std::time::Duration::new(t[0] as u64, t[1] as u32)
}

/// Ask a process to end, or force it to.
pub fn end_process(pid: i32, force: bool) -> bool {
    pid > 1 && unsafe { kill(pid, if force { 9 } else { 15 }) == 0 }
}

/// The code of the money of the user's region: "EUR".
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn money_of_region() -> Option<String> {
    unsafe extern "C" {
        fn newlocale(mask: c_int, name: *const c_char, base: *mut c_void) -> *mut c_void;
        fn freelocale(locale: *mut c_void);
        fn nl_langinfo_l(item: c_int, locale: *mut c_void) -> *const c_char;
    }

    const MONETARY: c_int = 4;
    // SAFETY: the text belongs to the locale, and is copied before that goes.
    let code = unsafe {
        let l = newlocale(1 << MONETARY, c"".as_ptr(), std::ptr::null_mut());
        if l.is_null() {
            return None;
        }
        let code = std::ffi::CStr::from_ptr(nl_langinfo_l(MONETARY << 16, l)).to_string_lossy().trim().to_string();
        freelocale(l);
        code
    };
    (code.len() == 3).then_some(code)
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn money_of_region() -> Option<String> {
    None
}

pub fn uid() -> u32 {
    unsafe { getuid() }
}

/// Keep the allocator from holding one arena per thread.
pub fn tune_memory() {
    unsafe {
        mallopt(-8, 1); // M_ARENA_MAX
        mallopt(-3, 128 * 1024); // M_MMAP_THRESHOLD, fixed so big buffers go straight back
        mallopt(-1, 256 * 1024); // M_TRIM_THRESHOLD
    }
}

/// Give freed heap pages back to the system.
pub fn trim_memory() {
    unsafe { malloc_trim(64 * 1024) };
}

/// Run the calling thread only when nothing else wants the processor.
pub fn lower_priority() {
    #[cfg(target_arch = "x86_64")]
    const GETTID: c_long = 186;
    #[cfg(not(target_arch = "x86_64"))]
    const GETTID: c_long = 178;
    unsafe {
        let tid = syscall(GETTID);
        setpriority(0, tid as u32, 15);
    }
}

/// The same, and for the drive as well: for work that nobody waits for.
pub fn lowest_priority() {
    lower_priority();
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    const IOPRIO_SET: c_long = 251;
    #[cfg(all(target_os = "linux", not(target_arch = "x86_64")))]
    const IOPRIO_SET: c_long = 30;
    // The calling thread, and the class of those that read when nobody else does.
    #[cfg(target_os = "linux")]
    unsafe {
        syscall(IOPRIO_SET, 1 as c_long, 0 as c_long, (3 << 13) as c_long);
    }
}

/// Whether the computer runs from its battery.
pub fn on_battery() -> bool {
    let says = |dir: &Path, what: &str, is: &str| std::fs::read_to_string(dir.join(what)).is_ok_and(|t| t.trim() == is);
    // Mice and keyboards have batteries too, and say that those are theirs.
    let empties = |dir: &Path| says(dir, "type", "Battery") && says(dir, "status", "Discharging") && !says(dir, "scope", "Device");
    std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().any(|e| empties(&e.path()))
}

// ---- memory maps -------------------------------------------------------

/// A mapped region: a read-only file, or shared memory for pixels.
pub struct Map {
    ptr: *mut u8,
    len: usize,
    /// Or it is no file, but this.
    own: Vec<u8>,
}

unsafe impl Send for Map {}
unsafe impl Sync for Map {}

impl Map {
    /// What was read already, in the place of a file.
    pub fn of(mut own: Vec<u8>) -> Map {
        Map { ptr: own.as_mut_ptr(), len: own.len(), own }
    }

    pub fn file(path: &Path) -> io::Result<Map> {
        let file = std::fs::File::open(path)?;
        let len = file.metadata()?.len() as usize;
        Map::fd(file.as_raw_fd(), len, false)
    }

    pub fn fd(fd: RawFd, len: usize, writable: bool) -> io::Result<Map> {
        if len == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let (prot, flags) = if writable { (3, 1) } else { (1, 2) };
        let ptr = unsafe { mmap(std::ptr::null_mut(), len, prot, flags, fd, 0) };
        if ptr as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(Map { ptr: ptr as *mut u8, len, own: Vec::new() })
    }

    /// Only valid on a map opened as writable.
    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr as *mut u32, self.len / 4) }
    }

    /// Drop the pages from this process; a file map reads them back on demand.
    pub fn forget_pages(&self) {
        if self.own.is_empty() {
            unsafe { madvise(self.ptr as *mut c_void, self.len, 4) };
        }
    }
}

impl Deref for Map {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        if self.len > 0 && self.own.is_empty() {
            unsafe { munmap(self.ptr as *mut c_void, self.len) };
        }
    }
}

/// Anonymous memory that can be handed to the compositor.
pub fn shared_memory(len: usize) -> io::Result<OwnedFd> {
    let name = CString::new("zeph").unwrap();
    unsafe {
        let fd = memfd_create(name.as_ptr(), 1);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = OwnedFd::from_raw_fd(fd);
        if ftruncate(fd.as_raw_fd(), len as i64) < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(fd)
    }
}

pub fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    unsafe {
        if pipe2(fds.as_mut_ptr(), 0o2000000) < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])))
    }
}

// ---- waiting -----------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

/// Wait until one of `fds` is readable (or writable where asked), or until
/// `timeout` milliseconds pass. Returns which are ready.
pub fn wait(fds: &[(RawFd, bool)], timeout: Option<u32>) -> Vec<bool> {
    let mut set: Vec<PollFd> =
        fds.iter().map(|&(fd, write)| PollFd { fd, events: if write { 4 } else { 1 }, revents: 0 }).collect();
    let t = timeout.map_or(-1, |t| t.min(i32::MAX as u32) as c_int);
    let n = unsafe { poll(set.as_mut_ptr(), set.len() as u64, t) };
    set.iter().map(|p| n > 0 && p.revents != 0).collect()
}

// ---- sockets that carry file descriptors --------------------------------

#[repr(C)]
struct IoVec {
    base: *mut c_void,
    len: usize,
}

#[repr(C)]
struct MsgHdr {
    name: *mut c_void,
    namelen: u32,
    iov: *mut IoVec,
    iovlen: usize,
    control: *mut c_void,
    controllen: usize,
    flags: c_int,
}

const MAX_FDS: usize = 28;

pub fn send_with_fds(sock: RawFd, data: &[u8], fds: &[RawFd]) -> io::Result<usize> {
    let fds = &fds[..fds.len().min(MAX_FDS)];
    let mut control = [0u64; 2 + MAX_FDS / 2 + 1];
    let mut iov = IoVec { base: data.as_ptr() as *mut c_void, len: data.len() };
    let mut msg = MsgHdr {
        name: std::ptr::null_mut(),
        namelen: 0,
        iov: &mut iov,
        iovlen: 1,
        control: std::ptr::null_mut(),
        controllen: 0,
        flags: 0,
    };
    if !fds.is_empty() {
        let len = 16 + fds.len() * 4;
        control[0] = len as u64;
        control[1] = 1 | (1 << 32); // SOL_SOCKET, SCM_RIGHTS
        unsafe {
            let out = (control.as_mut_ptr() as *mut u8).add(16) as *mut c_int;
            std::ptr::copy_nonoverlapping(fds.as_ptr(), out, fds.len());
        }
        msg.control = control.as_mut_ptr() as *mut c_void;
        msg.controllen = len.next_multiple_of(8);
    }
    let n = unsafe { sendmsg(sock, &msg, 0x4000) }; // MSG_NOSIGNAL
    if n < 0 { Err(io::Error::last_os_error()) } else { Ok(n as usize) }
}

pub fn recv_with_fds(sock: RawFd, buf: &mut [u8], fds: &mut Vec<OwnedFd>, block: bool) -> io::Result<usize> {
    let mut control = [0u64; 2 + MAX_FDS / 2 + 1];
    let mut iov = IoVec { base: buf.as_mut_ptr() as *mut c_void, len: buf.len() };
    let mut msg = MsgHdr {
        name: std::ptr::null_mut(),
        namelen: 0,
        iov: &mut iov,
        iovlen: 1,
        control: control.as_mut_ptr() as *mut c_void,
        controllen: std::mem::size_of_val(&control),
        flags: 0,
    };
    // MSG_CMSG_CLOEXEC, MSG_DONTWAIT
    let n = unsafe { recvmsg(sock, &mut msg, 0x4000_0000 | if block { 0 } else { 0x40 }) };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut at = 0;
    while at + 16 <= msg.controllen {
        let len = control[at / 8] as usize;
        if len < 16 {
            break;
        }
        if control[at / 8 + 1] == 1 | (1 << 32) {
            let count = (len - 16) / 4;
            let from = unsafe { (control.as_ptr() as *const u8).add(at + 16) as *const c_int };
            for i in 0..count {
                fds.push(unsafe { OwnedFd::from_raw_fd(*from.add(i)) });
            }
        }
        at += len.next_multiple_of(8);
    }
    Ok(n as usize)
}

// ---- programs ----------------------------------------------------------

/// Keep a program from opening a console of its own. Only Windows does that.
pub fn windowless(cmd: &mut Command) -> &mut Command {
    cmd
}

/// Let `end_group` reach a program and all that it starts.
pub fn own_group(cmd: &mut Command) -> &mut Command {
    cmd.process_group(0)
}

pub fn end_group(pid: u32) {
    unsafe { kill(-(pid as c_int), 9) };
}

/// Leave this open for the program that takes the place of this one.
pub fn pass_on(fd: RawFd) -> io::Result<()> {
    // F_SETFD
    if unsafe { fcntl(fd, 2, 0 as c_int) } < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// Own what the program before left open, and keep it from any other.
pub fn take_over(fd: RawFd) -> io::Result<OwnedFd> {
    // F_SETFD, FD_CLOEXEC
    if fd < 3 || unsafe { fcntl(fd, 2, 1 as c_int) } < 0 {
        return Err(io::Error::other("nothing was left open"));
    }
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Start a program that outlives this one. Returns its process id.
pub fn spawn_detached(cmd: &mut Command) -> io::Result<u32> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe {
        cmd.pre_exec(|| {
            setsid();
            Ok(())
        });
    }
    let child = cmd.spawn()?;
    let pid = child.id();
    crate::remember_child(child);
    Ok(pid)
}
