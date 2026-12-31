//! Fixed-size mono PCM frames from a session-owned PulseAudio/PipeWire client.
use host::system::{AudioSource, AudioSourceKind};
use std::io::Read;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};
#[derive(Default)]
pub struct Capture {
    stopped: AtomicBool,
    children: Mutex<Vec<Child>>,
}
impl Capture {
    pub fn stop(&self) {
        self.stopped.store(true, Relaxed);
        for child in self.children.lock().unwrap().iter_mut() {
            let _ = child.kill();
        }
    }
    fn add(&self, mut child: Child) -> Result<ChildStdout, String> {
        let pipe = child.stdout.take();
        self.children.lock().unwrap().push(child);
        pipe.ok_or_else(|| "Audio capture did not provide an output stream".into())
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        for child in self.children.get_mut().unwrap().iter_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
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
        if engine::apps::runs("pw-record") && source.device.is_none() && matches!(source.kind, AudioSourceKind::Mic) {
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
            let args = source.device.as_ref().map(|d| vec![format!("--device={d}")]).unwrap_or_default();
            Ok((spawn_parec(&args)?, None))
        }
        AudioSourceKind::System => {
            let dev = source.device.as_ref().ok_or_else(|| "Could not find the default system audio output monitor".to_string())?;
            Ok((spawn_parec(&[format!("--device={dev}")])?, None))
        }
        AudioSourceKind::App => {
            let idx = source.stream_index.ok_or_else(|| "This application no longer has an active audio stream".to_string())?;
            Ok((spawn_parec(&[format!("--monitor-stream={idx}")])?, None))
        }
        AudioSourceKind::All => {
            let dev = source.device.as_ref().ok_or("No system monitor for combined audio")?;
            let mut mic = spawn_parec(&[])?;
            match spawn_parec(&[format!("--device={dev}")]) {
                Ok(system) => Ok((mic, Some(system))),
                Err(e) => {
                    let _ = mic.kill();
                    let _ = mic.wait();
                    Err(e)
                }
            }
        }
    }
}

impl Capture {
    pub fn run(&self, source: &AudioSource, mut frame: impl FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
        if self.stopped.load(Relaxed) {
            return Ok(());
        }
        let (a, b) = spawn_audio_capture(source)?;
        let mut out_a = self.add(a)?;
        let mut out_b = b.map(|child| self.add(child)).transpose()?;
        const CHUNK: usize = 1280;
        let mut buf = [0; CHUNK];
        let mut other = [0; CHUNK];
        while !self.stopped.load(Relaxed) {
            if out_a.read_exact(&mut buf).is_err() {
                break;
            }
            if let Some(b) = &mut out_b {
                if b.read_exact(&mut other).is_err() {
                    break;
                }
                for (a, b) in buf.chunks_exact_mut(2).zip(other.chunks_exact(2)) {
                    let value = i16::from_le_bytes([a[0], a[1]]).saturating_add(i16::from_le_bytes([b[0], b[1]]));
                    a.copy_from_slice(&value.to_le_bytes());
                }
            }
            frame(&buf)?;
        }
        if self.stopped.load(Relaxed) { Ok(()) } else { Err("Audio source disconnected. Check the selected input.".into()) }
    }
}

#[cfg(test)]
#[test]
fn stopping_one_capture_does_not_stop_the_next() {
    let a = Capture::default();
    let b = Capture::default();
    let pipe = || Command::new("cat").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let _a = a.add(pipe()).unwrap();
    let _b = b.add(pipe()).unwrap();
    a.stop();
    a.stop();
    assert!(a.stopped.load(Relaxed));
    assert!(!b.stopped.load(Relaxed));
    assert!(b.children.lock().unwrap()[0].try_wait().unwrap().is_none());
    b.stop();
}
