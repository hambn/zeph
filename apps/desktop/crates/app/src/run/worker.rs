//! Short-lived, sandboxed out-of-process workers (`zeph worker ...`).
//!
//! Heavy and untrusted work — background file indexing, metadata extraction,
//! PDF/video/document decoding, and ONNX ML/OCR inference — runs in isolated
//! child processes instead of inside the persistent launcher daemon:
//! - When a job finishes, the OS immediately reclaims 100% of its memory
//!   (zero lingering model weights or allocator fragmentation in the daemon).
//! - On Linux, each worker enforces `NO_NEW_PRIVS`, `RLIMIT_AS`, and Landlock
//!   filesystem + network isolation so untrusted files/models cannot access
//!   unrelated user files or the network.

use crate::prefs;
use crate::tools::files::eyes::{self, VideoOcr};
use engine::files;
use engine::folders;
use engine::settings::Settings;
use ml::ocr::{Line, Seen};
use paint::Picture;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;
use sys::Sandbox;

// Take a ticket when work is enqueued, not when the background lane finally
// runs it. Closing the tool invalidates waiting work as well as live children.
static INDEX_TURN: AtomicU32 = AtomicU32::new(0);
static OCR_TURN: AtomicU32 = AtomicU32::new(0);
#[derive(Clone, Copy)]
pub struct Ticket(&'static AtomicU32, u32);
impl Ticket {
    pub fn current(self) -> bool {
        self.0.load(std::sync::atomic::Ordering::SeqCst) == self.1
    }
}
fn ticket(turn: &'static AtomicU32) -> Ticket {
    Ticket(turn, turn.load(std::sync::atomic::Ordering::SeqCst))
}
pub fn index_ticket() -> Ticket {
    ticket(&INDEX_TURN)
}
pub fn ocr_ticket() -> Ticket {
    ticket(&OCR_TURN)
}
struct Running(&'static AtomicU32, u32);
impl Running {
    fn track(slot: &'static AtomicU32, pid: u32, job: Ticket) -> Self {
        let order = std::sync::atomic::Ordering::SeqCst;
        slot.store(pid, order);
        if !job.current() && slot.compare_exchange(pid, 0, order, order).is_ok() {
            sys::end_group(pid);
        }
        Self(slot, pid)
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.compare_exchange(self.1, 0, Relaxed, Relaxed);
    }
}
static INDEX_PID: AtomicU32 = AtomicU32::new(0);
static OCR_PID: AtomicU32 = AtomicU32::new(0);

pub(crate) fn active_workers() -> [u32; 2] {
    [INDEX_PID.load(Relaxed), OCR_PID.load(Relaxed)]
}

/// Immediately stop any running background indexing/OCR worker process.
pub fn stop_index() {
    INDEX_TURN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let pid = INDEX_PID.swap(0, std::sync::atomic::Ordering::SeqCst);
    if pid > 0 {
        sys::end_group(pid);
    }
}

/// Immediately stop any running interactive OCR worker process.
pub fn stop_ocr() {
    OCR_TURN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let pid = OCR_PID.swap(0, std::sync::atomic::Ordering::SeqCst);
    if pid > 0 {
        sys::end_group(pid);
    }
}

/// Virtual memory ceiling for worker processes (1 GiB prevents runaway memory
/// bombs while giving ONNX/video/PDF decoders plenty of virtual address space).
const WORKER_MEM_LIMIT: u64 = 1024 * 1024 * 1024;

/// Maximum picture dimension accepted over stdin IPC (~2400×2400 ARGB ≈ 23 MB).
const MAX_PIXELS: usize = 16_000_000;

// ---- worker entry point (child side) ---------------------------------------

pub fn main(args: &[String]) {
    sys::tune_memory();
    let kind = args.first().map(String::as_str).unwrap_or("");
    let rest = args.get(1..).unwrap_or_default();
    let ok = match kind {
        "index" => worker_index(rest),
        "ocr-raw" => worker_ocr_raw(rest),
        "ocr-image" => worker_ocr_image(rest),
        "ocr-file" => worker_ocr_file(rest),
        _ => false,
    };
    if !ok {
        std::process::exit(1);
    }
}

fn worker_index(args: &[String]) -> bool {
    let set = Settings::load();
    let _ = folders::follow(&set);
    files::leave_out(&prefs::list(&set, "files.skip"));
    files::keep_details(prefs::on(&set, "files.details"));
    eyes::follow(&set);

    let mut follow = None;
    let mut no_ocr = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--no-ocr" => no_ocr = true,
            "follow" if i + 1 < args.len() => {
                follow = args[i + 1].parse::<u64>().ok().map(Duration::from_secs);
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }

    // Ensure Zeph's cache and state directories exist before Landlock locks the FS.
    let cache = engine::dirs::cache();
    let state = engine::dirs::state();
    let _ = engine::dirs::private(&cache);
    let _ = engine::dirs::private(&state);

    sys::lowest_priority();
    sys::sandbox_worker(&Sandbox {
        read_only: vec![PathBuf::from("/")],
        read_write: vec![cache, state],
        max_memory_bytes: WORKER_MEM_LIMIT,
        allow_network: false,
    });

    let emit = |tag: &str| {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{tag}");
        let _ = out.flush();
    };

    let tell = || emit("index");
    let new = match follow {
        Some(after) => files::catch_up(after).unwrap_or_else(|_| files::build_index(&tell).is_ok()),
        None => files::build_index(&tell).is_ok(),
    };
    if new {
        emit("index");
    }
    let read = (files::has_details() || !sys::on_battery()) && files::read_details(new);
    if read {
        emit("details");
    }
    let seen = !no_ocr && eyes::read(new);
    if seen {
        emit("seen");
    }
    true
}

fn worker_ocr_raw(args: &[String]) -> bool {
    let folders: Vec<PathBuf> = args.iter().map(PathBuf::from).collect();
    if folders.is_empty() {
        return false;
    }
    sys::lower_priority();
    sys::sandbox_worker(&Sandbox { read_only: canonical_paths(&folders), read_write: Vec::new(), max_memory_bytes: WORKER_MEM_LIMIT, allow_network: false });

    let mut stdin = std::io::stdin().lock();
    let mut header = [0u8; 8];
    if stdin.read_exact(&mut header).is_err() {
        return false;
    }
    let w = u32::from_le_bytes(header[0..4].try_into().unwrap()) as usize;
    let h = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
    let count = match w.checked_mul(h) {
        Some(n) if n > 0 && n <= MAX_PIXELS => n,
        _ => return false,
    };
    let mut raw = vec![0u8; count * 4];
    if stdin.read_exact(&mut raw).is_err() {
        return false;
    }
    let px: Vec<u32> = raw.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    drop(raw);
    let pic = Picture { w, h, px };
    match eyes::read_picture_lines(&pic, &folders, &|| false) {
        Ok(lines) => {
            write_seen(&lines);
            true
        }
        Err(e) => {
            eprintln!("{e}");
            false
        }
    }
}

fn worker_ocr_image(args: &[String]) -> bool {
    let Some((path, rest)) = args.split_first() else { return false };
    let folders: Vec<PathBuf> = rest.iter().map(PathBuf::from).collect();
    if folders.is_empty() {
        return false;
    }
    let mut read_only = canonical_paths(&folders);
    push_canonical(&mut read_only, Path::new(path));
    sys::lower_priority();
    sys::sandbox_worker(&Sandbox { read_only, read_write: Vec::new(), max_memory_bytes: WORKER_MEM_LIMIT, allow_network: false });

    let Ok(f) = std::fs::File::open(path) else { return true };
    let Some(pic) = eyes::open(f) else { return true };
    match eyes::read_picture_lines(&pic, &folders, &|| false) {
        Ok(lines) => {
            write_seen(&lines);
            true
        }
        Err(e) => {
            eprintln!("{e}");
            false
        }
    }
}

fn worker_ocr_file(args: &[String]) -> bool {
    let [mode_s, path, rest @ ..] = args else { return false };
    let folders: Vec<PathBuf> = rest.iter().map(PathBuf::from).collect();
    if folders.is_empty() {
        return false;
    }
    let video = VideoOcr::from_pref(mode_s);
    let mut read_only = canonical_paths(&folders);
    push_canonical(&mut read_only, Path::new(path));
    sys::lower_priority();
    sys::sandbox_worker(&Sandbox { read_only, read_write: Vec::new(), max_memory_bytes: WORKER_MEM_LIMIT, allow_network: false });

    match eyes::read_file_text(path, &folders, video, &|| false) {
        Ok(text) => {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(text.as_bytes());
            let _ = out.flush();
            true
        }
        Err(e) => {
            eprintln!("{e}");
            false
        }
    }
}

fn canonical_paths(list: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(list.len() * 2);
    for p in list {
        push_canonical(&mut out, p);
    }
    out
}

fn push_canonical(out: &mut Vec<PathBuf>, p: &Path) {
    out.push(p.to_path_buf());
    if let Ok(c) = std::fs::canonicalize(p)
        && c != p
    {
        out.push(c);
    }
}

// ---- daemon-side IPC clients -----------------------------------------------

/// Returns our own executable when running as a real `zeph` binary (not under
/// `cargo test` or pretend mode).
fn worker_exe() -> Option<PathBuf> {
    if crate::desk::pretending() || cfg!(test) {
        return None;
    }
    std::env::current_exe().ok().filter(|p| p.is_file())
}

/// Spawn `zeph worker index` and invoke `on_update` as each phase completes.
/// Returns `Ok(changed)` when the worker finished, or `Err` if spawning failed.
pub fn spawn_index(job: Ticket, follow: Option<Duration>, allow_ocr: bool, on_update: &dyn Fn()) -> Result<bool, ()> {
    if !job.current() {
        return Ok(false);
    }
    let exe = worker_exe().ok_or(())?;
    let mut cmd = Command::new(exe);
    cmd.arg("worker").arg("index");
    if !allow_ocr {
        cmd.arg("--no-ocr");
    }
    if let Some(after) = follow {
        cmd.arg("follow").arg(after.as_secs().to_string());
    }
    sys::own_group(&mut cmd);
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| ())?;
    let pid = child.id();
    let _running = Running::track(&INDEX_PID, pid, job);
    let mut changed = false;
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if matches!(line.as_str(), "index" | "details" | "seen") {
                changed = true;
                on_update();
            }
        }
    }
    let _ = child.wait();
    Ok(changed)
}

/// Run OCR on a decoded `Picture` inside a sandboxed child process.
pub fn ocr_picture(job: Ticket, pic: &Picture, folders: &[PathBuf]) -> Result<Vec<Seen>, String> {
    if !job.current() {
        return Err("Recognition cancelled".into());
    }
    let Some(exe) = worker_exe() else {
        return eyes::read_picture_lines(pic, folders, &|| false);
    };
    let mut cmd = Command::new(exe);
    cmd.arg("worker").arg("ocr-raw");
    for f in folders {
        cmd.arg(f);
    }
    sys::own_group(&mut cmd);
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Could not start OCR worker: {e}"))?;
    let pid = child.id();
    let _running = Running::track(&OCR_PID, pid, job);

    if let Some(mut stdin) = child.stdin.take() {
        let mut header = [0u8; 8];
        header[0..4].copy_from_slice(&(pic.w as u32).to_le_bytes());
        header[4..8].copy_from_slice(&(pic.h as u32).to_le_bytes());
        let _ = stdin.write_all(&header);
        let mut buf = Vec::with_capacity(pic.px.len().min(65_536) * 4);
        for chunk in pic.px.chunks(65_536) {
            buf.clear();
            for &px in chunk {
                buf.extend_from_slice(&px.to_le_bytes());
            }
            if stdin.write_all(&buf).is_err() {
                break;
            }
        }
    }
    let out = child.wait_with_output().map_err(|e| format!("OCR worker failed: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { "OCR worker exited with an error".into() } else { err });
    }
    Ok(parse_seen(&String::from_utf8_lossy(&out.stdout)))
}

/// Run OCR on an image file on disk inside a sandboxed child process.
pub fn ocr_image_file(job: Ticket, path: &Path, folders: &[PathBuf]) -> Result<String, String> {
    if !job.current() {
        return Err("Recognition cancelled".into());
    }
    let Some(exe) = worker_exe() else {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        return eyes::read_image_bytes(&bytes, folders, &|| false);
    };
    let mut cmd = Command::new(exe);
    cmd.arg("worker").arg("ocr-image").arg(path);
    for f in folders {
        cmd.arg(f);
    }
    sys::own_group(&mut cmd);
    let child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Could not start OCR worker: {e}"))?;
    let _running = Running::track(&OCR_PID, child.id(), job);
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { "OCR worker exited with an error".into() } else { err });
    }
    let lines = parse_seen(&String::from_utf8_lossy(&out.stdout));
    Ok(lines.into_iter().map(|s| s.text.trim().to_string()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n"))
}

/// Run full-file OCR (PDF, video, Word/PowerPoint/Excel/ODF/EPUB, image) inside
/// a sandboxed child process.
pub fn ocr_file_text(job: Ticket, path: &str, folders: &[PathBuf], video: VideoOcr) -> Result<String, String> {
    if !job.current() {
        return Err("Recognition cancelled".into());
    }
    let Some(exe) = worker_exe() else {
        return eyes::read_file_text(path, folders, video, &|| false);
    };
    let mode_s = match video {
        VideoOcr::Adaptive => "Adaptive",
        VideoOcr::Thorough => "Thorough (1 fps)",
        VideoOcr::Balanced => "Balanced (every 2s)",
        VideoOcr::Fast => "Fast (every 5s)",
        VideoOcr::Off => "Off",
    };
    let mut cmd = Command::new(exe);
    cmd.arg("worker").arg("ocr-file").arg(mode_s).arg(path);
    for f in folders {
        cmd.arg(f);
    }
    sys::own_group(&mut cmd);
    let child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Could not start OCR worker: {e}"))?;
    let _running = Running::track(&OCR_PID, child.id(), job);
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { "OCR worker exited with an error".into() } else { err });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

// ---- compact line serialization for Seen -----------------------------------

fn write_seen(lines: &[Seen]) {
    let mut out = std::io::stdout().lock();
    for s in lines {
        let esc = s.text.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "");
        let _ = writeln!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{esc}",
            s.line.middle.0.to_bits(),
            s.line.middle.1.to_bits(),
            s.line.way.0.to_bits(),
            s.line.way.1.to_bits(),
            s.line.long.to_bits(),
            s.line.high.to_bits(),
            s.sure.to_bits(),
        );
    }
    let _ = out.flush();
}

fn parse_seen(text: &str) -> Vec<Seen> {
    let mut out = Vec::new();
    for line in text.lines() {
        let p: Vec<&str> = line.splitn(8, '\t').collect();
        if p.len() < 8 {
            continue;
        }
        let f = |i: usize| p[i].parse::<u32>().ok().map(f32::from_bits);
        let (Some(mx), Some(my), Some(wx), Some(wy), Some(long), Some(high), Some(sure)) = (f(0), f(1), f(2), f(3), f(4), f(5), f(6)) else {
            continue;
        };
        out.push(Seen { line: Line { middle: (mx, my), way: (wx, wy), long, high }, text: unescape(p[7]), sure });
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seen_round_trips_over_ipc_format() {
        let input = vec![Seen {
            line: Line { middle: (12.5, 34.25), way: (1.0, 0.0), long: 120.0, high: 22.0 },
            text: "Hello\tworld\\test\nline2".into(),
            sure: 0.987,
        }];
        let esc = input[0].text.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "");
        let wire = format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{esc}\n",
            input[0].line.middle.0.to_bits(),
            input[0].line.middle.1.to_bits(),
            input[0].line.way.0.to_bits(),
            input[0].line.way.1.to_bits(),
            input[0].line.long.to_bits(),
            input[0].line.high.to_bits(),
            input[0].sure.to_bits(),
        );
        let parsed = parse_seen(&wire);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].text, input[0].text);
        assert_eq!(parsed[0].line.middle, input[0].line.middle);
        assert_eq!(parsed[0].sure, input[0].sure);
    }
}

#[cfg(test)]
#[test]
fn a_cancelled_ticket_cannot_restart_queued_work() {
    static TURN: AtomicU32 = AtomicU32::new(0);
    let old = ticket(&TURN);
    TURN.fetch_add(1, Relaxed);
    assert!(!old.current());
    assert!(ticket(&TURN).current());
}
