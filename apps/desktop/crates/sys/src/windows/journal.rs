//! What changed on a drive. NTFS writes down every new, renamed and deleted
//! file by itself; since Windows 10 any user may read that, no administrator
//! is needed, and nothing has to run meanwhile.

use super::{Handle, Owned, slashes, wide};
use std::collections::HashSet;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateFileW(name: *const u16, access: u32, share: u32, security: *const u8, how: u32, flags: u32, template: Handle) -> Handle;
    fn DeviceIoControl(h: Handle, code: u32, input: *const c_void, inlen: u32, out: *mut c_void, outlen: u32, got: *mut u32, wait: *mut c_void) -> i32;
    fn OpenFileById(volume: Handle, id: *const Id, access: u32, share: u32, security: *const u8, flags: u32) -> Handle;
    fn GetFinalPathNameByHandleW(h: Handle, out: *mut u16, len: u32, flags: u32) -> u32;
}

const QUERY: u32 = 0x900F4;
const READ_AS_USER: u32 = 0x903AB;
const SHARE_ALL: u32 = 7;
const FOR_FOLDERS: u32 = 0x0200_0000;

const MADE: u32 = 0x100;
const DELETED: u32 = 0x200;
const OLD_NAME: u32 = 0x1000;
const NEW_NAME: u32 = 0x2000;
const REASONS: u32 = MADE | DELETED | OLD_NAME | NEW_NAME;
const FOLDER: u32 = 0x10;

/// FILE_ID_DESCRIPTOR with a file's number.
#[repr(C)]
struct Id {
    size: u32,
    sort: u32,
    number: u64,
    rest: u64,
}

#[repr(C)]
#[derive(Default)]
struct State {
    id: u64,
    first: i64,
    next: i64,
    rest: [u64; 4],
}

#[repr(C)]
struct Ask {
    from: i64,
    reasons: u32,
    only_closed: u32,
    timeout: u64,
    wait_for: u64,
    id: u64,
    versions: [u16; 2],
}

/// Folders, by their numbers.
#[derive(Default, Debug)]
pub struct Changes {
    /// Something in them got or lost a name.
    pub folders: HashSet<u64>,
    /// Themselves made, or given another name.
    pub new: HashSet<u64>,
}

/// The list that one drive keeps of its changes.
pub struct Journal {
    drive: Owned,
    /// Another number means that it was begun anew.
    pub id: u64,
    first: i64,
    /// Where the next change will be written.
    pub next: i64,
}

impl Journal {
    /// Of the drive with this folder: "C:/". None where the drive keeps no list.
    pub fn of(root: &str) -> Option<Journal> {
        let drive = Owned::new(unsafe { CreateFileW(wide(root).as_ptr(), 0x10_0021, SHARE_ALL, null(), 3, FOR_FOLDERS, 0) })?; // to list, enter and wait
        let mut s = State::default();
        let mut got = 0;
        let ok = unsafe { DeviceIoControl(drive.0, QUERY, null(), 0, (&raw mut s).cast(), size_of::<State>() as u32, &mut got, null_mut()) };
        (ok != 0).then_some(Journal { drive, id: s.id, first: s.first, next: s.next })
    }

    /// What changed from there up to now. None when the list no longer goes
    /// back that far.
    pub fn since(&self, id: u64, from: i64) -> Option<Changes> {
        if id != self.id || from < self.first || from > self.next {
            return None;
        }
        let mut out = Changes::default();
        let mut room = vec![0u64; 8192];
        let mut ask = Ask { from, reasons: REASONS, only_closed: 0, timeout: 0, wait_for: 0, id, versions: [2, 2] };
        while ask.from < self.next {
            let mut got = 0;
            let ok = unsafe { DeviceIoControl(self.drive.0, READ_AS_USER, (&raw const ask).cast(), size_of::<Ask>() as u32, room.as_mut_ptr().cast(), (room.len() * 8) as u32, &mut got, null_mut()) };
            let b = unsafe { std::slice::from_raw_parts(room.as_ptr().cast::<u8>(), got as usize) };
            if ok == 0 || b.len() < 8 {
                return None;
            }
            let next = i64::from_le_bytes(b[..8].try_into().unwrap());
            read(&b[8..], &mut out);
            if next <= ask.from {
                break;
            }
            ask.from = next;
        }
        Some(out)
    }

    /// Where the folder with this number is now.
    pub fn path(&self, folder: u64) -> Option<String> {
        let id = Id { size: size_of::<Id>() as u32, sort: 0, number: folder, rest: 0 };
        let f = Owned::new(unsafe { OpenFileById(self.drive.0, &id, 0x80, SHARE_ALL, null(), FOR_FOLDERS) })?; // to read its attributes
        let mut out = vec![0u16; 1024];
        let mut n = unsafe { GetFinalPathNameByHandleW(f.0, out.as_mut_ptr(), out.len() as u32, 0) } as usize;
        if n > out.len() {
            out.resize(n, 0);
            n = unsafe { GetFinalPathNameByHandleW(f.0, out.as_mut_ptr(), out.len() as u32, 0) } as usize;
        }
        let p = String::from_utf16(out.get(..n).filter(|p| !p.is_empty())?).ok()?;
        Some(slashes(p.strip_prefix("\\\\?\\").unwrap_or(&p)))
    }
}

/// The records of one answer. Names are left out of it for ordinary users.
fn read(mut b: &[u8], out: &mut Changes) {
    let four = |b: &[u8], i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let eight = |b: &[u8], i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
    while b.len() >= 60 {
        let len = four(b, 0) as usize;
        if len < 60 || len > b.len() {
            return;
        }
        out.folders.insert(eight(b, 16));
        // The last of these reasons may come with the older ones.
        if four(b, 52) & FOLDER != 0 && four(b, 40) & (MADE | NEW_NAME) != 0 {
            out.new.insert(eight(b, 8));
        }
        b = &b[len..];
    }
}
