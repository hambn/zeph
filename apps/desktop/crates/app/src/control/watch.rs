//! What the launcher in the background says about itself, for the page that
//! shows it.

use crate::item::{MODES, Mode};
use crate::load::{SLOTS, WAITS, slot};
use crate::{desk, run};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Slot {
    pub seconds: f32,
    pub opened: u32,
    pub bytes: u64,
}

/// What one look found.
#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub pid: i32,
    slots: Vec<Slot>,
    pub letters: u64,
    pub pictures: u64,
    pub models: u64,
    pub workers: [i32; 2],
    pub recording: bool,
    pub worker_memory: u64,
    pub limit: Option<String>,
    pub all: host::system::Figures,
    /// This window's own.
    pub here: host::system::Figures,
}

impl Sample {
    fn read(t: &str) -> Option<Sample> {
        let mut s = Sample { slots: vec![Slot::default(); SLOTS], ..Sample::default() };
        for l in t.lines() {
            let p: Vec<&str> = l.split('\t').collect();
            let n = |i: usize| p.get(i).and_then(|v: &&str| v.parse::<u64>().ok()).unwrap_or(0);
            match p[0] {
                "pid" => s.pid = n(1) as i32,
                "slot" => {
                    if let Some(x) = s.slots.get_mut(n(1) as usize) {
                        *x = Slot { seconds: n(2) as f32 / 1e6, opened: n(3) as u32, bytes: n(4) };
                    }
                }
                "letters" => s.letters = n(1),
                "pictures" => s.pictures = n(1),
                "workers" => {
                    s.workers = [n(1) as i32, n(2) as i32];
                    s.recording = n(3) != 0;
                }
                "models" => s.models = n(1),
                _ => {}
            }
        }
        (s.pid > 0).then_some(s)
    }

    pub fn of(&self, m: Mode) -> Slot {
        self.slots.get(slot(m)).copied().unwrap_or_default()
    }

    pub fn waits(&self) -> Slot {
        self.slots.get(WAITS).copied().unwrap_or_default()
    }
}

/// Ask the launcher that waits, if there is one.
pub fn ask() -> Option<Sample> {
    if desk::pretending() {
        return Some(sample());
    }
    let mut s = Sample::read(&run::told()?)?;
    s.all = desk::system().figures(s.pid)?;
    s.worker_memory = s.workers.iter().filter(|p| **p > 0).filter_map(|p| desk::system().figures(*p)).map(|f| f.memory).sum();
    #[cfg(target_os = "linux")]
    if let Ok(group) = std::fs::read_to_string(format!("/proc/{}/cgroup", s.pid)) {
        if let Some(path) = group.lines().find_map(|l| l.strip_prefix("0::/")) {
            s.limit = std::fs::read_to_string(std::path::Path::new("/sys/fs/cgroup").join(path).join("memory.max")).ok().map(|v| v.trim().to_owned());
        }
    }
    s.here = desk::system().figures(std::process::id() as i32).unwrap_or_default();
    Some(s)
}

/// How much memory the launcher in the background uses.
pub(super) fn memory() -> Option<u64> {
    if run::waits() { Some(ask()?.all.memory) } else { None }
}

/// The last looks, newest last: how much of one processor, and memory.
#[derive(Default)]
pub struct Watch {
    pub last: Option<Sample>,
    pub cpu: VecDeque<f32>,
    pub memory: VecDeque<f32>,
}

pub const SEEN: usize = 60;
impl Watch {
    pub fn add(&mut self, s: Option<Sample>) {
        let Some(s) = s else { return *self = Watch::default() };
        if let Some(l) = self.last.as_ref().filter(|l| l.pid == s.pid && s.all.age > l.all.age) {
            self.cpu.push_back(((s.all.cpu - l.all.cpu) / (s.all.age - l.all.age)).max(0.0) as f32);
        } else if self.last.is_some() {
            *self = Watch::default();
        }
        self.memory.push_back(s.all.memory as f32);
        for v in [&mut self.cpu, &mut self.memory] {
            if v.len() > SEEN {
                v.pop_front();
            }
        }
        self.last = Some(s);
    }

    /// A while of nothing much, for a picture.
    pub fn pretend(&mut self) {
        self.cpu = (0..SEEN)
            .map(|i| {
                if (20..26).contains(&i) {
                    0.02 + 0.012 * (i % 3) as f32
                } else if i % 17 == 0 {
                    0.002
                } else {
                    0.0
                }
            })
            .collect();
        self.memory = (0..SEEN).map(|i| if (20..30).contains(&i) { 27e6 } else { 21.4e6 }).collect();
    }
}

fn sample() -> Sample {
    let mut s = Sample {
        pid: 1,
        slots: vec![Slot::default(); SLOTS],
        letters: 1_900_000,
        pictures: 3_400_000,
        models: 0,
        workers: [0; 2],
        recording: false,
        worker_memory: 0,
        limit: None,
        all: host::system::Figures { memory: 21_400_000, cpu: 3.42, threads: 3, age: 7_420.0 },
        here: host::system::Figures { memory: 24_800_000, cpu: 0.61, threads: 2, age: 31.0 },
    };
    for (i, m) in MODES.iter().enumerate() {
        let k = (i * 7919 % 97) as f32 / 97.0;
        s.slots[slot(m.mode)] = Slot { seconds: k * k * 0.6, opened: (k * 21.0) as u32, bytes: (k * k * k * 900_000.0) as u64 };
    }
    s.slots[slot(Mode::Home)] = Slot { seconds: 0.94, opened: 64, bytes: 0 };
    s.slots[WAITS] = Slot { seconds: 0.31, ..Slot::default() };
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_report_is_read_back() {
        let s = Sample::read("pid\t42\nslot\t1\t2500000\t3\t900\nletters\t7\npictures\t8\nmodels\t1234\nworkers\t15\t0\t1\n").unwrap();
        assert_eq!(s.workers, [15, 0]);
        assert!(s.recording);
        assert_eq!((s.pid, s.letters, s.pictures, s.models), (42, 7, 8, 1234));
        assert_eq!(s.of(Mode::Apps), Slot { seconds: 2.5, opened: 3, bytes: 900 });
        assert!(Sample::read("nothing").is_none());
    }

    #[test]
    fn a_watch_begins_again_with_another_process() {
        let at = |pid, cpu, age| Some(Sample { pid, all: host::system::Figures { cpu, age, ..Default::default() }, ..Sample::default() });
        let mut w = Watch::default();
        w.add(at(5, 1.0, 10.0));
        w.add(at(5, 1.5, 12.0));
        assert_eq!(w.cpu, [0.25]);
        w.add(at(6, 0.1, 1.0));
        assert!(w.cpu.is_empty() && w.memory.len() == 1);
    }
}
