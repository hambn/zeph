//! Objects of Windows: COM, and WinRT on top of it. An object is a pointer to a
//! table of functions, and [`call!`](crate::call) calls one by its place there.

use super::{text_at, wide};
use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Guid {
    a: u32,
    b: u16,
    c: u16,
    d: [u8; 8],
}

impl Guid {
    /// From the digits as they are written: 0x00000000_0000_0000_C000_000000000046.
    pub const fn new(n: u128) -> Guid {
        Guid { a: (n >> 96) as u32, b: (n >> 80) as u16, c: (n >> 64) as u16, d: (n as u64).to_be_bytes() }
    }
}

#[link(name = "ole32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, how: u32) -> i32;
    fn CoCreateInstance(class: *const Guid, outer: *mut c_void, context: u32, iid: *const Guid, out: *mut *mut c_void) -> i32;
    fn CoTaskMemFree(p: *mut c_void);
}

#[link(name = "api-ms-win-core-winrt-l1-1-0", kind = "raw-dylib")]
unsafe extern "system" {
    fn RoGetActivationFactory(class: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> i32;
    fn RoActivateInstance(class: *mut c_void, out: *mut *mut c_void) -> i32;
}

#[link(name = "api-ms-win-core-winrt-string-l1-1-0", kind = "raw-dylib")]
unsafe extern "system" {
    fn WindowsCreateString(p: *const u16, n: u32, out: *mut *mut c_void) -> i32;
    fn WindowsDeleteString(s: *mut c_void) -> i32;
    fn WindowsGetStringRawBuffer(s: *mut c_void, n: *mut u32) -> *const u16;
}

thread_local! {
    // The shell's objects want a thread with messages of its own (an STA).
    static STARTED: i32 = unsafe { CoInitializeEx(null_mut(), 2) };
}

/// Make objects usable on this thread. Asking again costs nothing.
pub fn begin() {
    STARTED.with(|_| {});
}

/// An object, let go of when dropped.
pub struct Com(NonNull<c_void>);

impl Com {
    /// Take over a pointer that a call handed out.
    ///
    /// # Safety
    /// `p` is null or an object that this program holds a reference to.
    pub unsafe fn own(p: *mut c_void) -> Option<Com> {
        NonNull::new(p).map(Com)
    }

    /// A new object of a class.
    pub fn create(class: &Guid, iid: &Guid) -> Option<Com> {
        begin();
        Com::out(|p| unsafe { CoCreateInstance(class, null_mut(), 1 | 4, iid, p) })
    }

    /// The object behind the static functions of a WinRT class.
    pub fn factory(class: &str, iid: &Guid) -> Option<Com> {
        begin();
        let name = Hstring::new(class);
        Com::out(|p| unsafe { RoGetActivationFactory(name.0, iid, p) })
    }

    /// A new object of a WinRT class that needs nothing to start with.
    pub fn activate(class: &str) -> Option<Com> {
        begin();
        let name = Hstring::new(class);
        Com::out(|p| unsafe { RoActivateInstance(name.0, p) })
    }

    /// What a call puts into the pointer it is given, if it went well.
    pub fn out(call: impl FnOnce(*mut *mut c_void) -> i32) -> Option<Com> {
        let mut p = null_mut();
        let ok = call(&mut p) >= 0;
        NonNull::new(p).filter(|_| ok).map(Com)
    }

    /// The same object, seen as something else.
    pub fn query(&self, iid: &Guid) -> Option<Com> {
        Com::out(|p| crate::call!(self, 0, iid => *const Guid, p => *mut *mut c_void))
    }

    pub fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}

impl Clone for Com {
    fn clone(&self) -> Com {
        crate::call!(self, 1);
        Com(self.0)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        crate::call!(self, 2);
    }
}

/// Call the function at a place in an object's table:
/// `call!(item, 5, 0 => i32, &mut out => *mut u32)`. Gives its HRESULT.
#[macro_export]
macro_rules! call {
    ($object:expr, $place:expr $(, $value:expr => $type:ty)* $(,)?) => {{
        let raw = $object.raw();
        #[allow(unused_unsafe)]
        unsafe {
            let table = *(raw as *const *const *const std::ffi::c_void);
            let f: unsafe extern "system" fn(*mut std::ffi::c_void $(, $type)*) -> i32 = std::mem::transmute(*table.add($place));
            f(raw $(, $value)*)
        }
    }};
}

/// Text as WinRT passes it around.
pub struct Hstring(pub *mut c_void);

impl Hstring {
    pub fn new(s: &str) -> Hstring {
        let w = wide(s);
        let mut p = null_mut();
        unsafe { WindowsCreateString(w.as_ptr(), w.len() as u32 - 1, &mut p) };
        Hstring(p)
    }

    /// The text a call puts into the pointer it is given.
    pub fn out(call: impl FnOnce(*mut *mut c_void) -> i32) -> Option<String> {
        let mut s = Hstring(null_mut());
        (call(&mut s.0) >= 0).then(|| s.text())
    }

    pub fn text(&self) -> String {
        let mut n = 0;
        unsafe {
            let p = WindowsGetStringRawBuffer(self.0, &mut n);
            if n == 0 { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(p, n as usize)) }
        }
    }
}

impl Drop for Hstring {
    fn drop(&mut self) {
        unsafe { WindowsDeleteString(self.0) };
    }
}

/// The text a COM call puts into the pointer it is given, which is freed.
pub fn text_out(call: impl FnOnce(*mut *mut u16) -> i32) -> Option<String> {
    let mut p: *mut u16 = null_mut();
    let ok = call(&mut p) >= 0;
    let s = (ok && !p.is_null()).then(|| unsafe { text_at(p) });
    unsafe { CoTaskMemFree(p.cast()) };
    s
}

/// Give back memory that a COM call handed out.
///
/// # Safety
/// `p` is null or came from such a call, and is not used again.
pub unsafe fn free(p: *mut c_void) {
    unsafe { CoTaskMemFree(p) };
}
