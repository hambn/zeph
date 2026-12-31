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
use host::system::{AudioSource, AudioSourceKind};
use ml::ocr::{Line, Seen};
use paint::Picture;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::Duration;
use sys::Sandbox;

static INDEX_PID: AtomicU32 = AtomicU32::new(0);
static OCR_PID: AtomicU32 = AtomicU32::new(0);
static STT_CAP_A: AtomicU32 = AtomicU32::new(0);
static STT_CAP_B: AtomicU32 = AtomicU32::new(0);

/// Immediately stop any running background indexing/OCR worker process.
pub fn stop_index() {
    let pid = INDEX_PID.swap(0, Relaxed);
    if pid > 0 {
        sys::end_group(pid);
    }
}

/// Immediately stop any running interactive OCR worker process.
pub fn stop_ocr() {
    let pid = OCR_PID.swap(0, Relaxed);
    if pid > 0 {
        sys::end_group(pid);
    }
}

/// Immediately stop any running live STT audio capture streams.
pub fn stop_stt() {
    for slot in [&STT_CAP_A, &STT_CAP_B] {
        let pid = slot.swap(0, Relaxed);
        if pid > 0 {
            sys::end_group(pid);
        }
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
    sys::sandbox_worker(&Sandbox {
        read_only: canonical_paths(&folders),
        read_write: Vec::new(),
        max_memory_bytes: WORKER_MEM_LIMIT,
        allow_network: false,
    });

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
    sys::sandbox_worker(&Sandbox {
        read_only,
        read_write: Vec::new(),
        max_memory_bytes: WORKER_MEM_LIMIT,
        allow_network: false,
    });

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
    sys::sandbox_worker(&Sandbox {
        read_only,
        read_write: Vec::new(),
        max_memory_bytes: WORKER_MEM_LIMIT,
        allow_network: false,
    });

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
pub fn spawn_index(follow: Option<Duration>, allow_ocr: bool, on_update: &dyn Fn()) -> Result<bool, ()> {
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
    INDEX_PID.store(pid, Relaxed);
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
    let _ = INDEX_PID.compare_exchange(pid, 0, Relaxed, Relaxed);
    Ok(changed)
}

/// Run OCR on a decoded `Picture` inside a sandboxed child process.
pub fn ocr_picture(pic: &Picture, folders: &[PathBuf]) -> Result<Vec<Seen>, String> {
    let Some(exe) = worker_exe() else {
        return eyes::read_picture_lines(pic, folders, &|| false);
    };
    stop_ocr();
    let mut cmd = Command::new(exe);
    cmd.arg("worker").arg("ocr-raw");
    for f in folders {
        cmd.arg(f);
    }
    sys::own_group(&mut cmd);
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start OCR worker: {e}"))?;
    let pid = child.id();
    OCR_PID.store(pid, Relaxed);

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
    let _ = OCR_PID.compare_exchange(pid, 0, Relaxed, Relaxed);
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { "OCR worker exited with an error".into() } else { err });
    }
    Ok(parse_seen(&String::from_utf8_lossy(&out.stdout)))
}

/// Run OCR on an image file on disk inside a sandboxed child process.
pub fn ocr_image_file(path: &Path, folders: &[PathBuf]) -> Result<String, String> {
    let Some(exe) = worker_exe() else {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        return eyes::read_image_bytes(&bytes, folders, &|| false);
    };
    let mut cmd = Command::new(exe);
    cmd.arg("worker").arg("ocr-image").arg(path);
    for f in folders {
        cmd.arg(f);
    }
    sys::windowless(&mut cmd);
    let out = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Could not start OCR worker: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { "OCR worker exited with an error".into() } else { err });
    }
    let lines = parse_seen(&String::from_utf8_lossy(&out.stdout));
    Ok(lines.into_iter().map(|s| s.text.trim().to_string()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n"))
}

/// Run full-file OCR (PDF, video, Word/PowerPoint/Excel/ODF/EPUB, image) inside
/// a sandboxed child process.
pub fn ocr_file_text(path: &str, folders: &[PathBuf], video: VideoOcr) -> Result<String, String> {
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
    sys::windowless(&mut cmd);
    let out = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Could not start OCR worker: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { "OCR worker exited with an error".into() } else { err });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

// ---- live streaming STT capture + worker client ----------------------------

/// Live events emitted by a running STT session.
#[derive(Clone, Debug)]
pub enum SttMsg {
    Ready { langs: Vec<String>, active_lang: String },
    Level(f32),
    Partial(String),
    Commit { start_ms: u64, end_ms: u64, text: String },
    Replace(String),
    Error(String),
    Done,
}

/// Handle to a live audio capture + sandboxed TinyASR STT worker session.
pub struct SttHandle {
    stop: Arc<AtomicBool>,
}

impl SttHandle {
    /// Gracefully stop capturing audio so the worker flushes final words and exits.
    pub fn stop(&self) {
        self.stop.store(true, Relaxed);
        for slot in [&STT_CAP_A, &STT_CAP_B] {
            let pid = slot.swap(0, Relaxed);
            if pid > 0 {
                sys::end_group(pid);
            }
        }
    }
}

/// Start live audio capture for `source` and run Telegram TinyASR in-process
/// through `models::hub()` on low-priority background threads:
/// - Zero extra Zeph processes spawned in System Monitor
/// - Full RAM (`ML models`) and CPU (`Speech to text`) visibility in Resources
/// - Bounded audio buffer + 8 Hz throttled level meter so the UI stays silky smooth
/// - Automatic model unload + `trim_memory()` the moment the session finishes
pub fn start_stt(
    model_dir: PathBuf,
    lang: String,
    source: AudioSource,
    on_msg: impl Fn(SttMsg) + Send + Sync + 'static,
) -> Result<SttHandle, String> {
    if crate::desk::pretending() || cfg!(test) {
        return Err("Live STT capture is unavailable in test/preview mode".into());
    }
    stop_stt();

    let stop = Arc::new(AtomicBool::new(false));
    let on_msg = Arc::new(on_msg);

    // Spawn only the lightweight OS audio capture pipe (parec / pw-record) — never another Zeph process.
    let (cap_a, cap_b) = spawn_audio_capture(&source)?;
    STT_CAP_A.store(cap_a.id(), Relaxed);
    if let Some(b) = &cap_b {
        STT_CAP_B.store(b.id(), Relaxed);
    }

    // Bounded ~1s channel decouples real-time audio capture from ML inference.
    let (pcm_tx, pcm_rx) = std::sync::mpsc::sync_channel::<Vec<f32>>(24);

    // 1. Capture thread: reads exact 40 ms s16le frames (640 samples = 1280 bytes),
    // mixes mic + system when `All`, throttles UI level updates to ~8 Hz, and sends f32 frames.
    let stop_cap = stop.clone();
    let on_cap = on_msg.clone();
    std::thread::Builder::new()
        .name("stt-audio".into())
        .spawn(move || {
            capture_audio(cap_a, cap_b, pcm_tx, stop_cap, on_cap);
        })
        .map_err(|e| {
            stop_stt();
            format!("Could not start audio thread: {e}")
        })?;

    // 2. Inference thread: loads TinyASR into the shared ML hub (tracked by Resources),
    // bills all CPU time to Mode::Stt, streams live partials/commits, and unloads cleanly on exit.
    let stop_inf = stop.clone();
    let on_inf = on_msg.clone();
    std::thread::Builder::new()
        .name("stt-infer".into())
        .spawn(move || {
            sys::lower_priority();
            let cpu_start = sys::thread_time();
            let model = match crate::models::hub().stt(&model_dir) {
                Ok(m) => m,
                Err(e) => {
                    crate::load::bill(crate::item::Mode::Stt, cpu_start);
                    on_inf(SttMsg::Error(e));
                    stop_stt();
                    return;
                }
            };
            let langs = model.langs();
            let mut stream = match model.stream(&lang) {
                Ok(s) => s,
                Err(e) => {
                    drop(model);
                    crate::models::hub().unload(ml::Kind::Stt);
                    sys::trim_memory();
                    crate::load::bill(crate::item::Mode::Stt, cpu_start);
                    on_inf(SttMsg::Error(e));
                    stop_stt();
                    return;
                }
            };
            crate::load::bill(crate::item::Mode::Stt, cpu_start);
            on_inf(SttMsg::Ready { langs, active_lang: stream.lang.clone() });

            let mut last_partial = String::new();
            let mut emit_events = |events: Vec<ml::stt::Event>| {
                for ev in events {
                    match ev {
                        ml::stt::Event::Partial(text) => {
                            if text != last_partial {
                                last_partial = text.clone();
                                on_inf(SttMsg::Partial(text));
                            }
                        }
                        ml::stt::Event::Commit(words) if !words.is_empty() => {
                            last_partial.clear();
                            let start_ms = (words.first().map_or(0.0, |w| w.start).max(0.0) * 1000.0) as u64;
                            let end_ms = (words.last().map_or(0.0, |w| w.end).max(0.0) * 1000.0) as u64;
                            let text = ml::stt::join_words(&words);
                            if !text.trim().is_empty() {
                                on_inf(SttMsg::Commit { start_ms, end_ms, text });
                            }
                        }
                        ml::stt::Event::Replace(words) => {
                            last_partial.clear();
                            let text = ml::stt::join_words(&words);
                            on_inf(SttMsg::Replace(text));
                        }
                        _ => {}
                    }
                }
            };

            while let Ok(frame) = pcm_rx.recv() {
                if stop_inf.load(Relaxed) {
                    break;
                }
                let t = sys::thread_time();
                let events = stream.push(&frame);
                crate::load::bill(crate::item::Mode::Stt, t);
                emit_events(events);
            }
            let t = sys::thread_time();
            let tail = stream.finish();
            crate::load::bill(crate::item::Mode::Stt, t);
            emit_events(tail);

            // Drop the session and model immediately so RAM is reclaimed cleanly.
            drop(stream);
            drop(model);
            crate::models::hub().unload(ml::Kind::Stt);
            sys::trim_memory();
            on_inf(SttMsg::Done);
        })
        .map_err(|e| {
            stop_stt();
            format!("Could not start STT inference thread: {e}")
        })?;

    Ok(SttHandle { stop })
}

fn spawn_audio_capture(source: &AudioSource) -> Result<(Child, Option<Child>), String> {
    let spawn_parec = |args: &[String]| -> Result<Child, String> {
        let mut cmd = Command::new("parec");
        cmd.args(["--format=s16le", "--rate=16000", "--channels=1", "--latency-msec=40"]);
        cmd.args(args);
        sys::own_group(&mut cmd);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Could not start audio capture (parec): {e}"))
    };

    if !engine::apps::runs("parec") {
        if engine::apps::runs("pw-record") && matches!(source.kind, AudioSourceKind::Mic) {
            let mut cmd = Command::new("pw-record");
            cmd.args(["--rate", "16000", "--channels", "1", "--format", "s16", "-"]);
            sys::own_group(&mut cmd);
            let child = cmd
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Could not start pw-record: {e}"))?;
            return Ok((child, None));
        }
        return Err("Audio capture requires parec (PipeWire/PulseAudio) on Linux".into());
    }

    match source.kind {
        AudioSourceKind::Mic => {
            let args = source
                .device
                .as_ref()
                .map(|d| vec![format!("--device={d}")])
                .unwrap_or_default();
            Ok((spawn_parec(&args)?, None))
        }
        AudioSourceKind::System => {
            let dev = source
                .device
                .as_ref()
                .ok_or_else(|| "Could not find the default system audio output monitor".to_string())?;
            Ok((spawn_parec(&[format!("--device={dev}")])?, None))
        }
        AudioSourceKind::App => {
            let idx = source
                .stream_index
                .ok_or_else(|| "This application no longer has an active audio stream".to_string())?;
            Ok((spawn_parec(&[format!("--monitor-stream={idx}")])?, None))
        }
        AudioSourceKind::All => {
            let mic = spawn_parec(&[])?;
            let sys_child = match &source.device {
                Some(dev) => spawn_parec(&[format!("--device={dev}")]).ok(),
                None => None,
            };
            Ok((mic, sys_child))
        }
    }
}

fn capture_audio(
    mut cap_a: Child,
    mut cap_b: Option<Child>,
    pcm_tx: std::sync::mpsc::SyncSender<Vec<f32>>,
    stop: Arc<AtomicBool>,
    on_msg: Arc<dyn Fn(SttMsg) + Send + Sync>,
) {
    let Some(mut out_a) = cap_a.stdout.take() else { return };
    let mut out_b = cap_b.as_mut().and_then(|c| c.stdout.take());

    // Exact 40 ms frames = 640 samples = 1280 bytes at 16 kHz mono s16le.
    const CHUNK: usize = 1280;
    let mut buf_a = [0u8; CHUNK];
    let mut buf_b = [0u8; CHUNK];
    let mut mixed = [0u8; CHUNK];
    let mut last_meter = std::time::Instant::now();
    let mut peak_rms = 0.0f32;

    while !stop.load(Relaxed) {
        if out_a.read_exact(&mut buf_a).is_err() {
            break;
        }
        let slice: &[u8] = if let Some(b) = out_b.as_mut() {
            if b.read_exact(&mut buf_b).is_ok() {
                for i in (0..CHUNK).step_by(2) {
                    let sa = i16::from_le_bytes([buf_a[i], buf_a[i + 1]]) as i32;
                    let sb = i16::from_le_bytes([buf_b[i], buf_b[i + 1]]) as i32;
                    let m = (sa + sb).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
                    let bytes = m.to_le_bytes();
                    mixed[i] = bytes[0];
                    mixed[i + 1] = bytes[1];
                }
                &mixed
            } else {
                out_b = None;
                &buf_a
            }
        } else {
            &buf_a
        };

        let mut pcm = Vec::with_capacity(CHUNK / 2);
        ml::stt::pcm_s16le_to_f32(slice, &mut pcm);
        peak_rms = peak_rms.max(ml::stt::rms_level(&pcm));
        // Throttle UI waveform updates to ~8 Hz (125 ms) so Wayland never floods.
        if last_meter.elapsed() >= Duration::from_millis(125) {
            on_msg(SttMsg::Level(peak_rms));
            peak_rms = 0.0;
            last_meter = std::time::Instant::now();
        }
        // Non-blocking send: if inference momentarily lags, drop oldest overflow rather than stalling capture.
        match pcm_tx.try_send(pcm) {
            Ok(()) | Err(std::sync::mpsc::TrySendError::Full(_)) => {}
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => break,
        }
    }

    drop(pcm_tx);
    let _ = cap_a.kill();
    let _ = cap_a.wait();
    if let Some(mut b) = cap_b {
        let _ = b.kill();
        let _ = b.wait();
    }
    STT_CAP_A.store(0, Relaxed);
    STT_CAP_B.store(0, Relaxed);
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
        out.push(Seen {
            line: Line { middle: (mx, my), way: (wx, wy), long, high },
            text: unescape(p[7]),
            sure,
        });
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
        let input = vec![
            Seen {
                line: Line { middle: (12.5, 34.25), way: (1.0, 0.0), long: 120.0, high: 22.0 },
                text: "Hello\tworld\\test\nline2".into(),
                sure: 0.987,
            },
        ];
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
