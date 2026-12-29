//! The registry: reading it, and writing this program's own few values.

use super::{Handle, text, wide};
use std::ptr::{null, null_mut};

/// Where a path starts.
#[derive(Clone, Copy)]
pub enum Root {
    /// HKEY_CLASSES_ROOT: kinds of files.
    Classes = 0x8000_0000,
    /// HKEY_CURRENT_USER
    User = 0x8000_0001,
    /// HKEY_LOCAL_MACHINE
    Machine = 0x8000_0002,
}

#[link(name = "advapi32", kind = "raw-dylib")]
unsafe extern "system" {
    fn RegOpenKeyExW(key: Handle, path: *const u16, options: u32, access: u32, out: *mut Handle) -> i32;
    fn RegCreateKeyExW(key: Handle, path: *const u16, reserved: u32, class: *const u16, options: u32, access: u32, security: *const u8, out: *mut Handle, made: *mut u32) -> i32;
    fn RegCloseKey(key: Handle) -> i32;
    fn RegQueryValueExW(key: Handle, name: *const u16, reserved: *mut u32, kind: *mut u32, data: *mut u8, len: *mut u32) -> i32;
    fn RegSetValueExW(key: Handle, name: *const u16, reserved: u32, kind: u32, data: *const u8, len: u32) -> i32;
    fn RegDeleteValueW(key: Handle, name: *const u16) -> i32;
    fn RegDeleteTreeW(key: Handle, path: *const u16) -> i32;
    fn RegEnumKeyExW(key: Handle, i: u32, name: *mut u16, len: *mut u32, reserved: *mut u32, class: *mut u16, class_len: *mut u32, time: *mut u64) -> i32;
    fn RegEnumValueW(key: Handle, i: u32, name: *mut u16, len: *mut u32, reserved: *mut u32, kind: *mut u32, data: *mut u8, data_len: *mut u32) -> i32;
}

const READ: u32 = 0x20019;
const WRITE: u32 = 0x20006;
const SZ: u32 = 1;
const EXPAND: u32 = 2;
const DWORD: u32 = 4;

struct Key(Handle);

impl Key {
    fn open(root: Root, path: &str, access: u32) -> Option<Key> {
        let mut k = 0;
        (unsafe { RegOpenKeyExW(root as u32 as i32 as isize, wide(path).as_ptr(), 0, access, &mut k) } == 0).then_some(Key(k))
    }

    fn make(root: Root, path: &str) -> Option<Key> {
        let mut k = 0;
        (unsafe { RegCreateKeyExW(root as u32 as i32 as isize, wide(path).as_ptr(), 0, null(), 0, WRITE, null(), &mut k, null_mut()) } == 0).then_some(Key(k))
    }

    fn set(&self, name: &str, kind: u32, data: &[u8]) -> bool {
        unsafe { RegSetValueExW(self.0, wide(name).as_ptr(), 0, kind, data.as_ptr(), data.len() as u32) == 0 }
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

/// A value's kind and bytes. An empty name is the key's own value.
fn read(root: Root, path: &str, name: &str) -> Option<(u32, Vec<u8>)> {
    let k = Key::open(root, path, READ)?;
    let name = wide(name);
    let (mut kind, mut len) = (0, 0);
    unsafe {
        if RegQueryValueExW(k.0, name.as_ptr(), null_mut(), &mut kind, null_mut(), &mut len) != 0 {
            return None;
        }
        let mut data = vec![0; len as usize + 2];
        len = data.len() as u32;
        if RegQueryValueExW(k.0, name.as_ptr(), null_mut(), &mut kind, data.as_mut_ptr(), &mut len) != 0 {
            return None;
        }
        data.truncate(len as usize);
        Some((kind, data))
    }
}

pub fn string(root: Root, path: &str, name: &str) -> Option<String> {
    let (kind, data) = read(root, path, name)?;
    let w: Vec<u16> = data.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
    match kind {
        SZ => Some(text(&w)),
        EXPAND => Some(super::shared::expand(&text(&w))),
        _ => None,
    }
}

pub fn number(root: Root, path: &str, name: &str) -> Option<u32> {
    let (kind, data) = read(root, path, name)?;
    (kind == DWORD).then(|| data.get(..4).map(|b| u32::from_le_bytes(b.try_into().unwrap())))?
}

pub fn bytes(root: Root, path: &str, name: &str) -> Option<Vec<u8>> {
    read(root, path, name).map(|v| v.1)
}

pub fn set_string(root: Root, path: &str, name: &str, value: &str) -> bool {
    let data: Vec<u8> = wide(value).iter().flat_map(|c| c.to_le_bytes()).collect();
    Key::make(root, path).is_some_and(|k| k.set(name, SZ, &data))
}

pub fn set_number(root: Root, path: &str, name: &str, value: u32) -> bool {
    Key::make(root, path).is_some_and(|k| k.set(name, DWORD, &value.to_le_bytes()))
}

pub fn set_bytes(root: Root, path: &str, name: &str, value: &[u8]) -> bool {
    Key::make(root, path).is_some_and(|k| k.set(name, 3, value))
}

/// Remove one value. Whether it was there.
pub fn remove_value(root: Root, path: &str, name: &str) -> bool {
    Key::open(root, path, WRITE).is_some_and(|k| unsafe { RegDeleteValueW(k.0, wide(name).as_ptr()) == 0 })
}

/// Remove a key with everything under it. Whether it was there.
pub fn remove(root: Root, path: &str) -> bool {
    unsafe { RegDeleteTreeW(root as u32 as i32 as isize, wide(path).as_ptr()) == 0 }
}

pub fn exists(root: Root, path: &str) -> bool {
    Key::open(root, path, READ).is_some()
}

/// The keys right under a key.
pub fn keys(root: Root, path: &str) -> Vec<String> {
    let Some(k) = Key::open(root, path, READ) else { return Vec::new() };
    (0..)
        .map_while(|i| {
            let mut name = [0u16; 256];
            let mut n = 256;
            (unsafe { RegEnumKeyExW(k.0, i, name.as_mut_ptr(), &mut n, null_mut(), null_mut(), null_mut(), null_mut()) } == 0).then(|| text(&name[..n as usize]))
        })
        .collect()
}

/// The names of a key's values.
pub fn values(root: Root, path: &str) -> Vec<String> {
    let Some(k) = Key::open(root, path, READ) else { return Vec::new() };
    let mut name = vec![0u16; 16384];
    (0..)
        .map_while(|i| {
            let mut n = name.len() as u32;
            (unsafe { RegEnumValueW(k.0, i, name.as_mut_ptr(), &mut n, null_mut(), null_mut(), null_mut(), null_mut()) } == 0).then(|| text(&name[..n as usize]))
        })
        .collect()
}
