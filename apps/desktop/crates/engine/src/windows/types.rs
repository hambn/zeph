//! File types, from the registry.

use crate::apps::App;
use crate::kinds::Kind;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::OnceLock;
use sys::call;
use sys::windows::registry::{self, Root};
use sys::windows::{Com, com, slashes, text, wide};

/// Those that matter here, and that the registry has no word for or calls
/// something else than everyone.
const TYPES: &[(&str, &str)] = &[
    ("application/pdf", "pdf"),
    ("text/plain", "txt ini cfg conf nfo inf"),
    ("text/x-log", "log"),
    ("text/markdown", "md"),
    ("text/csv", "csv"),
    ("text/x-tex", "tex"),
    ("text/html", "html htm"),
    ("text/javascript", "js mjs"),
    ("application/json", "json"),
    ("application/toml", "toml"),
    ("application/yaml", "yaml yml"),
    ("application/xml", "xml"),
    ("application/sql", "sql"),
    ("application/x-shellscript", "sh zsh fish"),
    ("text/x-script", "ps1 psm1 bat cmd vbs"),
    ("application/zip", "zip"),
    ("application/gzip", "gz tgz"),
    ("application/x-tar", "tar"),
    ("application/x-7z-compressed", "7z"),
    ("application/vnd.rar", "rar"),
    ("application/epub+zip", "epub"),
    ("application/vnd.microsoft.portable-executable", "exe dll scr"),
    ("application/x-ms-shortcut", "lnk"),
    ("image/jpeg", "jpg jpeg"),
    ("image/png", "png"),
    ("image/svg+xml", "svg svgz"),
];

/// Endings with their types.
pub fn globs() -> &'static HashMap<String, String> {
    static GLOBS: OnceLock<HashMap<String, String>> = OnceLock::new();
    GLOBS.get_or_init(|| {
        let mut m = HashMap::new();
        for k in registry::keys(Root::Classes, "") {
            let Some(end) = k.strip_prefix('.').map(str::to_lowercase) else { continue };
            let sort = registry::string(Root::Classes, &k, "Content Type").filter(|t| t.contains('/')).map(|t| t.to_lowercase());
            let sort = sort.or_else(|| {
                let family = registry::string(Root::Classes, &k, "PerceivedType")?.to_lowercase();
                ["image", "audio", "video", "text"].contains(&family.as_str()).then(|| format!("{family}/x-{end}"))
            });
            if let Some(sort) = sort {
                m.insert(end, sort);
            }
        }
        for k in Kind::ALL {
            let family = match k {
                Kind::Pictures => "image",
                Kind::Videos => "video",
                Kind::Music => "audio",
                Kind::Code => "text",
                _ => "application",
            };
            for end in k.ends().split_whitespace() {
                let right = m.get(end).is_some_and(|t| family == "application" || t.starts_with(family));
                if !right {
                    m.insert(end.into(), format!("{family}/x-{end}"));
                }
            }
        }
        for (sort, ends) in TYPES {
            m.extend(ends.split(' ').map(|e| (e.to_string(), sort.to_string())));
        }
        m
    })
}

/// The kind of thing a type is, in the words of icon themes.
pub fn generic_icon(mime: &str) -> &'static str {
    let one_of = |words: &[&str]| words.iter().any(|w| mime.contains(w));
    if one_of(&["zip", "compressed", "rar", "x-tar", "x-cab", "archive"]) {
        "package-x-generic"
    } else if one_of(&["wordprocessing", "msword", "spreadsheet", "ms-excel", "presentation", "ms-powerpoint", "opendocument"]) {
        "x-office-document"
    } else if one_of(&["font"]) {
        "font-x-generic"
    } else {
        ""
    }
}

/// Whether one type is a special case of another, as JSON is of plain text.
pub fn is_a(mime: &str, of: &str) -> bool {
    let sort = mime.rsplit('/').next().unwrap_or("");
    mime == of
        || match of {
            "text/plain" => mime.starts_with("text/") || ["json", "script", "yaml", "toml", "sql", "xml"].iter().any(|w| sort.contains(w)) && !sort.contains("openxml"),
            "application/xml" => sort.ends_with("xml"),
            _ => false,
        }
}

/// Icon names to try for a file, best first.
pub fn icons_of(path: &str) -> Vec<String> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let end = name.rsplit_once('.').map(|e| e.1.to_lowercase()).filter(|e| !e.is_empty() && e.len() < 20);
    let mut v = Vec::new();
    // These show a picture of their own.
    if end.as_deref().is_some_and(|e| ["exe", "lnk", "ico", "url", "msc"].contains(&e)) && path.contains('/') {
        v.push(format!("of:{path}"));
    }
    v.extend(end.map(|e| format!(".{e}")));
    v.push(".-".into());
    v
}

#[repr(C)]
struct FileInfo {
    icon: isize,
    index: i32,
    attributes: u32,
    name: [u16; 260],
    kind: [u16; 80],
}

#[link(name = "shell32", kind = "raw-dylib")]
unsafe extern "system" {
    fn SHGetFileInfoW(path: *const u16, attributes: u32, out: *mut FileInfo, len: u32, what: u32) -> usize;
    fn SHAssocEnumHandlers(end: *const u16, filter: i32, out: *mut *mut c_void) -> i32;
}

#[link(name = "shlwapi", kind = "raw-dylib")]
unsafe extern "system" {
    fn AssocQueryStringW(flags: u32, what: i32, of: *const u16, extra: *const u16, out: *mut u16, len: *mut u32) -> i32;
}

/// "PNG File", "Microsoft Edge PDF Document".
pub fn describe(_: &str, name: &str) -> String {
    com::begin();
    let mut i = FileInfo { icon: 0, index: 0, attributes: 0, name: [0; 260], kind: [0; 80] };
    let name = wide(name.rsplit('/').next().unwrap_or(name));
    unsafe { SHGetFileInfoW(name.as_ptr(), 0x80, &mut i, size_of::<FileInfo>() as u32, 0x410) };
    Some(text(&i.kind)).filter(|k| !k.is_empty()).unwrap_or_else(|| "File".into())
}

/// The program set to open names that end so, or such links: its id, and its path.
pub fn default(end: &str) -> Vec<String> {
    // ASSOCSTR_APPID and ASSOCSTR_EXECUTABLE.
    [21, 2]
        .into_iter()
        .filter_map(|what| {
            let mut out = [0u16; 1024];
            let mut n = out.len() as u32;
            (unsafe { AssocQueryStringW(0, what, wide(end).as_ptr(), wide("open").as_ptr(), out.as_mut_ptr(), &mut n) } == 0).then(|| text(&out))
        })
        .collect()
}

/// The one that opens this file when nothing else is asked for. That is left
/// to the shell, which also knows what is not among the applications.
pub fn opener<'a>(_: &'a [App], _: &str, _: bool) -> Option<&'a App> {
    None
}

/// Applications that open this file, the default one first.
pub fn openers<'a>(apps: &'a [App], path: &str, dir: bool) -> Vec<&'a App> {
    if dir {
        return apps.iter().filter(|a| a.id == "Microsoft.Windows.Explorer").collect();
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    let Some((_, end)) = name.rsplit_once('.') else { return Vec::new() };
    let end = format!(".{end}");
    com::begin();
    let mut names = default(&end);
    if let Some(list) = Com::out(|p| unsafe { SHAssocEnumHandlers(wide(&end).as_ptr(), 1, p) }) {
        while let Some(h) = Com::out(|p| if call!(list, 3, 1 => u32, p => *mut *mut c_void, null_mut() => *mut u32) == 0 { 0 } else { -1 }) {
            names.extend(com::text_out(|p| call!(h, 3, p => *mut *mut u16)));
        }
    }
    let mut out: Vec<&App> = Vec::new();
    for n in names {
        let n = slashes(&n).to_lowercase();
        let file = n.rsplit('/').next().unwrap_or("");
        let is = |a: &&App| slashes(&a.id).to_lowercase() == n || crate::dirs::text(&a.file).to_lowercase() == n;
        // Some are listed only by what starts them.
        let near = |a: &&App| !file.is_empty() && file.ends_with(".exe") && a.wm_class.to_lowercase() == file;
        if let Some(a) = apps.iter().find(is).or_else(|| apps.iter().find(near)) {
            if !out.contains(&a) {
                out.push(a);
            }
        }
    }
    out
}
