//! A recording owns its inputs. Closing an older session cannot stop a newer one.
use host::system::AudioSource;
use platform::capture::Capture;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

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

// A graceful stop drains queued frames. Dropping the handle also cancels any
// pending inference so closing Zeph cannot leave a backlog of work.
pub struct SttHandle(Arc<Capture>, Arc<std::sync::atomic::AtomicBool>);
static JOBS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
struct Job;
impl Drop for Job {
    fn drop(&mut self) {
        JOBS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}
pub fn busy() -> bool {
    JOBS.load(std::sync::atomic::Ordering::SeqCst) > 0
}
impl SttHandle {
    pub fn stop(&self) {
        self.0.stop();
    }
}
impl Drop for SttHandle {
    fn drop(&mut self) {
        self.1.store(true, std::sync::atomic::Ordering::Relaxed);
        self.stop();
    }
}
// Only inference waits here, never the UI. Finish/unload before loading another pack.
static INFERENCE: Mutex<()> = Mutex::new(());

pub fn start_stt(
    model_dir: PathBuf,
    lang: String,
    source: AudioSource,
    on_msg: impl Fn(SttMsg) + Send + Sync + 'static,
) -> Result<SttHandle, String> {
    if crate::desk::pretending() || cfg!(test) {
        return Err("Live STT capture is unavailable in test/preview mode".into());
    }
    let stop = Arc::new(Capture::default());
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let handle = SttHandle(stop.clone(), cancel.clone());
    let on_msg = Arc::new(on_msg);
    // Bounded ~1s channel decouples real-time audio capture from ML inference.
    let (pcm_tx, pcm_rx) = std::sync::mpsc::sync_channel::<Vec<f32>>(24);

    // 1. Capture thread: reads exact 40 ms s16le frames (640 samples = 1280 bytes),
    // mixes mic + system when `All`, throttles UI level updates to ~8 Hz, and sends f32 frames.
    let stop_cap = stop.clone();
    let on_cap = on_msg.clone();
    std::thread::Builder::new()
        .name("stt-audio".into())
        .spawn(move || {
            let mut tick = std::time::Instant::now();
            let mut peak = 0.0f32;
            let result = stop_cap.run(&source, |bytes| {
                let mut pcm = Vec::with_capacity(bytes.len() / 2);
                ml::stt::pcm_s16le_to_f32(bytes, &mut pcm);
                peak = peak.max(ml::stt::rms_level(&pcm));
                if tick.elapsed() >= Duration::from_millis(125) {
                    on_cap(SttMsg::Level(peak));
                    peak = 0.;
                    tick = std::time::Instant::now();
                }
                // Preserve order and drain every accepted frame on stop. Never silently
                // skip speech when the inference thread cannot keep up.
                pcm_tx.send(pcm).map_err(|_| "Recognition ended".to_string())
            });
            stop_cap.stop();
            if let Err(e) = result {
                on_cap(SttMsg::Error(e));
            }
        })
        .map_err(|e| format!("Could not start audio thread: {e}"))?;

    // 2. Inference thread: loads TinyASR into the shared ML hub (tracked by Resources),
    // bills all CPU time to Mode::Stt, streams live partials/commits, and unloads cleanly on exit.
    let stop_inf = stop.clone();
    let on_inf = on_msg.clone();
    JOBS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let job = Job;
    std::thread::Builder::new()
        .name("stt-infer".into())
        .spawn(move || {
            let _job = job;
            let cancelled = || cancel.load(std::sync::atomic::Ordering::Relaxed);
            let _exclusive = INFERENCE.lock().unwrap_or_else(|e| e.into_inner());
            if cancelled() {
                return;
            }
            sys::lower_priority();
            let cpu_start = sys::thread_time();
            let model = match crate::models::hub().stt(&model_dir) {
                Ok(m) => m,
                Err(e) => {
                    crate::load::bill(crate::item::Mode::Stt, cpu_start);
                    on_inf(SttMsg::Error(e));
                    stop_inf.stop();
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
                    stop_inf.stop();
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
                if cancelled() {
                    break;
                }
                let t = sys::thread_time();
                let events = stream.push(&frame);
                crate::load::bill(crate::item::Mode::Stt, t);
                emit_events(events);
            }
            let t = sys::thread_time();
            let tail = if cancelled() { Vec::new() } else { stream.finish() };
            crate::load::bill(crate::item::Mode::Stt, t);
            emit_events(tail);

            // Drop the session and model immediately so RAM is reclaimed cleanly.
            drop(stream);
            drop(model);
            crate::models::hub().unload(ml::Kind::Stt);
            sys::trim_memory();
            on_inf(SttMsg::Done);
        })
        .map_err(|e| format!("Could not start STT inference thread: {e}"))?;

    Ok(handle)
}
