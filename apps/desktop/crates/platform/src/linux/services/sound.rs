//! The programs that make sound or listen, through `pactl`, and playing and
//! speaking with whatever is installed.

use engine::json::Json;
use host::system::{AudioSource, AudioSourceKind, Outcome, Stream};
use std::io::Write;
use std::process::{Command, Stdio};

/// What `pactl` lists.
pub fn streams(json: &str) -> Vec<Stream> {
    let Some(all) = Json::read(json) else { return Vec::new() };
    let one = |j: &Json| {
        let p = j.get("properties");
        let of = |k: &str| p.get(k).str().to_string();
        let volume = match j.get("volume") {
            Json::Map(m) => m.iter().filter_map(|v| v.1.get("value").num()).fold(0.0, f64::max) / 65536.0,
            _ => 1.0,
        };
        let binary = of("application.process.binary");
        let name = [of("application.name"), binary.clone(), of("node.name")].into_iter().find(|n| !n.is_empty())?;
        // Meters and effects listen to what is played, not to anybody.
        let meter = of("stream.monitor") == "true" || of("media.role") == "DSP" || name.contains("peak detect") || of("node.name").contains("monitor");
        (!meter).then(|| Stream {
            index: j.get("index").num().unwrap_or(0.0) as u32,
            title: of("media.name"),
            role: of("media.role").to_lowercase(),
            muted: matches!(j.get("mute"), Json::Bool(true)),
            idle: matches!(j.get("corked"), Json::Bool(true)),
            name,
            binary,
            volume,
        })
    };
    all.list().iter().filter_map(one).collect()
}

/// Ask the sound server. Nothing if it cannot be asked.
pub fn ask() -> (Vec<Stream>, Vec<Stream>) {
    let list = |what: &str| {
        let o = Command::new("timeout").args(["2", "pactl", "-f", "json", "list", what]).stdin(Stdio::null()).stderr(Stdio::null()).env("LC_ALL", "C.UTF-8").output();
        o.map(|o| streams(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
    };
    (list("sink-inputs"), list("source-outputs"))
}

/// Change how loud one program is: `Louder`, `Quieter` or `Mute`.
pub fn turn(stream: u32, now: f64, what: &str) -> Result<(), String> {
    let n = stream.to_string();
    let to = format!("{:.0}%", ((now + if what == "Louder" { 0.1 } else { -0.1 }) * 100.0).clamp(0.0, 100.0));
    let args = if what == "Mute" { ["set-sink-input-mute", &n, "toggle"] } else { ["set-sink-input-volume", &n, &to] };
    let o = Command::new("timeout").arg("2").arg("pactl").args(args).output().map_err(|e| e.to_string())?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

/// Play a sound file, with whatever this machine has for that.
pub fn play(file: &std::path::Path) -> Outcome {
    let players: [(&str, &[&str]); 5] = [("mpv", &["--no-video", "--really-quiet"]), ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]), ("pw-play", &[]), ("paplay", &[]), ("afplay", &[])];
    let (p, args) = players.iter().find(|p| engine::apps::runs(p.0)).ok_or("no program that plays sound is installed")?;
    let ok = Command::new(p).args(*args).arg(file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e| e.to_string())?.success();
    if ok { Ok(()) } else { Err(format!("{p} could not play it")) }
}

/// A program that reads text aloud, if one is installed.
fn voice() -> Option<&'static str> {
    ["spd-say", "espeak-ng", "espeak", "say"].into_iter().find(|p| engine::apps::runs(p))
}

pub fn speaks() -> bool {
    voice().is_some()
}

pub fn speak(language: &str, text: &str) -> Result<(), String> {
    let p = voice().ok_or("no program that reads aloud is installed")?;
    let mut c = Command::new(p);
    match p {
        "spd-say" => c.args(["-l", language, "--"]),
        "say" => c.arg("--"),
        _ => c.args(["-v", language, "--"]),
    };
    let ok = c.arg(text).stdin(Stdio::null()).status().map_err(|e| e.to_string())?.success();
    if ok { Ok(()) } else { Err(format!("{p} cannot read this language")) }
}

fn pactl_line(args: &[&str]) -> Option<String> {
    let o = Command::new("timeout")
        .args(["2", "pactl"])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .env("LC_ALL", "C.UTF-8")
        .output()
        .ok()?;
    if !o.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Enumerate selectable audio capture sources: default microphone, system output
/// monitor, combined mic + system, individual running audio apps, and extra mics.
pub fn audio_sources() -> Vec<AudioSource> {
    if !engine::apps::runs("parec") {
        return if engine::apps::runs("pw-record") {vec![AudioSource{id:"mic:default".into(),name:"Microphone".into(),detail:"Default microphone input".into(),kind:AudioSourceKind::Mic,stream_index:None,device:None}]}else{vec![]};
    }
    let default_source = pactl_line(&["get-default-source"]);
    let default_sink = pactl_line(&["get-default-sink"]);
    let monitor = default_sink.as_ref().map(|s| format!("{s}.monitor"));

    let mut out = vec![
        AudioSource {
            id: "mic:default".into(),
            name: "Microphone".into(),
            detail: "Default microphone input".into(),
            kind: AudioSourceKind::Mic,
            stream_index: None,
            device: default_source.clone(),
        },
        AudioSource {
            id: "system".into(),
            name: "System sound".into(),
            detail: "Desktop audio output".into(),
            kind: AudioSourceKind::System,
            stream_index: None,
            device: monitor.clone(),
        },
        AudioSource {
            id: "all".into(),
            name: "Everything".into(),
            detail: "Microphone + System sound".into(),
            kind: AudioSourceKind::All,
            stream_index: None,
            device: monitor,
        },
    ];

    // Individual active audio applications (PipeWire / PulseAudio sink-inputs).
    let (playing, _) = ask();
    for s in playing {
        let detail = if !s.title.is_empty() && s.title != s.name {
            s.title
        } else if !s.binary.is_empty() {
            s.binary
        } else {
            "Application audio".into()
        };
        out.push(AudioSource {
            id: format!("app:{}", s.index),
            name: s.name,
            detail,
            kind: AudioSourceKind::App,
            stream_index: Some(s.index),
            device: None,
        });
    }

    out.retain(|s|!matches!(s.kind,AudioSourceKind::System|AudioSourceKind::All)||s.device.is_some());
    // Extra hardware microphones beyond the default source.
    if let Ok(o) = Command::new("timeout")
        .args(["2", "pactl", "-f", "json", "list", "sources"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .env("LC_ALL", "C.UTF-8")
        .output()
    {
        if let Some(all) = Json::read(&String::from_utf8_lossy(&o.stdout)) {
            for item in all.list() {
                let dev = item.get("name").str();
                if dev.is_empty() || dev.ends_with(".monitor") {
                    continue;
                }
                if default_source.as_deref() == Some(dev) {
                    continue;
                }
                let desc = item.get("description").str();
                let name = if !desc.is_empty() { desc.to_string() } else { dev.to_string() };
                out.push(AudioSource {
                    id: format!("mic:{dev}"),
                    name,
                    detail: "Hardware microphone".into(),
                    kind: AudioSourceKind::Mic,
                    stream_index: None,
                    device: Some(dev.to_string()),
                });
            }
        }
    }

    out
}

/// Type text into the currently focused application using native Wayland/uinput/X11 tools.
pub fn type_text(text: &str) -> Outcome {
    if text.is_empty() {
        return Ok(());
    }
    if engine::apps::runs("wtype") {
        let ok = Command::new("wtype")
            .arg("--")
            .arg(text)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?
            .success();
        if ok {
            return Ok(());
        }
    }
    if engine::apps::runs("ydotool") {
        let ok = Command::new("ydotool")
            .args(["type", "--"])
            .arg(text)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?
            .success();
        if ok {
            return Ok(());
        }
    }
    if engine::apps::runs("dotool") {
        if let Ok(mut child) = Command::new("dotool")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let clean = text.replace('\n', " ");
                let _ = writeln!(stdin, "type {clean}");
            }
            if child.wait().is_ok_and(|s| s.success()) {
                return Ok(());
            }
        }
    }
    if engine::apps::runs("xdotool") {
        let ok = Command::new("xdotool")
            .args(["type", "--clearmodifiers", "--"])
            .arg(text)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?
            .success();
        if ok {
            return Ok(());
        }
    }
    Err("Install wtype or ydotool for direct auto-typing; text was copied to clipboard".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_what_pactl_lists() {
        let v = streams(r#"[
            {"index":3,"corked":true,"mute":true,"volume":{"front-left":{"value":32768}},"properties":{"application.name":"game","media.name":"Playback","media.role":"Game"}},
            {"index":4,"properties":{"application.name":"peak detect"}}
        ]"#);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].index, v[0].name.as_str(), v[0].role.as_str()), (3, "game", "game"));
        assert_eq!((v[0].volume, v[0].muted, v[0].idle), (0.5, true, true));
    }
}
