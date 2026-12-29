//! The pages of Plasma's own settings.

use super::cbor::Cbor;
use engine::dirs;
use engine::json::Json;
use host::system::Panel;
use engine::search::fold;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A category's name, the one it is in, and its place among the others.
pub(super) type Groups = HashMap<String, (String, String, u32)>;

/// Where the modules are, each with the program that shows them.
fn folders() -> Vec<(PathBuf, &'static str)> {
    let given = std::env::var("QT_PLUGIN_PATH").unwrap_or_default();
    let known = ["/usr/lib/qt6/plugins", "/usr/lib64/qt6/plugins", "/usr/lib/x86_64-linux-gnu/qt6/plugins", "/usr/lib/aarch64-linux-gnu/qt6/plugins", "/run/current-system/sw/lib/qt-6/plugins"];
    let roots: Vec<PathBuf> = given.split(':').filter(|d| !d.is_empty()).chain(known).map(|d| Path::new(d).join("plasma/kcms")).filter(|d| d.is_dir()).collect();
    let mut v = Vec::new();
    for r in roots {
        for (sub, with) in [("systemsettings", "systemsettings"), ("systemsettings_qwidgets", "systemsettings"), ("kinfocenter", "kinfocenter")] {
            if r.join(sub).is_dir() {
                v.push((r.join(sub), with));
            }
        }
        v.push((r, "systemsettings"));
    }
    v
}

/// Whether there are pages to show.
pub fn has_panels() -> bool {
    !folders().is_empty()
}

/// Tells when modules were added or removed.
pub fn stamp() -> Option<SystemTime> {
    folders().iter().filter_map(|f| f.0.metadata().ok()?.modified().ok()).max()
}

/// "de_DE.UTF-8" is `de_DE`, or else `de`.
fn languages() -> Vec<String> {
    let l = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default();
    let l = l.split(['.', '@']).next().unwrap_or("").to_string();
    let short = l.split('_').next().unwrap_or("").to_string();
    if short == "en" || short.len() < 2 { Vec::new() } else { vec![l, short] }
}

pub fn panels() -> Vec<Panel> {
    let groups = groups();
    let langs = languages();
    let mut v: Vec<Panel> = Vec::new();
    for (dir, with) in folders() {
        let Ok(list) = std::fs::read_dir(&dir) else { continue };
        for f in list.flatten().map(|e| e.path()) {
            let Some(id) = f.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".so")).map(String::from) else { continue };
            if v.iter().any(|p| p.id == id && p.line[0] == with) {
                continue;
            }
            let Some(m) = metadata(&f) else { continue };
            v.extend(panel(&id, with, &m, &groups, &langs));
        }
    }
    v
}

pub(super) fn panel(id: &str, with: &str, m: &Json, groups: &Groups, langs: &[String]) -> Option<Panel> {
    let k = m.get("KPlugin");
    let forms = k.get("FormFactors").list();
    let name = k.get("Name").str().to_string();
    // Made for phones, or the front page of the settings themselves.
    if name.is_empty() || (!forms.is_empty() && !forms.iter().any(|f| f.str() == "desktop")) || m.get("X-KDE-System-Settings-Parent-Category").str() == "rootcategory" {
        return None;
    }
    if !engine::apps::runs(with) {
        return None;
    }
    let said = |of: &Json, key: &str| -> Vec<String> { std::iter::once(key.to_string()).chain(langs.iter().map(|l| format!("{key}[{l}]"))).map(|k| of.get(&k).str().to_string()).filter(|s| !s.is_empty()).collect() };
    let about = k.get("Description").str().trim().to_string();
    let mut other: Vec<String> = said(m, "X-KDE-Keywords").iter().flat_map(|s| s.split([',', ';'])).map(|w| fold(w.trim())).filter(|w| !w.is_empty()).collect();
    other.extend(said(k, "Name").iter().skip(1).map(|n| fold(n)));
    let (group, weight) = if with == "kinfocenter" { ("System information".to_string(), 9000) } else { top(groups, m.get("X-KDE-System-Settings-Parent-Category").str()) };
    Some(Panel {
        id: id.into(),
        title: fold(&name),
        text: fold(&said(k, "Description").join(" ")),
        other,
        icon: k.get("Icon").str().into(),
        line: vec![with.into(), id.into()],
        place: (weight, group.clone()),
        group,
        about: if about == name { String::new() } else { about },
        name,
    })
}

fn groups() -> Groups {
    let mut v = HashMap::new();
    for d in dirs::data() {
        let Ok(list) = std::fs::read_dir(d.join("systemsettings/categories")) else { continue };
        for f in list.flatten() {
            let Ok(t) = std::fs::read_to_string(f.path()) else { continue };
            let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).unwrap_or("").trim().to_string();
            v.entry(get("X-KDE-System-Settings-Category")).or_insert_with(|| (get("Name"), get("X-KDE-System-Settings-Parent-Category"), get("X-KDE-Weight").parse().unwrap_or(1000)));
        }
    }
    v
}

/// The outermost category that `of` is in.
pub(super) fn top(groups: &Groups, of: &str) -> (String, u32) {
    let mut at = of;
    for _ in 0..8 {
        match groups.get(at) {
            Some((name, up, weight)) if up.is_empty() => return (name.clone(), *weight),
            Some((_, up, _)) => at = up,
            None => break,
        }
    }
    ("More".into(), 8000)
}

/// What a Qt plugin says about itself. It is in a note near the beginning of
/// the file, so that nobody has to run it to know.
fn metadata(file: &Path) -> Option<Json> {
    let mut f = std::fs::File::open(file).ok()?;
    let mut b = Vec::with_capacity(1 << 16);
    f.by_ref().take(1 << 16).read_to_end(&mut b).ok()?;
    if let Some(v) = note(&b) {
        return Some(v);
    }
    f.take(1 << 24).read_to_end(&mut b).ok()?;
    note(&b)
}

pub(super) fn note(b: &[u8]) -> Option<Json> {
    const NAME: &[u8] = b"qt-project!\0";
    let at = b.windows(NAME.len()).position(|w| w == NAME)? + NAME.len();
    // Four bytes of versions, then the map; 4 is what the author wrote.
    let v = Cbor::new(b, at + 4).value(0)?;
    if let Json::Map(m) = v { m.into_iter().find(|p| p.0 == "4").map(|p| p.1) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::panels::score;

    fn text(s: &str) -> Vec<u8> {
        let mut v = vec![0x78, s.len() as u8];
        v.extend(s.as_bytes());
        v
    }

    #[test]
    fn reads_what_a_plugin_says() {
        let mut b = b"\x7fELF....qt-project!\0\x01\x06\x0c\x03\xbf\x02".to_vec();
        b.extend(text("org.kde.KPluginFactory"));
        b.extend([0x04, 0xa3]);
        b.extend(text("KPlugin"));
        b.push(0xbf);
        for (k, v) in [("Name", "Night Light"), ("Description", "Adjust screen color temperature based on time"), ("Icon", "redshift")] {
            b.extend(text(k));
            b.extend(text(v));
        }
        b.extend(text("FormFactors"));
        b.push(0x82);
        b.extend(text("tablet"));
        b.extend(text("desktop"));
        b.push(0xff);
        b.extend(text("X-KDE-Keywords"));
        b.extend(text("blue light, Dark Mode,warm"));
        b.extend(text("X-KDE-Weight"));
        b.extend([0x18, 60, 0xff]);
        let m = note(&b).unwrap();
        assert_eq!(m.get("X-KDE-Weight").num(), Some(60.0));
        let p = panel("kcm_nightlight", "sh", &m, &Groups::new(), &[]).unwrap();
        assert_eq!((p.name.as_str(), p.group.as_str()), ("Night Light", "More"));
        assert!(score(&p, "night") > 85.0 && score(&p, "dark mode") == 74.0 && score(&p, "dark") == 68.0 && score(&p, "temperature") == 58.0);
        assert_eq!((score(&p, "ngt"), score(&p, "li")), (0.0, 0.0));
        // Cut off anywhere, it is no metadata; never a crash.
        for n in 0..b.len() - 1 {
            note(&b[..n]);
        }
    }

    #[test]
    fn finds_the_outermost_group() {
        let g: Groups = [("display", ("Display", "input", 210)), ("input", ("Input & Output", "", 30)), ("a", ("A", "a", 1))].map(|(k, (n, u, w))| (k.to_string(), (n.to_string(), u.to_string(), w))).into();
        assert_eq!(top(&g, "display"), ("Input & Output".into(), 30));
        assert_eq!(top(&g, "a").0, "More");
    }
}
