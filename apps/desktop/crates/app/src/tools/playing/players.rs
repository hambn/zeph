//! Who plays: asked off the thread that draws, with the programs that only
//! make sound, or listen, added to those that say what they are.

use crate::{desk, prefs};
use crate::item::Mode;
use crate::launcher::App;
use crate::work::{Done, Lane};
use host::system::{Player, Stream};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct State {
    /// What plays now first.
    pub list: Vec<Player>,
    at: Option<Instant>,
    asking: bool,
}

impl State {
    /// How far a player has come, going on from what it last said.
    pub fn position(&self, i: usize, now: Instant) -> f64 {
        let Some(p) = self.list.get(i) else { return 0.0 };
        let since = self.at.map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f64());
        (p.at + if p.playing { since } else { 0.0 }).min(p.length)
    }
}

impl App {
    /// Ask the desktop who plays, off this thread.
    pub fn ask_players(&mut self) {
        if std::mem::replace(&mut self.tools.playing.asking, true) {
            return;
        }
        let streams = self.mode == Mode::Playing && !desk::pretending() && prefs::on(&self.world.set, "playing.sounds");
        self.kit.work.run(Lane::Slow, move || {
            let p = desk::system().players();
            let p = if streams { let (out, heard) = desk::system().streams(); join(p, out, heard) } else { p };
            Some(Box::new(move |a: &mut App| {
                a.tools.playing.asking = false;
                a.tools.playing.at = Some(Instant::now());
                if a.tools.playing.list != p {
                    a.tools.playing.list = p;
                    if a.mode == Mode::Playing || (a.mode == Mode::Home && a.field.text.is_empty()) {
                        a.rebuild(true);
                    }
                }
            }) as Done)
        });
    }

    /// Players move on by themselves; look again every second while shown.
    pub fn follow_players(&mut self) {
        if self.mode == Mode::Playing && self.tools.playing.at.is_none_or(|t| t.elapsed() > Duration::from_millis(1000)) {
            self.ask_players();
        }
    }
}

/// The players with how loud each of them is, then what else is heard.
pub fn join(mut players: Vec<Player>, out: Vec<Stream>, heard: Vec<Stream>) -> Vec<Player> {
    let low = |s: &str| s.to_lowercase();
    let same = |p: &Player, s: &Stream| {
        let last = low(p.entry.rsplit('.').next().unwrap_or(""));
        let (n, b) = (low(&s.name), low(&s.binary));
        !n.is_empty() && (n == low(&p.name) || n == last || (!b.is_empty() && (b == last || b == low(&p.name))))
    };
    let mut rest: Vec<Player> = Vec::new();
    for s in &out {
        let listens = heard.iter().any(|h| h.name == s.name && !h.idle);
        if let Some(p) = players.iter_mut().find(|p| same(p, s)) {
            // Of the tabs of a browser, the one whose title it is.
            if p.stream.is_none() || (!p.title.is_empty() && s.title.contains(&p.title)) {
                (p.stream, p.muted) = (Some(s.index), s.muted);
                p.volume = p.volume.or(Some(s.volume));
            }
            p.mic |= listens;
        } else if !s.idle && !rest.iter().any(|p| p.name == s.name) {
            rest.push(Player { mic: listens, ..alone(s) });
        }
    }
    for h in heard.iter().filter(|h| !h.idle) {
        if !players.iter().any(|p| same(p, h)) && !rest.iter().any(|p| p.name == h.name) {
            rest.push(Player { mic: true, volume: None, stream: None, ..alone(h) });
        }
    }
    players.extend(rest);
    players
}

fn alone(s: &Stream) -> Player {
    let dull = ["audiostream", "playback", "audio stream", "audio-src", "playstream", "record", "recordstream", "audiocallbackdriver"].contains(&s.title.to_lowercase().as_str()) || s.title == s.name;
    let mut name = s.name.clone();
    if let Some(c) = name.get(..1).map(str::to_uppercase) {
        name.replace_range(..1, &c);
    }
    Player {
        id: format!("stream:{}", s.name),
        entry: s.binary.clone(),
        title: if dull { String::new() } else { s.title.clone() },
        role: s.role.clone(),
        volume: Some(s.volume),
        muted: s.muted,
        stream: Some(s.index),
        playing: true,
        stream_only: true,
        name,
        ..Player::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::playing::kind::{Kind, of};
    fn p(name: &str, url: &str) -> Player {
        Player { name: name.into(), url: url.into(), ..Player::default() }
    }

    #[test]
    fn sounds_join_their_players() {
        let one = |index: u32, name: &str, title: &str, idle: bool| Stream { index, name: name.into(), binary: name.into(), title: title.into(), volume: 0.5, idle, ..Stream::default() };
        let out = vec![one(1, "Firefox", "AudioStream", false), one(2, "game", "Playback", false), one(3, "asleep", "x", true), one(4, "Talk", "x", false)];
        let heard = vec![one(9, "Talk", "x", false), one(10, "Recorder", "x", false)];
        let v = join(vec![p("Firefox", "")], out, heard);
        let names: Vec<_> = v.iter().map(|p| (p.name.as_str(), of(p, None), p.volume, p.stream)).collect();
        assert_eq!(names, [("Firefox", Kind::Video, Some(0.5), Some(1)), ("Game", Kind::Sound, Some(0.5), Some(2)), ("Talk", Kind::Call, Some(0.5), Some(4)), ("Recorder", Kind::Call, None, None)]);
        assert!(v[1].title.is_empty());
    }
}
