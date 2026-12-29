//! The Wayland wire format over its Unix socket.

use std::collections::VecDeque;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;

pub struct Wire {
    sock: UnixStream,
    out: Vec<u8>,
    out_fds: Vec<OwnedFd>,
    buf: Vec<u8>,
    at: usize,
    pub fds: VecDeque<OwnedFd>,
    next: u32,
    free: Vec<u32>,
}

/// One request being written. Its size is filled in when dropped.
pub struct Request<'a> {
    w: &'a mut Wire,
    start: usize,
}

impl Request<'_> {
    pub fn u(self, v: u32) -> Self {
        self.w.out.extend_from_slice(&v.to_ne_bytes());
        self
    }

    pub fn i(self, v: i32) -> Self {
        self.u(v as u32)
    }

    pub fn fixed(self, v: f32) -> Self {
        self.i((v * 256.0) as i32)
    }

    pub fn s(self, v: &str) -> Self {
        let n = v.len() + 1;
        self.w.out.extend_from_slice(&(n as u32).to_ne_bytes());
        self.w.out.extend_from_slice(v.as_bytes());
        self.w.out.resize(self.w.out.len() + 1 + (4 - n % 4) % 4, 0);
        self
    }

    pub fn fd(self, fd: OwnedFd) -> Self {
        self.w.out_fds.push(fd);
        self
    }
}

impl Drop for Request<'_> {
    fn drop(&mut self) {
        let len = (self.w.out.len() - self.start) as u32;
        let op = u32::from_ne_bytes(self.w.out[self.start + 4..self.start + 8].try_into().unwrap());
        self.w.out[self.start + 4..self.start + 8].copy_from_slice(&(len << 16 | op).to_ne_bytes());
    }
}

/// The arguments of an event, read in order.
pub struct Args {
    data: Vec<u8>,
    at: usize,
}

impl Args {
    pub fn u(&mut self) -> u32 {
        let v = self.data.get(self.at..self.at + 4).map_or(0, |b| u32::from_ne_bytes(b.try_into().unwrap()));
        self.at += 4;
        v
    }

    pub fn i(&mut self) -> i32 {
        self.u() as i32
    }

    pub fn fixed(&mut self) -> f32 {
        self.i() as f32 / 256.0
    }

    pub fn bytes(&mut self) -> &[u8] {
        let n = self.u() as usize;
        let s = self.at;
        self.at += n.next_multiple_of(4);
        self.data.get(s..s + n).unwrap_or(&[])
    }

    /// A list of numbers.
    pub fn list(&mut self) -> Vec<u32> {
        self.bytes().chunks_exact(4).map(|b| u32::from_ne_bytes(b.try_into().unwrap())).collect()
    }

    pub fn s(&mut self) -> String {
        let b = self.bytes();
        String::from_utf8_lossy(b.strip_suffix(&[0]).unwrap_or(b)).into_owned()
    }
}

impl Wire {
    pub fn connect() -> io::Result<Wire> {
        let sock = if let Some(fd) = std::env::var("WAYLAND_SOCKET").ok().and_then(|v| v.parse::<i32>().ok()) {
            unsafe { std::os::fd::FromRawFd::from_raw_fd(fd) }
        } else {
            let name = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
            let path = if name.starts_with('/') { name.into() } else { std::path::Path::new(&std::env::var("XDG_RUNTIME_DIR").unwrap_or_default()).join(name) };
            UnixStream::connect(path)?
        };
        Ok(Wire::over(sock, 2))
    }

    /// The connection of the program that ran here before, which used the ids
    /// below `next`.
    pub fn adopt(fd: RawFd, next: u32) -> io::Result<Wire> {
        Ok(Wire::over(sys::take_over(fd)?.into(), next))
    }

    fn over(sock: UnixStream, next: u32) -> Wire {
        Wire { sock, out: Vec::new(), out_fds: Vec::new(), buf: Vec::new(), at: 0, fds: VecDeque::new(), next, free: Vec::new() }
    }

    /// The first id that was never used.
    pub fn next_id(&self) -> u32 {
        self.next
    }

    /// Whether every event that has arrived was read to its end.
    pub fn all_read(&self) -> bool {
        self.at == self.buf.len() && self.fds.is_empty()
    }

    pub fn fd(&self) -> RawFd {
        self.sock.as_raw_fd()
    }

    pub fn id(&mut self) -> u32 {
        self.free.pop().unwrap_or_else(|| {
            self.next += 1;
            self.next - 1
        })
    }

    /// The compositor forgot this id, so it can be used again.
    pub fn recycle(&mut self, id: u32) {
        self.free.push(id);
    }

    pub fn req(&mut self, object: u32, op: u16) -> Request<'_> {
        let start = self.out.len();
        self.out.extend_from_slice(&object.to_ne_bytes());
        self.out.extend_from_slice(&(op as u32).to_ne_bytes());
        Request { w: self, start }
    }

    pub fn flush(&mut self) -> io::Result<()> {
        let mut sent = 0;
        while sent < self.out.len() {
            let fds: Vec<RawFd> = self.out_fds.iter().take(28).map(|f| f.as_raw_fd()).collect();
            match sys::send_with_fds(self.fd(), &self.out[sent..], &fds) {
                Ok(n) => {
                    sent += n;
                    self.out_fds.drain(..fds.len());
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    sys::wait(&[(self.fd(), true)], Some(1000));
                }
                Err(e) => return Err(e),
            }
        }
        self.out.clear();
        Ok(())
    }

    /// Take in whatever has arrived without waiting for more.
    pub fn fill(&mut self) -> io::Result<()> {
        let mut b = [0u8; 16384];
        loop {
            let mut fds = Vec::new();
            match sys::recv_with_fds(self.fd(), &mut b, &mut fds, false) {
                Ok(0) => return Err(io::ErrorKind::ConnectionReset.into()),
                Ok(n) => {
                    self.buf.extend_from_slice(&b[..n]);
                    self.fds.extend(fds);
                    if n < b.len() {
                        return Ok(());
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }

    /// The next complete event: object, opcode, arguments.
    pub fn next(&mut self) -> Option<(u32, u16, Args)> {
        let b = &self.buf[self.at..];
        if b.len() < 8 {
            if b.is_empty() {
                self.buf.clear();
                self.at = 0;
            }
            return None;
        }
        let object = u32::from_ne_bytes(b[..4].try_into().unwrap());
        let head = u32::from_ne_bytes(b[4..8].try_into().unwrap());
        let len = (head >> 16) as usize;
        if len < 8 || b.len() < len {
            return None;
        }
        let args = Args { data: b[8..len].to_vec(), at: 0 };
        self.at += len;
        Some((object, head as u16, args))
    }
}
