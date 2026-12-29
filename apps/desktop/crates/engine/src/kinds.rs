//! Kinds of files, by how their names end.
//!
//! The desktop's list of file types says what most endings are, so a format
//! that is new to the system is sorted without being named here. What that
//! list leaves open, or sees differently from most people, is in `ends`.

use crate::mime;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folders,
    Documents,
    Pictures,
    Videos,
    Music,
    Code,
    Archives,
}

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Folders, Kind::Documents, Kind::Pictures, Kind::Videos, Kind::Music, Kind::Code, Kind::Archives];

    pub fn name(self) -> &'static str {
        ["Folders", "Documents", "Pictures", "Videos", "Music", "Code", "Archives"][self as usize]
    }

    /// Always this kind: enough to go by on a system without the list.
    pub(crate) fn ends(self) -> &'static str {
        match self {
            Kind::Folders => "",
            Kind::Documents => "pdf doc docx odt rtf txt md tex epub mobi azw3 djvu xls xlsx ods csv ppt pptx odp pages numbers key",
            Kind::Pictures => "png jpg jpeg gif webp svg avif heic heif jxl bmp tif tiff ico xcf psd kra raw cr2 nef arw dng",
            Kind::Videos => "mp4 mkv webm mov avi m4v mpg mpeg wmv flv ogv 3gp",
            Kind::Music => "mp3 flac ogg opus wav m4a aac wma aiff mid midi",
            Kind::Code => "rs c h cpp hpp cc py js jsx ts tsx mjs go java kt swift rb php lua sh zsh fish html css scss json toml yaml yml xml sql nix qml vue svelte zig cs dart",
            Kind::Archives => "zip tar gz xz zst bz2 7z rar tgz deb rpm iso img dmg appimage jar apk",
        }
    }

    /// The kind of a file whose name ends so, in small letters without a dot.
    pub fn of(end: &str) -> Option<Kind> {
        static KNOWN: OnceLock<HashMap<&'static str, Kind>> = OnceLock::new();
        let known = KNOWN.get_or_init(|| {
            let mut m: HashMap<_, _> = mime::endings().filter_map(|(end, mime)| Some((end, Kind::of_type(mime)?))).collect();
            for k in Kind::ALL {
                m.extend(k.ends().split_whitespace().map(|e| (e, k)));
            }
            m
        });
        known.get(end).copied()
    }

    /// The kind of a file of this type.
    pub fn of_type(mime: &str) -> Option<Kind> {
        let (family, sort) = mime.split_once('/')?;
        let icon = mime::generic_icon(mime);
        let one_of = |words: &[&str]| words.iter().any(|w| sort.contains(w));
        Some(match (family, icon) {
            ("font", _) | (_, "font-x-generic" | "emblem-mail") => return None,
            ("image", _) | (_, "image-x-generic") => Kind::Pictures,
            ("video", _) | (_, "video-x-generic") => Kind::Videos,
            ("audio", _) | (_, "audio-x-generic") => Kind::Music,
            (_, "package-x-generic" | "media-optical") => Kind::Archives,
            (_, i) if i.starts_with("x-office-") => Kind::Documents,
            ("text", _) if ["plain", "markdown", "x-log", "org", "x-nfo"].contains(&sort) => Kind::Documents,
            _ if one_of(&["epub", "mobi", "fictionbook", "docbook"]) || sort == "pdf" => Kind::Documents,
            // Written, but by programs or for them: neither read nor programmed.
            _ if one_of(&["subrip", "x-ssa", "x-lrc", "vtt", "microdvd", "sami", "vcard", "calendar", "systemd-unit"]) => return None,
            (_, "text-x-script") | ("text", _) => Kind::Code,
            _ if mime::is_a(mime, "text/plain") || mime::is_a(mime, "application/xml") => Kind::Code,
            _ if mime::is_a(mime, "application/zip") => Kind::Archives,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_endings() {
        for (end, kind) in [("pdf", Kind::Documents), ("kra", Kind::Pictures), ("ts", Kind::Code), ("mkv", Kind::Videos), ("apk", Kind::Archives), ("flac", Kind::Music)] {
            assert_eq!(Kind::of(end), Some(kind), "{end}");
        }
        assert_eq!(Kind::of("nothing-like-it"), None);
    }

    #[test]
    fn types() {
        for (mime, kind) in [("image/x-new", Some(Kind::Pictures)), ("video/new", Some(Kind::Videos)), ("text/x-new-language", Some(Kind::Code)), ("text/plain", Some(Kind::Documents)), ("font/otf", None), ("text/vcard", None)] {
            assert_eq!(Kind::of_type(mime), kind, "{mime}");
        }
    }
}
