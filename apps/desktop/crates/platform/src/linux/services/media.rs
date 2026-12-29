//! What plays, through MPRIS.

use super::said;
use crate::linux::bus::{Bus, V, s};
use host::system::{Outcome, Player};

const MPRIS: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

fn all(b: &mut Bus, dest: &str, path: &str, iface: &str) -> Option<V> {
    let m = b.call_with(dest, path, "org.freedesktop.DBus.Properties", "GetAll", &[s(iface)], &[], 700).ok()?;
    m.body.into_iter().next()
}

/// Everything that plays, what plays now first.
pub fn players() -> Vec<Player> {
    let Ok(mut b) = Bus::session() else { return Vec::new() };
    let names: Vec<String> = b.names().into_iter().filter(|n| n.starts_with("org.mpris.MediaPlayer2.") && !n.ends_with(".playerctld")).collect();
    let mut v: Vec<Player> = Vec::new();
    for id in names {
        let Some(p) = all(&mut b, &id, MPRIS, PLAYER) else { continue };
        let me = all(&mut b, &id, MPRIS, "org.mpris.MediaPlayer2");
        let own = |k: &str| me.as_ref().and_then(|m| m.get(k)).map(|v| v.plain().str().to_string()).unwrap_or_default();
        let meta = p.get("Metadata").map(|m| m.plain().clone());
        let tag = |k: &str| meta.as_ref().and_then(|m| m.get(k)).map(|v| v.plain().clone());
        let text = |k: &str| tag(k).map(|v| if v.list().is_empty() { v.str().to_string() } else { v.list().iter().map(|x| x.str()).collect::<Vec<_>>().join(", ") }).unwrap_or_default();
        let num = |k: &str| p.get(k).and_then(|v| v.plain().num());
        let art = text("mpris:artUrl");
        let can = |k: &str| p.get(k).is_none_or(|v| !matches!(v.plain(), V::Bool(false)));
        let q = Player {
            name: own("Identity"),
            entry: own("DesktopEntry"),
            title: text("xesam:title"),
            artist: text("xesam:artist"),
            album: text("xesam:album"),
            art: art.strip_prefix("file://").map(unescape).or_else(|| art.starts_with("https://").then_some(art)).unwrap_or_default(),
            playing: p.get("PlaybackStatus").is_some_and(|v| v.plain().str() == "Playing"),
            length: tag("mpris:length").and_then(|v| v.num()).unwrap_or(0.0) / 1e6,
            at: num("Position").unwrap_or(0.0) / 1e6,
            volume: num("Volume"),
            genre: text("xesam:genre"),
            url: text("xesam:url"),
            can: (can("CanGoNext"), can("CanGoPrevious"), can("CanSeek")),
            id,
            ..Player::default()
        };
        // Browsers and Plasma's browser add-on both offer the same tab.
        match v.iter_mut().find(|o| !o.title.is_empty() && o.title == q.title) {
            Some(o) if o.art.is_empty() && !q.art.is_empty() => *o = q,
            Some(_) => {}
            None => v.push(q),
        }
    }
    v.sort_by_key(|p| (!p.playing, p.title.is_empty()));
    v
}

fn unescape(u: &str) -> String {
    let b = u.as_bytes();
    let (mut o, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let code = (b[i] == b'%').then(|| u.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        o.push(code.unwrap_or(b[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&o).into_owned()
}

/// `PlayPause`, `Next`, `Previous`, `Louder`, `Quieter`, `Back` or `Forward`.
pub fn media(id: &str, what: &str) -> Outcome<()> {
    let mut b = Bus::session().map_err(said)?;
    match what {
        "Louder" | "Quieter" => {
            let v = b.property(id, MPRIS, PLAYER, "Volume").map_err(said)?.num().unwrap_or(1.0);
            let v = (v + if what == "Louder" { 0.1 } else { -0.1 }).clamp(0.0, 1.0);
            b.call(id, MPRIS, "org.freedesktop.DBus.Properties", "Set", &[s(PLAYER), s("Volume"), crate::linux::bus::var(V::F64(v))]).map_err(said)?;
        }
        "Back" | "Forward" => {
            b.call(id, MPRIS, PLAYER, "Seek", &[V::I64(if what == "Back" { -10_000_000 } else { 10_000_000 })]).map_err(said)?;
        }
        "Raise" => {
            b.call(id, MPRIS, "org.mpris.MediaPlayer2", "Raise", &[]).map_err(said)?;
        }
        _ => {
            b.call(id, MPRIS, PLAYER, what, &[]).map_err(said)?;
        }
    }
    Ok(())
}
