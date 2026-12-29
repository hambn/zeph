//! What a program is called: by its id among the installed ones, or by what its
//! file says of itself.

use engine::shell::{DESCRIPTION, Item};
use std::collections::HashMap;
use std::sync::Mutex;
use sys::windows::{Handle, Owned, text};

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn OpenProcess(rights: u32, inherit: i32, pid: u32) -> Handle;
    fn QueryFullProcessImageNameW(h: Handle, how: u32, out: *mut u16, len: *mut u32) -> i32;
    fn GetApplicationUserModelId(h: Handle, len: *mut u32, out: *mut u16) -> i32;
}

/// Asking the shell takes a moment, and the names stay the same.
fn kept(key: &str, ask: impl FnOnce() -> String) -> String {
    static NAMES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    if let Some(n) = NAMES.lock().unwrap().get_or_insert_default().get(key) {
        return n.clone();
    }
    let n = ask();
    NAMES.lock().unwrap().get_or_insert_default().insert(key.into(), n.clone());
    n
}

fn plain(program: &str) -> String {
    let n = program.strip_suffix(".exe").unwrap_or(program);
    let mut c = n.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// By its id: "MSEdge", "Spotify.exe" or "Maker.Program_abc!App".
pub fn of_app(id: &str) -> String {
    kept(id, || Item::named(&format!("shell:AppsFolder\\{id}")).map(|i| i.name()).filter(|n| !n.is_empty()).unwrap_or_else(|| plain(id)))
}

/// The name of a running program, and its file's without the ending.
pub fn of_process(pid: u32) -> Option<(String, String)> {
    let p = Owned::new(unsafe { OpenProcess(0x1000, 0, pid) })?;
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    if unsafe { QueryFullProcessImageNameW(p.0, 0, b.as_mut_ptr(), &mut n) } == 0 {
        return None;
    }
    let path = text(&b);
    let file = path.rsplit('\\').next().unwrap_or("").to_string();
    let mut id = [0u16; 256];
    let mut n = id.len() as u32;
    // Those of the Store run with an id of their own.
    let name = if unsafe { GetApplicationUserModelId(p.0, &mut n, id.as_mut_ptr()) } == 0 {
        of_app(&text(&id))
    } else {
        kept(&path, || Item::named(&path).and_then(|i| i.text(&DESCRIPTION)).unwrap_or_else(|| plain(&file)))
    };
    Some((name, file.strip_suffix(".exe").unwrap_or(&file).to_lowercase()))
}
