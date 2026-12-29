//! Time zones, from the system's own zone files.

use crate::time::Zone;
use std::path::Path;
use std::sync::OnceLock;

pub fn local() -> Option<Zone> {
    let set = std::env::var("TZ").ok().and_then(|t| named(t.trim_start_matches(':')));
    set.or_else(|| read(Path::new("/etc/localtime")))
}

/// The zone called so: "Europe/Berlin".
pub fn named(name: &str) -> Option<Zone> {
    (!name.contains("..") && !name.starts_with('/')).then(|| read(&Path::new("/usr/share/zoneinfo").join(name)))?
}

fn read(p: &Path) -> Option<Zone> {
    parse(&std::fs::read(p).ok()?)
}

fn parse(d: &[u8]) -> Option<Zone> {
    let n = |i: usize| d.get(i..i + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()) as usize);
    if !d.starts_with(b"TZif") || d.get(4)? < &b'2' {
        return None;
    }
    // Skip the old 32-bit block; the 64-bit one follows it.
    let counts = |at: usize| Some([n(at + 20)?, n(at + 24)?, n(at + 28)?, n(at + 32)?, n(at + 36)?, n(at + 40)?]);
    let [ut, std, leap, times, types, chars] = counts(0)?;
    let at = 44 + times * 5 + types * 6 + chars + leap * 8 + std + ut;
    let [ut, std, leap, times, types, chars] = counts(at)?;
    let t0 = at + 44;
    let (idx, tt) = (t0 + times * 8, t0 + times * 9);
    let names = tt + types * 6;
    let kind = |i: usize| -> Option<(i32, String)> {
        let r = d.get(tt + i * 6..tt + i * 6 + 6)?;
        let s = d.get(names + r[5] as usize..names + chars)?;
        let e = s.iter().position(|c| *c == 0)?;
        Some((i32::from_be_bytes(r[..4].try_into().unwrap()), String::from_utf8_lossy(&s[..e]).into_owned()))
    };
    let first = (0..types).find(|i| d.get(tt + i * 6 + 4) == Some(&0)).unwrap_or(0);
    let (o, name) = kind(first)?;
    let mut changes = vec![(i64::MIN, o, name)];
    for i in 0..times {
        let when = i64::from_be_bytes(d.get(t0 + i * 8..t0 + i * 8 + 8)?.try_into().unwrap());
        let (o, name) = kind(*d.get(idx + i)? as usize)?;
        changes.push((when, o, name));
    }
    let foot = names + chars + leap * 12 + std + ut;
    let rule = String::from_utf8_lossy(d.get(foot..)?).trim().to_string();
    Some(Zone { changes, rule })
}

/// The name of the zone of this computer: "Europe/Berlin".
pub fn here() -> String {
    let link = |p: &str| std::fs::canonicalize(p).ok().and_then(|p| p.to_str().and_then(|p| p.split_once("/zoneinfo/")).map(|p| p.1.to_string()));
    std::env::var("TZ").ok().map(|t| t.trim_start_matches(':').to_string()).filter(|t| t.contains('/')).or_else(|| link("/etc/localtime")).unwrap_or_default()
}

fn table(name: &str) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(format!("/usr/share/zoneinfo/{name}")).unwrap_or_default();
    text.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').map(String::from).collect()).collect()
}

/// Every country: its two letters and its name.
pub fn countries() -> &'static [(String, String)] {
    static ALL: OnceLock<Vec<(String, String)>> = OnceLock::new();
    ALL.get_or_init(|| table("iso3166.tab").into_iter().filter_map(|l| Some((l.first()?.clone(), l.get(1)?.clone()))).collect())
}

/// Every zone with the country it is in, a country's main one first.
pub fn zones() -> &'static [(String, String)] {
    static ALL: OnceLock<Vec<(String, String)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut v: Vec<(String, String)> = Vec::new();
        for l in table("zone.tab").into_iter().chain(table("zone1970.tab")) {
            if let (Some(c), Some(z)) = (l.first().and_then(|c| c.get(..2)), l.get(2)) {
                if !v.iter().any(|v| v.1 == *z) {
                    v.push((c.into(), z.clone()));
                }
            }
        }
        v
    })
}
