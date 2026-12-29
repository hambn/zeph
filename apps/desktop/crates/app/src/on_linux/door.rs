//! How the processes of Zeph reach each other here: through a socket of each.

use crate::desk;
use platform::linux::client::Client;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

/// The launcher listens for commands here.
pub const LAUNCHER: &str = "zeph.sock";
/// It tells here what it takes of the computer, to whoever connects.
pub const FIGURES: &str = "zeph-load.sock";
/// The window listens here.
pub const WINDOW: &str = "zeph-settings.sock";

fn path(name: &str) -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| format!("/run/user/{}", sys::uid()).into()).join(name)
}

/// A socket that others connect to. It goes when this does.
pub struct Door {
    listener: UnixListener,
    path: PathBuf,
}

impl Door {
    /// From then on, whoever comes also ends the wait for events.
    pub fn open(name: &str, host: &mut Client) -> Result<Door, String> {
        let path = path(name);
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).map_err(|e| format!("cannot listen on {}: {e}", path.display()))?;
        let _ = listener.set_nonblocking(true);
        host.also.push(listener.as_raw_fd());
        Ok(Door { listener, path })
    }

    /// What came since the last time: commands, each with the permission to
    /// take the focus that it brought.
    pub fn heard(&self) -> Vec<(String, String)> {
        let mut v = Vec::new();
        while let Ok((mut s, _)) = self.listener.accept() {
            let _ = s.set_read_timeout(Some(Duration::from_millis(200)));
            let mut t = String::new();
            let _ = Read::by_ref(&mut s).take(4096).read_to_string(&mut t);
            let mut l = t.lines();
            if let Some(c) = l.next() {
                v.push((c.to_string(), l.next().unwrap_or("").to_string()));
            }
        }
        v
    }

    /// Give this to everyone who came to ask.
    pub fn answer(&self, text: impl Fn() -> String) {
        while let Ok((mut s, _)) = self.listener.accept() {
            let _ = s.write_all(text().as_bytes());
        }
    }

    pub fn shut(&self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.shut();
    }
}

/// Permission to take the focus, which whoever started this passed on.
pub fn token() -> String {
    std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default()
}

/// Send a command to who listens there; whether anyone does.
pub fn send(to: &str, command: &str, token: &str) -> bool {
    UnixStream::connect(path(to)).is_ok_and(|mut s| s.write_all(format!("{command}\n{token}\n").as_bytes()).is_ok())
}

/// Whether anyone listens there.
pub fn waits(name: &str) -> bool {
    UnixStream::connect(path(name)).is_ok()
}

/// What whoever listens there says to anyone who comes.
pub fn told(name: &str) -> Option<String> {
    let mut s = UnixStream::connect(path(name)).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
    let mut t = String::new();
    s.read_to_string(&mut t).ok()?;
    Some(t)
}

/// Have whoever listens there end, and give it a moment to be gone.
pub fn end(name: &str) {
    if send(name, "quit", "") {
        let end = Instant::now() + Duration::from_secs(2);
        while path(name).exists() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Start the launcher from this program, or have it say something to the one
/// that waits. It gets a place of its own among what runs, or it would end
/// with whatever started it; the returned work sees to that.
pub fn start(program: PathBuf, command: &str, token: &str) -> impl FnOnce() + Send + 'static {
    let mut c = Command::new(program);
    c.arg(command).current_dir(engine::dirs::home());
    if !token.is_empty() {
        c.env("XDG_ACTIVATION_TOKEN", token);
    }
    let pid = sys::spawn_detached(&mut c).inspect_err(|e| eprintln!("zeph: could not start: {e}")).ok();
    move || {
        if let Some(pid) = pid {
            desk::system().own_scope(pid, "zeph");
        }
    }
}
