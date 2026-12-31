//! What runs, what it takes, and keeping what we start apart from us.

use crate::linux::bus::{Bus, V, s};
use host::system::Figures;

/// Give a program we started a scope of its own, so that it does not end with
/// us and the desktop counts its memory apart from ours.
pub fn own_scope(pid: u32, name: &str) {
    let Ok(mut b) = Bus::session() else { return };
    let name: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_') { c } else { '_' }).collect();
    let p = |k: &str, v: V| V::Struct(vec![s(k), crate::linux::bus::var(v)]);
    let set = vec![
        p("PIDs", V::Arr("u".into(), vec![V::U32(pid)])),
        p("Slice", s("app.slice")),
        p("MemoryAccounting", V::Bool(true)),
        p("CollectMode", s("inactive-or-failed")),
    ];
    let _ = b.call(
        "org.freedesktop.systemd1",
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
        "StartTransientUnit",
        &[s(&format!("app-{name}-{pid}.scope")), s("fail"), V::Arr("(sv)".into(), set), V::Arr("(sa(sv))".into(), vec![])],
    );
}

/// Name of our own systemd unit when it belongs exclusively to Zeph.
fn zeph_unit() -> Option<String> {
    let cg = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    let unit = cg.lines().next()?.rsplit('/').next()?.trim();
    // Only change the dedicated transient scope we created, never a shell,
    // application group or service merely containing the word “zeph”.
    (unit == format!("app-zeph-{}.scope",std::process::id())).then(||unit.to_owned())
}

/// Enforce or lift a hard cgroupv2 memory ceiling (`MemoryHigh` + `MemoryMax`)
/// on Zeph's own systemd unit. If launched outside a Zeph scope (e.g. from a
/// terminal), creates `app-zeph-<pid>.scope` with the limit already applied so
/// we never touch the caller's shell.
pub fn limit_memory(bytes: Option<u64>) {
    let unit=zeph_unit();
    if bytes.is_none() && unit.is_none(){return;}
    let lim = bytes.unwrap_or(u64::MAX);
    let p = |k: &str, v: V| V::Struct(vec![s(k), crate::linux::bus::var(v)]);
    let Ok(mut b) = Bus::session() else { eprintln!("zeph: cannot set memory limit without a session bus"); return };
    let result=if let Some(unit) = unit {
        let props = vec![
            p("MemoryAccounting", V::Bool(true)),
            p("MemoryHigh", V::U64(lim)),
            p("MemoryMax", V::U64(lim)),
        ];
        b.call(
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
            "SetUnitProperties",
            &[s(&unit), V::Bool(true), V::Arr("(sv)".into(), props)],
        )
    } else {
        let pid = std::process::id();
        let set = vec![
            p("PIDs", V::Arr("u".into(), vec![V::U32(pid)])),
            p("Slice", s("app.slice")),
            p("MemoryAccounting", V::Bool(true)),
            p("MemoryHigh", V::U64(lim)),
            p("MemoryMax", V::U64(lim)),
            p("CollectMode", s("inactive-or-failed")),
        ];
        b.call(
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
            "StartTransientUnit",
            &[s(&format!("app-zeph-{pid}.scope")), s("fail"), V::Arr("(sv)".into(), set), V::Arr("(sa(sv))".into(), vec![])],
        )
    };
    if let Err(e)=result { eprintln!("zeph: could not apply memory limit: {e:?}"); }
}

pub fn figures(pid: i32) -> Option<Figures> {
    let read = |f: &str| std::fs::read_to_string(format!("/proc/{pid}/{f}")).ok();
    let up: f64 = std::fs::read_to_string("/proc/uptime").ok()?.split(' ').next()?.parse().ok()?;
    let stat = read("stat")?;
    // The name before this can hold anything, also spaces.
    let v: Vec<&str> = stat.rsplit_once(") ")?.1.split(' ').collect();
    let n = |i: usize| v.get(i).and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0);
    let kb_of = |text: &str, k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.split_whitespace().next()?.parse::<u64>().ok());
    // Proportional Set Size (Pss) matches what desktop system monitors report:
    // private memory plus a fair share of shared libraries and mapped files.
    let memory = read("smaps_rollup")
        .and_then(|s| kb_of(&s, "Pss:"))
        .or_else(|| {
            let status = read("status")?;
            kb_of(&status, "VmRSS:").or_else(|| Some(kb_of(&status, "RssAnon:").unwrap_or(0) + kb_of(&status, "RssShmem:").unwrap_or(0)))
        })
        .unwrap_or(0)
        * 1024;
    Some(Figures { memory, cpu: (n(11) + n(12)) / 100.0, age: up - n(19) / 100.0, threads: n(17) as u32 })
}

/// Bytes that are its own, from its `statm`.
fn private(statm: &str) -> u64 {
    let pages: Vec<u64> = statm.split(' ').filter_map(|v| v.trim().parse().ok()).collect();
    pages.get(1).copied().unwrap_or(0).saturating_sub(pages.get(2).copied().unwrap_or(0)) * 4096
}

/// What runs for this user, by name, with process ids and the memory in use.
pub fn processes() -> Vec<(String, Vec<i32>, u64)> {
    use std::os::unix::fs::MetadataExt;
    let (me, uid) = (std::process::id() as i32, sys::uid());
    let mut out: Vec<(String, Vec<i32>, u64)> = Vec::new();
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()).filter(|p| *p != me) else { continue };
        if e.metadata().map_or(true, |m| m.uid() != uid) {
            continue;
        }
        let read = |f: &str| std::fs::read_to_string(e.path().join(f)).unwrap_or_default();
        let short = read("comm").trim_end().to_string();
        // The short name is cut at 15 letters; the command has all of it.
        let line = read("cmdline");
        let full = line.split('\0').next().unwrap_or("").rsplit('/').next().unwrap_or("");
        let name = if short.len() == 15 && full.starts_with(&short) { full.to_string() } else { short };
        // Without shared pages, which many processes would count again.
        let size = private(&read("statm"));
        if name.is_empty() {
            continue;
        }
        match out.iter_mut().find(|o| o.0 == name) {
            Some(o) => {
                o.1.push(pid);
                o.2 += size;
            }
            None => out.push((name, vec![pid], size)),
        }
    }
    out.sort_by(|a, b| b.2.cmp(&a.2));
    out
}
