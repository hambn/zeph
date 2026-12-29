//! D-Bus: just enough to call the desktop's services and hear their answers.

mod value;
mod wire;
pub use value::{V, options, s, var};

use wire::{Reader, pad, put};
use std::collections::VecDeque;
use std::io::{Error, Read, Result, Write};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub struct Message {
    kind: u8,
    reply: u32,
    pub path: String,
    pub member: String,
    pub sender: String,
    pub error: String,
    pub body: Vec<V>,
    pub fds: Vec<OwnedFd>,
}

pub struct Bus {
    sock: UnixStream,
    serial: u32,
    pub name: String,
    input: Vec<u8>,
    fds: VecDeque<OwnedFd>,
    heard: VecDeque<Message>,
}

impl Bus {
    pub fn session() -> Result<Bus> {
        let a = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_else(|_| format!("unix:path=/run/user/{}/bus", sys::uid()));
        Bus::connect(&a)
    }

    pub fn system() -> Result<Bus> {
        let a = std::env::var("DBUS_SYSTEM_BUS_ADDRESS").unwrap_or_else(|_| "unix:path=/run/dbus/system_bus_socket".into());
        Bus::connect(&a)
    }

    fn connect(address: &str) -> Result<Bus> {
        let mut found = None;
        for a in address.split(';') {
            let Some(a) = a.strip_prefix("unix:") else { continue };
            for kv in a.split(',') {
                if let Some(p) = kv.strip_prefix("path=") {
                    found = UnixStream::connect(p).ok();
                } else if let Some(n) = kv.strip_prefix("abstract=") {
                    use std::os::linux::net::SocketAddrExt;
                    found = std::os::unix::net::SocketAddr::from_abstract_name(n).and_then(|a| UnixStream::connect_addr(&a)).ok();
                }
                if found.is_some() {
                    break;
                }
            }
        }
        let mut sock = found.ok_or_else(|| Error::other("no message bus"))?;
        sock.set_read_timeout(Some(Duration::from_secs(5)))?;
        let uid: String = sys::uid().to_string().bytes().map(|b| format!("{b:02x}")).collect();
        sock.write_all(format!("\0AUTH EXTERNAL {uid}\r\nNEGOTIATE_UNIX_FD\r\n").as_bytes())?;
        let mut line = String::new();
        let mut lines = 0;
        while lines < 2 {
            let mut b = [0];
            sock.read_exact(&mut b)?;
            line.push(b[0] as char);
            if line.ends_with("\r\n") {
                if line.starts_with("REJECTED") {
                    return Err(Error::other("the message bus refused us"));
                }
                line.clear();
                lines += 1;
            }
        }
        sock.write_all(b"BEGIN\r\n")?;
        let mut b = Bus { sock, serial: 0, name: String::new(), input: Vec::new(), fds: VecDeque::new(), heard: VecDeque::new() };
        let hello = b.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "Hello", &[])?;
        b.name = hello.first().map(|v| v.str().to_string()).unwrap_or_default();
        Ok(b)
    }

    fn send(&mut self, dest: &str, path: &str, iface: &str, member: &str, args: &[V], fds: &[RawFd]) -> Result<u32> {
        self.serial += 1;
        let mut body = Vec::new();
        args.iter().for_each(|a| put(&mut body, a));
        let mut o = vec![b'l', 1, 0, 1];
        put(&mut o, &V::U32(body.len() as u32));
        put(&mut o, &V::U32(self.serial));
        let field = |k: u8, v: V| V::Struct(vec![V::Byte(k), var(v)]);
        let mut fields = vec![field(1, V::Path(path.into())), field(2, s(iface)), field(3, s(member)), field(6, s(dest))];
        if !args.is_empty() {
            fields.push(field(8, V::Sig(args.iter().map(V::sig).collect())));
        }
        if !fds.is_empty() {
            fields.push(field(9, V::U32(fds.len() as u32)));
        }
        put(&mut o, &V::Arr("(yv)".into(), fields));
        pad(&mut o, 8);
        o.extend(body);
        let n = sys::send_with_fds(self.sock.as_raw_fd(), &o, fds)?;
        self.sock.write_all(&o[n..])?;
        Ok(self.serial)
    }

    /// Call a method and wait for what it returns.
    pub fn call(&mut self, dest: &str, path: &str, iface: &str, member: &str, args: &[V]) -> Result<Vec<V>> {
        self.call_with(dest, path, iface, member, args, &[], 5000).map(|m| m.body)
    }

    pub fn call_with(&mut self, dest: &str, path: &str, iface: &str, member: &str, args: &[V], fds: &[RawFd], ms: u64) -> Result<Message> {
        let serial = self.send(dest, path, iface, member, args, fds)?;
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            let m = self.read(end)?;
            match m.kind {
                2 if m.reply == serial => return Ok(m),
                3 if m.reply == serial => return Err(Error::other(m.body.first().map(|v| v.str().to_string()).filter(|t| !t.is_empty()).unwrap_or(m.error))),
                4 => self.heard.push_back(m),
                _ => {}
            }
        }
    }

    pub fn property(&mut self, dest: &str, path: &str, iface: &str, name: &str) -> Result<V> {
        let r = self.call(dest, path, "org.freedesktop.DBus.Properties", "Get", &[s(iface), s(name)])?;
        r.first().map(|v| v.plain().clone()).ok_or_else(|| Error::other("no such property"))
    }

    pub fn names(&mut self) -> Vec<String> {
        let r = self.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames", &[]).unwrap_or_default();
        r.first().map(|l| l.list().iter().map(|n| n.str().to_string()).collect()).unwrap_or_default()
    }

    /// Ask to hear signals that match a rule.
    pub fn listen(&mut self, rule: &str) -> Result<()> {
        self.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "AddMatch", &[s(rule)]).map(|_| ())
    }

    /// The next signal, or an error when none comes in time.
    pub fn signal(&mut self, ms: u64) -> Result<Message> {
        if let Some(m) = self.heard.pop_front() {
            return Ok(m);
        }
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            let m = self.read(end)?;
            if m.kind == 4 {
                return Ok(m);
            }
        }
    }

    fn read(&mut self, end: Instant) -> Result<Message> {
        loop {
            if let Some(m) = self.parse()? {
                return Ok(m);
            }
            let left = end.saturating_duration_since(Instant::now()).as_millis() as u32;
            if left == 0 || !sys::wait(&[(self.sock.as_raw_fd(), false)], Some(left))[0] {
                return Err(Error::from(std::io::ErrorKind::TimedOut));
            }
            let mut b = vec![0; 65536];
            let mut fds = Vec::new();
            let n = sys::recv_with_fds(self.sock.as_raw_fd(), &mut b, &mut fds, true)?;
            if n == 0 {
                return Err(Error::from(std::io::ErrorKind::ConnectionAborted));
            }
            self.input.extend_from_slice(&b[..n]);
            self.fds.extend(fds);
        }
    }

    fn parse(&mut self) -> Result<Option<Message>> {
        let bad = || Error::other("an unreadable message");
        let d = &self.input;
        if d.len() < 16 {
            return Ok(None);
        }
        if d[0] != b'l' {
            return Err(bad());
        }
        let word = |i: usize| u32::from_le_bytes(d[i..i + 4].try_into().unwrap()) as usize;
        let (body, fields) = (word(4), word(12));
        if body > 1 << 27 || fields > 1 << 26 {
            return Err(bad());
        }
        let head = (16 + fields).next_multiple_of(8);
        if d.len() < head + body {
            return Ok(None);
        }
        let mut m = Message { kind: d[1], ..Message::default() };
        let mut r = Reader::new(&d[..head], 12);
        let list = r.value(b"a(yv)").ok_or_else(bad)?;
        let (mut sig, mut fds) = (String::new(), 0);
        for f in list.list() {
            let [V::Byte(k), v] = f.list() else { continue };
            match k {
                1 => m.path = v.str().into(),
                3 => m.member = v.str().into(),
                4 => m.error = v.str().into(),
                5 => m.reply = v.num().unwrap_or(0.0) as u32,
                7 => m.sender = v.str().into(),
                8 => sig = v.str().into(),
                9 => fds = v.num().unwrap_or(0.0) as usize,
                _ => {}
            }
        }
        m.body = Reader::new(&d[head..head + body], 0).all(sig.as_bytes()).ok_or_else(bad)?;
        m.fds = (0..fds).filter_map(|_| self.fds.pop_front()).collect();
        self.input.drain(..head + body);
        Ok(Some(m))
    }
}
