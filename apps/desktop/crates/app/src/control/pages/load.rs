//! Resources: what Zeph takes of the computer.

use crate::control::parts::{Below, Do, Group, Nav, Row};
use crate::control::{ControlApp, watch};
use crate::item::{self, About, Icon, Mode};
use crate::ui::glyphs::Glyph;
use crate::{desk, prefs};
use engine::files;
use host::system::Figures;
use paint::canvas::Color;
use std::time::Instant;

impl ControlApp {
    /// Look again at what it takes, when it is time to.
    pub(in crate::control) fn look_at_load(&mut self) -> Option<u32> {
        const EVERY: u128 = 1500;
        if self.at != Nav::Load || self.looking {
            return None;
        }
        let ago = self.looked.map_or(EVERY, |t| t.elapsed().as_millis());
        if ago < EVERY {
            return Some((EVERY - ago) as u32);
        }
        (self.looked, self.looking) = (Some(Instant::now()), true);
        let pids: Vec<(String, Vec<i32>)> = self.keys.rivals.iter().filter(|r| !r.pids.is_empty()).map(|r| (r.name.clone(), r.pids.clone())).collect();
        self.aside(move || {
            let s = watch::ask();
            let sum = |v: Vec<Figures>| {
                v.into_iter().reduce(|a, b| Figures { memory: a.memory + b.memory, cpu: a.cpu + b.cpu, age: a.age.max(b.age), threads: a.threads + b.threads })
            };
            let others = pids.into_iter().filter_map(|(n, p)| Some((n, sum(p.into_iter().filter_map(|p| desk::system().figures(p)).collect())?))).collect();
            Box::new(move |a: &mut ControlApp| {
                a.looking = false;
                a.watch.add(s);
                a.others = others;
                if desk::pretending() {
                    a.watch.pretend();
                    a.others = a
                        .keys
                        .rivals
                        .iter()
                        .filter_map(|r| Some((r.name.clone(), Figures { memory: r.bytes?, cpu: r.bytes? as f64 / 9e6, age: 7420.0, threads: 4 })))
                        .collect();
                }
            })
        });
        None
    }

    pub(in crate::control) fn memory_limits(&self) -> Group {
        if !cfg!(target_os = "linux") {
            return Group {
                title: "Memory limits".into(),
                rows: vec![Row::line(Glyph::Stack, "Not available", "Memory limits require Linux with systemd and cgroup v2")],
            };
        }
        let rows: Vec<Row> = ["memory.idle", "memory.active"].into_iter().filter_map(prefs::pref).map(|p| self.row_of(p)).collect();
        Group { title: "Memory limits".into(), rows }
    }

    pub(in crate::control) fn load(&self) -> Vec<Group> {
        let limits = self.memory_limits();
        let Some(s) = &self.watch.last else {
            let r = if self.looked.is_some() && !self.looking {
                Row::line(Glyph::Bolt, "Not running", "Zeph does not wait in the background, so it takes nothing").button("Open", Do::Show)
            } else {
                Row::line(Glyph::Clock, "Looking…", "")
            };
            return vec![Group { title: String::new(), rows: vec![r] }, limits];
        };
        let quiet = Color::rgb(0x8a94a3);
        let accent = self.kit.accent;
        let size = |n: u64| files::size(n);
        let secs = |t: f32| if t < 0.0995 { format!("{:.0} ms", t * 1000.0) } else { format!("{t:.1} s") };
        let part = |k: f64| if k > 0.0 && k < 0.001 { "under 0.1 %".to_string() } else { format!("{:.1} %", k * 100.0) };

        let now = self.watch.cpu.back().copied().unwrap_or(0.0);
        let most = self.watch.memory.iter().fold(0.0f32, |a, b| a.max(*b));
        let memory = Row::line(Glyph::Stack, "Memory", format!("Launcher only, excluding settings and workers. Recent peak: {}.", size(most as u64)))
            .value(size(s.all.memory))
            .below(Below::Chart(self.watch.memory.iter().copied().collect(), 32e6, accent));
        let cpu = Row::line(
            Glyph::Bolt,
            "Processor",
            format!(
                "{} of work since it started {} ago, {} of one core on average",
                secs(s.all.cpu as f32),
                span(s.all.age),
                part(s.all.cpu / s.all.age.max(1.0))
            ),
        )
        .value(part(now as f64))
        .below(Below::Chart(self.watch.cpu.iter().copied().collect(), 0.1, Color::rgb(0x34c77b)));
        let disk = Row::line(
            Glyph::Folder,
            "On the disk",
            format!(
                "The program is {}. Names of files, covers and pages take {}, settings and history {}{}.",
                size(self.facts.program),
                size(self.facts.cache),
                size(self.facts.kept),
                if self.facts.models > 0 { format!(", models {}", size(self.facts.models)) } else { String::new() }
            ),
        )
        .value(size(self.facts.program + self.facts.cache + self.facts.kept + self.facts.models));
        let window = Row::line(Glyph::Gear, "This window", "Separate settings process, not included in launcher memory").value(size(s.here.memory));

        let active_tool = |m: &About| {
            self.on(&prefs::switch(m))
                && (m.mode != Mode::Ocr || self.on(crate::models::OCR_ENABLED))
                && (m.mode != Mode::Stt || self.on(crate::models::STT_ENABLED))
        };
        let on: Vec<&About> = item::MODES.iter().filter(|m| active_tool(m)).collect();
        // What the memory holds: the largest by name, the rest together.
        let mut held: Vec<(String, u64, Color)> = on.iter().map(|m| (m.name.to_string(), s.of(m.mode).bytes, m.color)).collect();
        held.push(("Letters".into(), s.letters, Color::rgb(0xd5dae2)));
        held.push(("Icons and pictures".into(), s.pictures, Color::rgb(0xff7eb6)));
        held.push(("ML models".into(), s.models, Color::rgb(0x34d399)));
        held.sort_by_key(|h| std::cmp::Reverse(h.1));
        let told: u64 = held.iter().map(|h| h.1).sum();
        let mut parts: Vec<_> = held.into_iter().filter(|h| h.1 > 0).take(5).collect();
        let named: u64 = parts.iter().map(|h| h.1).sum();
        if told > named {
            parts.push(("Other tools".into(), told - named, Color::rgb(0x64748b)));
        }
        parts.push(("The program itself".into(), s.all.memory.saturating_sub(told), Color::rgb(0x3f4a5a)));
        let holds = Row::line(Glyph::Grid, "What the memory holds", "Estimated allocations, not additional process memory").below(Below::Parts(parts));

        let mut each: Vec<(Glyph, Color, &str, watch::Slot, Option<Do>)> = on
            .iter()
            .map(|m| {
                let page = self.pages.iter().position(|p| p.mode == Some(m.mode)).map(|i| Do::Go(Nav::Prefs(i)));
                (m.glyph, m.color, m.name, s.of(m.mode), page)
            })
            .collect();
        each.push((Glyph::Search, Color::rgb(0x9aa4b2), "First page and search", s.of(Mode::Home), Some(Do::Go(Nav::Prefs(0)))));
        each.push((Glyph::Help, Color::rgb(0x9aa4b2), "Help", s.of(Mode::Help), None));
        each.push((Glyph::Power, quiet, "Starting and waiting", s.waits(), None));
        each.retain(|e| e.4.is_some() || e.3.seconds > 0.0);
        each.sort_by(|a, b| b.3.seconds.total_cmp(&a.3.seconds));
        let top = each.first().map_or(0.0, |e| e.3.seconds).max(1e-6);
        let mut rows: Vec<Row> = each
            .into_iter()
            .map(|(glyph, color, name, x, page)| {
                let mut note = match x.opened {
                    _ if name.starts_with("Starting") => "Also what it does while it is closed".to_string(),
                    0 => "Not opened yet".into(),
                    1 => "Opened once".into(),
                    2 => "Opened twice".into(),
                    n => format!("Opened {n} times"),
                };
                if x.bytes > 0 {
                    note += &format!(", keeps {}", size(x.bytes));
                }
                let mut r = Row::line(glyph, name, note).value(secs(x.seconds)).below(Below::Bar(x.seconds / top, color));
                r.icon = Some(Icon::Line(glyph, color));
                match page {
                    Some(d) => r.small(Glyph::Gear, d),
                    None => r,
                }
            })
            .collect();
        let off: Vec<&str> = item::MODES.iter().filter(|m| !active_tool(m)).map(|m| m.name).collect();
        if !off.is_empty() {
            rows.push(Row::line(Glyph::Close, "Turned off", off.join(", ")));
        }

        let mut beside = vec![("Zeph".to_string(), s.all, accent)];
        beside.extend(self.others.iter().map(|(n, f)| (n.clone(), *f, quiet)));
        let top = beside.iter().map(|b| b.1.memory).max().unwrap_or(1).max(1) as f32;
        let mut others: Vec<Row> = beside
            .into_iter()
            .map(|(n, f, color)| {
                Row::line(if n == "Zeph" { Glyph::Star } else { Glyph::Apps }, n, format!("{} of work in {}", secs(f.cpu as f32), span(f.age)))
                    .value(size(f.memory))
                    .below(Below::Bar(f.memory as f32 / top, color))
            })
            .collect();
        if others.len() == 1 {
            others.push(Row::line(Glyph::Check, "No other launcher is running", "When one is, it is shown here beside Zeph"));
        }
        let mut tasks = Vec::new();
        if s.workers[0] > 0 {
            tasks.push("File indexing");
        }
        if s.workers[1] > 0 {
            tasks.push("Image recognition");
        }
        if s.recording {
            tasks.push("Speech recognition");
        }
        let status = if tasks.is_empty() { "No recognition or indexing jobs".into() } else { tasks.join(" · ") };
        let mut jobs = Row::line(Glyph::Pulse, "Active jobs", status);
        if !tasks.is_empty() {
            jobs = jobs.button("Stop jobs", Do::Ask("Stop indexing and recognition?".into(), "Stop", Box::new(Do::StopJobs)));
        }
        let mut activity = vec![
            jobs,
            Row::line(Glyph::Stack, "Worker memory", "File indexing and OCR processes, separate from the launcher").value(size(s.worker_memory)),
            Row::line(Glyph::Mic, "Loaded models", "Estimated weight data held by the launcher").value(size(s.models)),
        ];
        if cfg!(target_os = "linux") {
            let current = match s.limit.as_deref() {
                Some("max") => "Unlimited".into(),
                v => v.and_then(|v| v.parse().ok()).map(size).unwrap_or_else(|| "Unknown".into()),
            };
            activity.push(
                Row::line(Glyph::Stack, "Current cgroup limit", "Read from the launcher’s Linux memory.max, not the requested settings below").value(current),
            );
        }
        vec![
            Group { title: String::new(), rows: vec![memory, cpu, disk, window] },
            Group { title: "Activity".into(), rows: activity },
            limits,
            Group { title: String::new(), rows: vec![holds] },
            Group { title: "Work by tool, since it started".into(), rows },
            Group { title: "Beside the other launchers".into(), rows: others },
        ]
    }
}

/// A length of time in the largest unit that fits.
fn span(secs: f64) -> String {
    let (n, u) = match secs {
        s if s < 90.0 => (s, "second"),
        s if s < 5400.0 => (s / 60.0, "minute"),
        s if s < 129_600.0 => (s / 3600.0, "hour"),
        s => (s / 86_400.0, "day"),
    };
    let n = n.round().max(1.0);
    format!("{n} {u}{}", if n == 1.0 { "" } else { "s" })
}

pub(in crate::control) fn weigh(dir: &std::path::Path) -> u64 {
    let each = |e: std::fs::DirEntry| match e.file_type() {
        Ok(t) if t.is_dir() => weigh(&e.path()),
        Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
        _ => 0,
    };
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(each).sum()
}
