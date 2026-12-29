//! Windows: what every other part needs to call it. Each part declares the
//! functions it uses itself, straight from the DLLs.

pub mod com;
pub mod journal;
pub mod registry;
pub mod shared;

pub use com::{Com, Guid, Hstring};

/// Any kind of Windows handle.
pub type Handle = isize;

/// Text as Windows wants it: UTF-16 with a zero at the end.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// UTF-16 up to the first zero.
pub fn text(w: &[u16]) -> String {
    String::from_utf16_lossy(&w[..w.iter().position(|c| *c == 0).unwrap_or(w.len())])
}

/// The text that a pointer from Windows leads to; empty for a null one.
///
/// # Safety
/// `p` is null or points to UTF-16 that ends with a zero.
pub unsafe fn text_at(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe {
        let n = (0..).take_while(|i| *p.add(*i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

/// A path with the separators this program uses inside: C:/Users/Ada.
pub fn slashes(path: &str) -> String {
    path.replace('\\', "/")
}

/// A path as Windows writes it: C:\Users\Ada.
pub fn backslashes(path: &str) -> String {
    path.replace('/', "\\")
}

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CloseHandle(h: Handle) -> i32;
}

/// A handle that is closed when it is no longer needed.
pub struct Owned(pub Handle);

impl Owned {
    /// Nothing for the two values that stand for a failure.
    pub fn new(h: Handle) -> Option<Owned> {
        (h != 0 && h != -1).then_some(Owned(h))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
