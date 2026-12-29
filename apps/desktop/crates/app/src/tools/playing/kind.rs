//! What kind of thing plays.

use crate::launcher::App;
use crate::ui::glyphs::Glyph;
use engine::{apps, mime};
use host::system::Player;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Music,
    Video,
    Podcast,
    Call,
    Sound,
}

pub const TABS: [(&str, Option<Kind>); 6] =
    [("All", None), ("Music", Some(Kind::Music)), ("Videos", Some(Kind::Video)), ("Podcasts", Some(Kind::Podcast)), ("Calls", Some(Kind::Call)), ("Other sound", Some(Kind::Sound))];

impl Kind {
    pub fn glyph(self) -> Glyph {
        match self {
            Kind::Music => Glyph::Music,
            Kind::Video => Glyph::Screen,
            Kind::Podcast => Glyph::Mic,
            Kind::Call => Glyph::Phone,
            Kind::Sound => Glyph::Volume,
        }
    }

    pub fn name(self) -> &'static str {
        ["Music", "Video", "Podcast", "Call", "Sound"][self as usize]
    }
}

/// What this player plays.
pub fn kind(a: &App, p: &Player) -> Kind {
    of(p, program(a, p))
}

/// The installed program that a player is.
pub fn program<'a>(a: &'a App, p: &Player) -> Option<&'a apps::App> {
    apps::of_window(&a.world.apps, &p.entry).or_else(|| apps::of_window(&a.world.apps, &p.name))
}

/// By where it is from, then what the program says of itself, then what is
/// said about the piece.
pub fn of(p: &Player, app: Option<&apps::App>) -> Kind {
    // Sites, which nothing on this computer knows about.
    const CALLS: [&str; 6] = ["meet.google", "zoom.", "teams.", "whereby", "jitsi", "webex"];
    const VIDEOS: [&str; 13] = ["youtube", "youtu.be", "vimeo", "twitch", "netflix", "dailymotion", "disneyplus", "primevideo", "crunchyroll", "jellyfin", "plex", "stremio", "freetube"];
    const MUSIC: [&str; 6] = ["music.", "spotify", "soundcloud", "bandcamp", "deezer", "tidal"];
    // Programs whose own files say "chat", though people talk in them.
    const TALK: [&str; 5] = ["discord", "teams", "element", "mumble", "teamspeak"];
    const PODCASTS: [&str; 2] = ["podcast", "kasts"];

    let any = |t: &str, words: &[&str]| words.iter().any(|w| t.contains(w));
    let is = |category: &str| app.is_some_and(|a| a.is(category));
    let url = p.url.to_lowercase();
    let host = url.split_once("://").map_or("", |u| u.1.split('/').next().unwrap_or(""));
    let name = format!("{} {}", p.name, p.entry).to_lowercase();
    let about = app.map_or(String::new(), |a| format!("{} {}", a.generic, a.comment).to_lowercase());
    let file = mime::of(url.split(['?', '#']).next().unwrap_or(""));

    if p.mic || any(host, &CALLS) || (host.is_empty() && (is("Telephony") || is("VideoConference") || any(&name, &TALK))) {
        return Kind::Call;
    }
    if [p.genre.to_lowercase().as_str(), host, &name, &about].iter().any(|t| any(t, &PODCASTS)) {
        return Kind::Podcast;
    }
    if file.starts_with("audio/") || any(host, &MUSIC) {
        return Kind::Music;
    }
    if file.starts_with("video/") || any(host, &VIDEOS) {
        return Kind::Video;
    }
    let plays = is("Player") || is("Music") || is("TV");
    if (plays && is("Audio") && !is("Video")) || p.role == "music" || !p.album.is_empty() {
        return Kind::Music;
    }
    if (plays && is("Video")) || p.role == "video" {
        return Kind::Video;
    }
    // A browser that says no more than a title most often shows a video.
    if p.stream_only { Kind::Sound } else { Kind::Video }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        let app = |categories: &str, about: &str| apps::App { categories: categories.into(), comment: about.into(), ..Default::default() };
        let music = app("Qt;KDE;AudioVideo;Audio;Player;", "");
        let films = app("AudioVideo;Audio;Video;Player;TV;", "");
        for (name, url, app, k) in [
            ("Firefox", "https://www.youtube.com/watch?v=1", None, Kind::Video),
            ("Firefox", "https://music.youtube.com/watch?v=1", None, Kind::Music),
            ("Chromium", "https://meet.google.com/abc", None, Kind::Call),
            ("mpv", "file:///home/a/song.flac", Some(&films), Kind::Music),
            ("mpv", "file:///home/a/film.mkv", Some(&films), Kind::Video),
            ("Elisa", "", Some(&music), Kind::Music),
            ("Something", "", Some(&app("Audio;Player;", "Listen to podcasts")), Kind::Podcast),
            ("Phone", "", Some(&app("Network;Telephony;", "")), Kind::Call),
            ("Discord", "", None, Kind::Call),
        ] {
            assert_eq!(of(&Player { name: name.into(), url: url.into(), ..Player::default() }, app), k, "{name} {url}");
        }
    }
}
