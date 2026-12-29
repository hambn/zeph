//! The pages of Windows' own settings, and the tasks of its Control Panel.
//!
//! Windows keeps a list of its settings for its own search: which page each is
//! on, what `ms-settings:` calls that page, and where the words for it are. The
//! tasks of the Control Panel are a folder in the shell.

use engine::dirs;
use engine::panels::Panel;
use engine::search::fold;
use engine::shell::{Item, PROGRAM};
use paint::font::Font;
use paint::path::{Matrix, Pt, Seg};
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;
use sys::Map;
use sys::windows::{com, text, wide};

#[link(name = "shlwapi", kind = "raw-dylib")]
unsafe extern "system" {
    fn SHLoadIndirectString(what: *const u16, out: *mut u16, len: u32, reserved: *mut c_void) -> i32;
}

/// Every task of the Control Panel, and the Control Panel itself.
const TASKS: &str = "shell:::{ED7BA470-8E54-465E-825C-99712043E01C}";
const CONTROL: &str = "shell:ControlPanelFolder";

/// How Windows groups its pages: what their names begin with, and a color.
const GROUPS: &[(&str, u32, &[&str])] = &[
    ("System", 0x3b82f6, &[]),
    ("Bluetooth & devices", 0x0ea5b7, &["Devices", "PCSystemBluetooth", "PCSystemDevice", "PCSystemAutoPlay", "Usb", "RadialController"]),
    ("Network & internet", 0x0284c7, &["Network", "GroupNetwork"]),
    ("Personalization", 0xdb4c8f, &["Personaliz", "Background", "Colors", "Themes", "LockScreen", "Start", "Taskbar", "Fonts", "DevicesDL", "UserIntent"]),
    ("Apps", 0xe07b2c, &["Apps", "AdvancedApps", "InstalledApps", "OptionalFeatures", "Startup", "Video", "Maps", "Resume", "AppActions", "AppUpdates"]),
    ("Accounts", 0x2f9e68, &["Accounts", "YourFamily", "SignIn", "Passkeys", "OtherUsers", "WorkAccess"]),
    ("Time & language", 0x7c5ce0, &["TimeRegion", "Speech"]),
    ("Gaming", 0x3f9142, &["Gam"]),
    ("Accessibility", 0x2563c9, &["EaseOfAccess"]),
    ("Privacy & security", 0x5b6b83, &["Privacy", "GroupPrivacy", "WindowsDefender", "FindMyDevice", "DeviceEncryption", "Search", "RationalizedSearch", "A9", "C2D"]),
    ("Windows Update", 0x1290c4, &["RestoreMusUpdate", "Flights"]),
];

/// The pages people look for most, in Windows' order. They are all there is
/// where Windows' list is not what it was.
const KNOWN: &str = "display Display\nsound Sound\nnotifications Notifications\nquiethours Focus\npowersleep Power\nstoragesense Storage\nmultitasking Multitasking\nactivation Activation\ntroubleshoot Troubleshoot\nrecovery Recovery\nproject Projecting to this PC\nremotedesktop Remote Desktop\nclipboard Clipboard\nabout About\nbluetooth Bluetooth & devices\nprinters Printers & scanners\nmousetouchpad Mouse\ndevices-touchpad Touchpad\nautoplay AutoPlay\nusb USB\nnetwork-status Network & internet\nnetwork-wifi Wi-Fi\nnetwork-ethernet Ethernet\nnetwork-vpn VPN\nnetwork-mobilehotspot Mobile hotspot\nnetwork-airplanemode Airplane mode\nnetwork-proxy Proxy\npersonalization-background Background\ncolors Colors\nthemes Themes\nlockscreen Lock screen\npersonalization-start Start\ntaskbar Taskbar\nfonts Fonts\nappsfeatures Installed apps\ndefaultapps Default apps\noptionalfeatures Optional features\nstartupapps Startup\nyourinfo Your info\nsigninoptions Sign-in options\notherusers Other users\ndateandtime Date & time\nregionlanguage Language & region\ntyping Typing\nspeech Speech\ngaming-gamebar Game Bar\ngaming-gamemode Game Mode\neaseofaccess-display Text size\neaseofaccess-magnifier Magnifier\neaseofaccess-narrator Narrator\neaseofaccess-keyboard Accessibility keyboard\nprivacy Privacy & security\nprivacy-location Location\nprivacy-webcam Camera\nprivacy-microphone Microphone\nwindowsdefender Windows Security\nwindowsupdate Windows Update";

/// Windows' list of its settings.
fn list() -> Option<PathBuf> {
    let all = std::fs::read_dir(windows().join("ImmersiveControlPanel/Settings")).ok()?;
    let all = all.flatten().filter(|f| f.file_name().to_string_lossy().starts_with("AllSystemSettings_"));
    all.max_by_key(|f| f.metadata().map_or(0, |m| m.len())).map(|f| f.path())
}

fn windows() -> PathBuf {
    std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()).into()
}

/// Tells when an update of Windows brought other settings.
pub fn stamp() -> Option<SystemTime> {
    list().unwrap_or_else(windows).metadata().ok()?.modified().ok()
}

pub fn panels() -> Vec<Panel> {
    let xml = list().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    let mut pages = pages(&xml, said);
    if pages.len() < 20 {
        pages = KNOWN.lines().filter_map(|l| l.split_once(' ')).map(|(id, name)| Page { of: id.into(), id: id.into(), names: vec![name.into()], ..Page::default() }).collect();
    }
    let mut signs = Signs::default();
    let mut v: Vec<Panel> = pages.into_iter().map(|p| p.panel(&mut signs)).collect();
    v.sort_by(|a, b| a.place.cmp(&b.place));
    let own = v.len();
    let last = GROUPS.len() as u32 * 100;
    control(CONTROL, own, &mut v, |_| (last, "Control Panel".into()));
    control(TASKS, own, &mut v, |i| (last + 1, i.text(&PROGRAM).unwrap_or_else(|| "Control Panel".into())));
    v
}

/// Add what is in a folder of the Control Panel, but nothing twice.
fn control(folder: &str, own: usize, v: &mut Vec<Panel>, place: impl Fn(&Item) -> (u32, String)) {
    let mut found = Vec::new();
    for i in Item::named(folder).map(|f| f.children()).unwrap_or_default() {
        let (name, path) = (i.name(), i.path());
        let title = fold(&name);
        if name.is_empty() || path.is_empty() || v[own..].iter().chain(&found).any(|p: &Panel| p.title == title) {
            continue;
        }
        let place = place(&i);
        // A task looks like the part of the Control Panel that it is from.
        let icon = v[own..].iter().find(|p| p.name == place.1).map_or_else(|| format!("of:shell:{path}"), |p| p.icon.clone());
        found.push(Panel {
            id: path.rsplit('\\').next().unwrap_or(&path).into(),
            icon,
            line: vec![format!("shell:{path}")],
            group: place.1.clone(),
            about: place.1.clone(),
            title,
            name,
            place,
            ..Panel::default()
        });
    }
    found.sort_by(|a, b| (&a.place, &a.title).cmp(&(&b.place, &b.title)));
    v.extend(found);
}

/// The words that a name like "@{windows?ms-resource://…}" stands for.
fn said(name: &str) -> Option<String> {
    com::begin();
    let mut b = [0u16; 1024];
    let ok = unsafe { SHLoadIndirectString(wide(name).as_ptr(), b.as_mut_ptr(), b.len() as u32, std::ptr::null_mut()) } >= 0;
    Some(text(&b)).filter(|t| ok && !t.is_empty() && !t.starts_with('@'))
}

/// One page of the settings, as it is put together.
#[derive(Default)]
struct Page {
    /// What Windows calls it, as in "EaseOfAccessMouse".
    of: String,
    /// What `ms-settings:` calls it.
    id: String,
    /// The best first.
    names: Vec<String>,
    /// What can be set on it.
    holds: Vec<String>,
    words: String,
    /// The font and the character of its sign.
    sign: (String, String),
}

/// What is between the first `<tag>` and its end.
fn within<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    let s = &s[s.find(&format!("<{tag}>"))? + tag.len() + 2..];
    Some(s[..s.find("</")?].trim())
}

fn pages(xml: &str, said: impl Fn(&str) -> Option<String>) -> Vec<Page> {
    let mut v: Vec<Page> = Vec::new();
    let mut settings = Vec::new();
    for x in xml.split("<SearchableContent").skip(1) {
        let Some(path) = x.split("<Path>").nth(1) else { continue };
        let Some(of) = within(path, "PageID").and_then(|p| p.strip_prefix("SettingsPage")) else { continue };
        let Some(name) = within(x, "Description") else { continue };
        if x.contains("<SettingID>") || x.contains("<GroupID>") {
            settings.push((of, name));
            continue;
        }
        let ids: Vec<&str> = within(path, "PolicyIds").unwrap_or("").split(';').filter(|i| !i.is_empty()).collect();
        // Nothing opens those without, and Mixed Reality is no more.
        if ids.is_empty() || of.starts_with("Holographic") || of.starts_with("Environment") {
            continue;
        }
        let Some(name) = said(name) else { continue };
        let id = main(&ids, of).to_string();
        let words = within(x, "HighKeywords").and_then(&said).unwrap_or_default();
        if let Some(p) = v.iter_mut().find(|p| p.id == id) {
            // The same page under another name: the one like its id goes first.
            let first = like(&name, &id) && !like(&p.names[0], &id) || !within(x, "Filename").is_some_and(twin) && !like(&p.names[0], &id);
            p.names.insert(if first { 0 } else { p.names.len() }, name);
            p.words.push_str(&words);
            continue;
        }
        let sign = (within(x, "FontFilePath").unwrap_or("").to_string(), within(x, "Glyph").unwrap_or("").to_string());
        v.push(Page { of: of.into(), id, names: vec![name], holds: Vec::new(), words, sign });
    }
    for (of, name) in settings {
        if let Some(p) = v.iter_mut().find(|p| p.of == of) {
            p.holds.extend(said(name).map(|n| n.trim().to_string()).filter(|n| !n.is_empty()));
        }
    }
    v
}

/// "SettingsPageColors-2" is there besides "SettingsPageColors".
fn twin(file: &str) -> bool {
    file.rsplit_once('-').is_some_and(|(_, n)| n.parse::<u32>().is_ok())
}

/// Whether a name has the beginning of a page's id in it.
fn like(name: &str, id: &str) -> bool {
    let id = id.rsplit('-').next().unwrap_or(id);
    fold(name).split(|c: char| !c.is_alphanumeric()).any(|w| w.chars().count() > 3 && id.starts_with(w))
}

/// Which of its ids opens the page itself, not a part of it.
fn main<'a>(ids: &[&'a str], of: &str) -> &'a str {
    let of = of.to_lowercase();
    let whole = ids.iter().filter(|i| of.contains(**i)).max_by_key(|i| i.len());
    let parts = |i: &str| ids.iter().filter(|o| o.strip_prefix(i).is_some_and(|r| r.starts_with('-'))).count();
    let root = ids.iter().rev().max_by_key(|i| parts(i)).filter(|i| parts(i) > 0);
    whole.or(root).unwrap_or(&ids[0])
}

impl Page {
    fn group(&self) -> usize {
        // The longest beginning wins: "DevicesDL" is no device.
        let fits = |g: &[&str]| g.iter().filter(|b| self.of.starts_with(**b)).map(|b| b.len()).max().unwrap_or(0);
        let best = (0..GROUPS.len()).rev().max_by_key(|&i| fits(GROUPS[i].2)).unwrap_or(0);
        if fits(GROUPS[best].2) > 0 { best } else { 0 }
    }

    fn panel(self, signs: &mut Signs) -> Panel {
        let group = self.group();
        let (title, name) = (fold(&self.names[0]), self.names[0].clone());
        let mut other: Vec<String> = self.words.split([';', ',']).map(|w| fold(w.trim())).filter(|w| w.chars().count() > 2).collect();
        other.extend(self.names[1..].iter().map(|n| fold(n)));
        other.sort();
        other.dedup();
        let short: Vec<&str> = self.holds.iter().map(|h| h.as_str()).filter(|h| h.chars().count() < 40).take(3).collect();
        Panel {
            icon: signs.icon(&self.sign, GROUPS[group].1).unwrap_or_default(),
            line: vec![format!("ms-settings:{}", self.id)],
            about: if short.is_empty() { GROUPS[group].0.into() } else { short.join(", ") },
            text: fold(&self.holds.join(" ")),
            group: GROUPS[group].0.into(),
            // As Windows has them, the rest by name.
            place: (group as u32 * 100 + KNOWN.lines().position(|l| l.split_once(' ').is_some_and(|k| k.0 == self.id)).unwrap_or(99) as u32, name.clone()),
            id: self.id,
            title,
            other,
            name,
        }
    }
}

/// Draws the signs of the pages: white, on a tile in the color of their group.
#[derive(Default)]
struct Signs {
    fonts: HashMap<String, Option<Font>>,
}

impl Signs {
    fn icon(&mut self, (font, sign): &(String, String), color: u32) -> Option<String> {
        let c = sign.chars().next()?;
        let file = dirs::cache().join("icons").join(format!("page-{}-{:x}.svg", if font.is_empty() { "s" } else { "o" }, c as u32));
        if !file.is_file() {
            let font = self.fonts.entry(font.clone()).or_insert_with(|| open(font)).as_ref()?;
            let d = drawn(font, c)?;
            let light = (0..3).fold(0, |v, i| v | (((color >> (i * 8) & 255) * 3 + 255) / 4) << (i * 8));
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#{light:06x}"/><stop offset="1" stop-color="#{color:06x}"/></linearGradient></defs><rect x="3" y="3" width="42" height="42" rx="11" fill="url(#g)"/><path fill="#fff" d="{d}"/></svg>"##
            );
            std::fs::create_dir_all(file.parent()?).ok()?;
            dirs::write(&file, svg.as_bytes()).ok()?;
        }
        Some(dirs::text(&file))
    }
}

fn open(file: &str) -> Option<Font> {
    let fonts = windows().join("Fonts");
    let given = (!file.is_empty()).then(|| PathBuf::from(sys::expand(file)));
    let files = given.into_iter().chain([fonts.join("SegoeIcons.ttf"), fonts.join("segmdl2.ttf")]);
    files.filter_map(|f| Font::new(Arc::new(Map::file(&f).ok()?), 400.0)).next()
}

/// A character as the path of a picture of 48 by 48.
fn drawn(font: &Font, c: char) -> Option<String> {
    let g = font.glyph(c);
    if g == 0 {
        return None;
    }
    let path = font.outline(g);
    let k = 25.0 / font.units;
    // These signs fill their square, which begins a little below the line.
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for s in &path.0 {
        if let Seg::Move(p) | Seg::Line(p) | Seg::Quad(_, p) | Seg::Cubic(_, _, p) = s {
            (lo, hi) = (lo.min(p.y), hi.max(p.y));
        }
    }
    let m = Matrix([k, 0.0, 0.0, -k, 24.0 - font.advance(g) * k / 2.0, 24.0 + (lo + hi) / 2.0 * k]);
    let at = |p: &Pt| {
        let p = m.apply(*p);
        format!("{:.2} {:.2} ", p.x, p.y)
    };
    let d: String = path.0.iter().map(|s| match s {
        Seg::Move(p) => format!("M{}", at(p)),
        Seg::Line(p) => format!("L{}", at(p)),
        Seg::Quad(a, p) => format!("Q{}{}", at(a), at(p)),
        Seg::Cubic(a, b, p) => format!("C{}{}{}", at(a), at(b), at(p)),
        Seg::Close => "Z".into(),
    }).collect();
    (!d.is_empty()).then_some(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<PCSettings>
        <SearchableContent><Filename>AAA_SettingsPageColors-2</Filename><Glyph>c</Glyph><SettingPaths><Path><PageID>SettingsPageColors</PageID><PolicyIds>colors;personalization-colors</PolicyIds></Path></SettingPaths><Description>Color settings</Description><HighKeywords>dark;accent</HighKeywords></SearchableContent>
        <SearchableContent X=\"y\"><Filename>AAA_SettingsPageColors</Filename><Path><PageID>SettingsPageColors</PageID><PolicyIds>colors;personalization-colors</PolicyIds></Path><Description>Light theme</Description></SearchableContent>
        <SearchableContent><Filename>AAA_X</Filename><Path><PageID>SettingsPageColors</PageID><SettingID>X</SettingID><PolicyIds>colors</PolicyIds></Path><Description>Accent on title bars</Description></SearchableContent>
        <SearchableContent><Filename>Classic_1</Filename><DeepLink>control.exe</DeepLink><Description>Control</Description></SearchableContent></PCSettings>";

    #[test]
    fn list_of_settings() {
        let v = pages(XML, |s| Some(s.to_string()));
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].id.as_str(), v[0].names.join("|")), ("colors", "Color settings|Light theme".into()));
        assert_eq!((v[0].holds.join("|"), v[0].group()), ("Accent on title bars".into(), 3));
    }

    #[test]
    fn main_id() {
        for (ids, of, id) in [
            ("apps-volume;audio-outputdevices;sound;sound-devices", "Audio", "sound"),
            ("assignedaccess;otherusers", "OtherUsers", "otherusers"),
            ("network-airplanemode;proximity", "NetworkAirplaneMode", "network-airplanemode"),
            ("personalization-start;personalization-start-places", "Start", "personalization-start"),
        ] {
            assert_eq!(main(&ids.split(';').collect::<Vec<_>>(), of), id);
        }
    }

    #[test]
    fn known_pages() {
        assert!(KNOWN.lines().all(|l| l.split_once(' ').is_some_and(|(id, n)| !id.is_empty() && !n.is_empty())));
    }
}
