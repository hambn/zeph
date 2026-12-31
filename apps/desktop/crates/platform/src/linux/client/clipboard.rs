//! Copying, and what others copied.

use super::{Client, Is};
use crate::linux::wire::Args;
use host::Clip;
use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::Arc;

impl Client {
    /// Whether something copied or dragged from here can still be asked for.
    pub fn holds_copy(&self) -> bool {
        !self.sources.is_empty() || self.drag.is_some()
    }

    /// Hand out a copy until something else is copied.
    pub(super) fn offer_copy(&mut self, c: &Clip) {
        let control = self.device != 0;
        let m = if control { self.g.data_control } else { self.g.data_manager };
        if m == 0 {
            return;
        }
        let s = self.new(Is::Source);
        self.w.req(m, 0).u(s);
        let types: Vec<&str> = match c {
            Clip::Text(_) => vec!["text/plain;charset=utf-8", "text/plain", "UTF8_STRING", "STRING", "TEXT"],
            Clip::Image(_, t) => vec![t.as_str()],
            Clip::Files(_) => vec!["text/uri-list", "x-special/gnome-copied-files", "text/plain;charset=utf-8", "text/plain"],
        };
        let own = own_mark();
        for t in types.into_iter().chain([own.as_str()]) {
            self.w.req(s, 0).s(t);
        }
        if control {
            let d = self.device;
            self.w.req(d, 0).u(s);
        } else {
            let (d, serial) = (self.plain_device, self.serial);
            self.w.req(d, 1).u(s).u(serial);
        }
        self.sources.insert(s, Arc::new(c.clone()));
        let _ = self.w.flush();
    }

    /// What there is to paste, from either protocol.
    pub(super) fn device_event(&mut self, op: u16, mut a: Args) {
        let control = self.device != 0;
        match op {
            0 => {
                let o = a.u();
                self.is.insert(o, Is::Offer);
                self.offers.insert(o, Vec::new());
            }
            1 if control => self.selection(a.u()),
            5 if !control => self.selection(a.u()),
            // The one for what is only marked, which nobody asked to copy.
            3 if control => self.drop_offer(a.u()),
            1 | 2 if !control => self.dragged_over(op, &mut a),
            _ => {}
        }
    }

    fn drop_offer(&mut self, o: u32) {
        if o != 0 && self.offers.remove(&o).is_some() {
            // The plain protocol has one request more in front.
            self.destroy(o, if self.device == 0 { 2 } else { 1 });
        }
    }

    fn selection(&mut self, o: u32) {
        // Offers for earlier selections are finished with.
        for old in self.offers.keys().copied().filter(|k| *k != o).collect::<Vec<_>>() {
            self.drop_offer(old);
        }
        let Some(types) = self.offers.get(&o).cloned() else { return };
        // Our own copies come back here too; the interface has them already.
        // The launcher and the app are two programs, and each sees the other's.
        let own = own_mark();
        if types.iter().any(|t| *t == own) {
            return;
        }
        let has = |t: &str| types.iter().any(|m| m == t);
        let pick = ["text/uri-list", "image/png", "image/jpeg", "image/webp", "text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
        // A browser offers an image together with its address, a page its text.
        let Some(mime) = pick.into_iter().find(|t| has(t) && !(self.no_pictures && t.starts_with("image/"))) else { return };
        let secret = has("x-kde-passwordManagerHint").then(|| self.receive(o, "x-kde-passwordManagerHint")).flatten();
        let Some(data) = self.receive(o, mime) else { return };
        let (tx, waker) = (self.clips.0.clone(), self.waker());
        let _ = std::thread::Builder::new().stack_size(128 * 1024).spawn(move || {
            if secret.is_some_and(|s| read_all(s, 64).is_some_and(|v| v.starts_with(b"secret"))) {
                return;
            }
            let clip = read_all(data, 32 << 20).filter(|d| !d.is_empty()).and_then(|d| match mime {
                "text/uri-list" => {
                    let v: Vec<String> = String::from_utf8_lossy(&d).lines().filter_map(|l| l.trim().strip_prefix("file://")).map(decode_url).collect();
                    (!v.is_empty()).then_some(Clip::Files(v))
                }
                m if m.starts_with("image/") => Some(Clip::Image(Arc::new(d), m.to_string())),
                _ => Some(Clip::Text(String::from_utf8_lossy(&d).trim_end_matches('\0').to_string())),
            });
            let _ = tx.send(clip);
            waker.wake();
        });
    }

    fn receive(&mut self, offer: u32, mime: &str) -> Option<OwnedFd> {
        let (r, w) = sys::pipe().ok()?;
        self.w.req(offer, if self.device == 0 { 1 } else { 0 }).s(mime).fd(w);
        Some(r)
    }

    pub(super) fn source_event(&mut self, id: u32, op: u16, mut a: Args) {
        // The plain protocol has one event more in front of these.
        let op = if self.device == 0 { op.wrapping_sub(1) } else { op };
        match op {
            0 => {
                let mime = a.s();
                let (Some(fd), Some(c)) = (self.w.fds.pop_front(), self.sources.get(&id).cloned()) else { return };
                give(c, mime, fd);
            }
            1 => {
                self.sources.remove(&id);
                self.destroy(id, 1);
            }
            _ => {}
        }
    }
}

/// Write it where it was asked for, however long the other side takes.
pub(super) fn give(c: Arc<Clip>, mime: String, fd: OwnedFd) {
    let _ = std::thread::Builder::new().stack_size(128 * 1024).spawn(move || {
        use std::io::Write;
        let mut f = std::fs::File::from(fd);
        let _ = match &*c {
            Clip::Text(t) => f.write_all(t.as_bytes()),
            Clip::Image(d, _) => f.write_all(d),
            Clip::Files(v) if mime == "text/uri-list" => f.write_all(v.iter().map(|p| format!("file://{}\r\n", encode_url(p))).collect::<String>().as_bytes()),
            Clip::Files(v) if mime == "x-special/gnome-copied-files" => {
                f.write_all(format!("copy\n{}", v.iter().map(|p| format!("file://{}", encode_url(p))).collect::<Vec<_>>().join("\n")).as_bytes())
            }
            Clip::Files(v) => f.write_all(v.join("\n").as_bytes()),
        };
    });
}

/// What marks a copy as made by this very process.
fn own_mark() -> String {
    format!("application/x-zeph-{}", std::process::id())
}

fn read_all(fd: OwnedFd, limit: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::from(fd);
    let mut out = Vec::new();
    let mut b = vec![0u8; 65536];
    loop {
        // An application that never answers must not hold this thread forever.
        if !sys::wait(&[(f.as_raw_fd(), false)], Some(3000))[0] {
            return None;
        }
        match f.read(&mut b) {
            Ok(0) => return Some(out),
            Ok(n) => out.extend_from_slice(&b[..n]),
            Err(_) => return None,
        }
        if out.len() > limit {
            return None;
        }
    }
}

pub fn decode_url(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn encode_url(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
