//! Translations, from a server that is asked for one text at a time.

use super::{answer, curl, encrypted, fetch, language, unescape};
use crate::json::Json;
use crate::web::encode;

#[derive(Clone, Debug, Default)]
pub struct Translation {
    pub text: String,
    /// Others the service knows of.
    pub others: Vec<(String, String)>,
    /// The language it found the text to be in, when it was left to find out.
    pub from: Option<&'static str>,
}

const UNREAD: &str = "The answer could not be read";
const NOTHING: &str = "No translation found";
/// What MyMemory takes at a time, and in a day from someone without an account.
const MOST: usize = 500;
const DAILY: usize = 5000;

/// `from`: empty to let the service find out.
/// `server`: the address of a LibreTranslate server, to ask that one.
pub fn translate(text: &str, from: &str, to: &str, server: Option<&str>) -> Result<Translation, String> {
    let Some(server) = server else {
        if text.chars().count() > DAILY {
            return Err("MyMemory takes at most 5,000 characters a day".into());
        }
        // One word has several translations. The machine gives one of them.
        // The memory must be told the language, so English is tried for an unknown one.
        let guess = if from.is_empty() { "en" } else { from };
        let short = text.chars().count() <= 40 && guess != to && (guess == from || text.is_ascii());
        return std::thread::scope(|s| {
            let others = short.then(|| s.spawn(|| ask_memory(text, guess, to).unwrap_or_default()));
            let mut t = whole(text, MOST, to, |piece| ask_machine(piece, from, to));
            let mut others = others.and_then(|o| o.join().ok()).unwrap_or_default();
            if from.is_empty() && t.as_ref().map_or(true, |t| t.from != Some(guess)) {
                others.clear();
            }
            match &mut t {
                Ok(t) => t.others = others.into_iter().filter(|o| bare(&o.1) != bare(&t.text)).collect(),
                // Not every language has a machine.
                Err(e) if e == NOTHING && !others.is_empty() => {
                    t = Ok(Translation { text: others.remove(0).1, others, from: None });
                }
                Err(_) => {}
            }
            t
        });
    };
    let server = server.trim().trim_end_matches('/');
    if !server.starts_with("http") {
        return Err("Give the address of your LibreTranslate server in the settings first".into());
    }
    if !encrypted(server) {
        return Err("The address of the server must begin with https, unless it is on this computer".into());
    }
    // In pieces so that the command stays within what Windows allows.
    whole(text, 2000, to, |piece| ask_libre(piece, from, to, server))
}

/// A text of any length, sent in pieces of at most `most` characters.
fn whole(text: &str, most: usize, to: &str, ask: impl Fn(&str) -> Result<Translation, String> + Sync) -> Result<Translation, String> {
    let (pieces, ask) = (pieces(text, most), &ask);
    let mut done = Vec::new();
    for some in pieces.chunks(4) {
        let some: Vec<_> = std::thread::scope(|s| {
            let asked: Vec<_> = some.iter().map(|p| s.spawn(move || ask(p.trim()))).collect();
            asked.into_iter().map(|a| a.join().unwrap_or_else(|_| Err(UNREAD.into()))).collect()
        });
        for t in some {
            done.push(t?);
        }
    }
    if done.len() == 1 {
        return Ok(done.remove(0));
    }
    let mut out = Translation { from: done.first().and_then(|t| t.from), ..Translation::default() };
    for (piece, t) in pieces.iter().zip(&done) {
        out.text += t.text.trim();
        // Chinese has no space after a sentence, and most others need one.
        let gap = &piece[piece.trim_end().len()..];
        out.text += if gap.is_empty() && !["zh-CN", "ja", "th"].contains(&to) { " " } else { gap };
    }
    out.text.truncate(out.text.trim_end().len());
    Ok(out)
}

/// A text cut where it hurts least: after a line, a sentence, a word.
fn pieces(text: &str, most: usize) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    while let Some((end, _)) = rest.char_indices().nth(most) {
        let head = &rest[..end];
        let line = head.rfind('\n').map(|i| i + 1);
        let sentence = head.char_indices().zip(head.chars().skip(1)).filter(|((_, c), next)| matches!(c, '。' | '！' | '？') || (matches!(c, '.' | '!' | '?' | '؟' | '۔' | '।' | '…') && next.is_whitespace())).last().map(|((i, c), _)| i + c.len_utf8());
        let word = head.rfind(char::is_whitespace).filter(|i| *i > 0);
        let cut = line.filter(|i| *i > end / 2).or(sentence.filter(|i| *i > end / 4)).or(line).or(word).unwrap_or(end);
        // The space after it stays with it, to be put back.
        let cut = cut + rest[cut..].len() - rest[cut..].trim_start().len();
        out.push(&rest[..cut]);
        rest = &rest[cut..];
    }
    if !rest.is_empty() {
        out.push(rest);
    }
    out
}

fn mymemory(text: &str, from: &str, to: &str, more: &str) -> Result<Json, String> {
    let from = if from.is_empty() { "Autodetect" } else { from };
    let body = fetch(&format!("https://api.mymemory.translated.net/get?q={}&langpair={}%7C{}{more}", encode(text), encode(from), encode(to)))?;
    Json::read(&body).ok_or(UNREAD.into())
}

/// The machine's translation. Without `onlyprivate`, what anyone ever wrote
/// into the public memory comes before it, however wrong.
fn ask_machine(text: &str, from: &str, to: &str) -> Result<Translation, String> {
    read_machine(&mymemory(text, from, to, "&onlyprivate=1&mt=1")?)
}

fn ask_memory(text: &str, from: &str, to: &str) -> Result<Vec<(String, String)>, String> {
    Ok(read_memory(&mymemory(text, from, to, "")?, text, to))
}

fn read_machine(j: &Json) -> Result<Translation, String> {
    let r = j.get("responseData");
    let t = unescape(r.get("translatedText").str());
    // What went wrong comes in the place of the translation.
    if t.starts_with("MYMEMORY WARNING") || j.get("responseStatus").num() == Some(429.0) {
        return Err("MyMemory's free translations for today are used up".into());
    }
    if t.contains("INVALID TARGET LANGUAGE") || t.contains("INVALID SOURCE LANGUAGE") {
        return Err("MyMemory does not know this language".into());
    }
    if t.trim().is_empty() {
        return Err(NOTHING.into());
    }
    if j.get("responseStatus").num() != Some(200.0) {
        return Err("MyMemory could not translate this".into());
    }
    Ok(Translation { text: t.trim().to_string(), others: Vec::new(), from: found(r.get("detectedLanguage").str()) })
}

/// A language by the code a service calls it.
fn found(code: &str) -> Option<&'static str> {
    match code {
        "zh" | "zh-TW" | "zh-Hans" | "zh-Hant" | "zt" => Some("zh-CN"),
        "nb" => Some("no"),
        l => language(l).map(|l| l.1),
    }
}

/// Letters and digits only, to compare by.
fn bare(t: &str) -> String {
    t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// What the public memory has for exactly this text. Anyone can write to it,
/// so only what is there twice counts, in letters of the right kind.
fn read_memory(j: &Json, asked: &str, to: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String, usize)> = Vec::new();
    for m in j.get("matches").list() {
        let (s, o) = (unescape(m.get("segment").str()), unescape(m.get("translation").str()));
        let key = bare(&o);
        if m.get("created-by").str() == "MT!" || bare(&s) != bare(asked) || key.is_empty() || key == bare(asked) || !written_in(&o, to) {
            continue;
        }
        match found.iter_mut().find(|f| f.0 == key) {
            Some(f) => f.2 += 1,
            None => found.push((key, o.trim().to_string(), 1)),
        }
    }
    found.into_iter().filter(|f| f.2 > 1).map(|f| (String::new(), f.1)).collect()
}

/// Whether most of a text is in the letters this language is written with.
fn written_in(text: &str, to: &str) -> bool {
    let own = |c: char| {
        let c = c as u32;
        match to {
            "ru" | "uk" | "bg" => matches!(c, 0x400..=0x52f),
            "sr" => matches!(c, 0x400..=0x52f) || c < 0x250,
            "fa" | "ar" | "ur" => matches!(c, 0x600..=0x77f | 0xfb50..=0xfdff | 0xfe70..=0xfeff),
            "he" => matches!(c, 0x590..=0x5ff),
            "hi" => matches!(c, 0x900..=0x97f),
            "bn" => matches!(c, 0x980..=0x9ff),
            "th" => matches!(c, 0xe00..=0xe7f),
            "el" => matches!(c, 0x370..=0x3ff | 0x1f00..=0x1fff),
            "ko" => matches!(c, 0x1100..=0x11ff | 0xac00..=0xd7af),
            "ja" => matches!(c, 0x3040..=0x30ff | 0x3400..=0x9fff),
            "zh-CN" => matches!(c, 0x3400..=0x9fff),
            "hy" => matches!(c, 0x530..=0x58f),
            "ka" => matches!(c, 0x10a0..=0x10ff),
            _ if super::LANGUAGES.iter().any(|l| l.1 == to) => c < 0x250 || matches!(c, 0x1e00..=0x1eff),
            _ => true,
        }
    };
    let letters = text.chars().filter(|c| c.is_alphabetic());
    letters.clone().filter(|c| own(*c)).count() * 2 > letters.count()
}

fn ask_libre(text: &str, from: &str, to: &str, server: &str) -> Result<Translation, String> {
    let short = |l: &str| if l == "zh-CN" { "zh".to_string() } else if l.is_empty() { "auto".into() } else { l.to_string() };
    let url = format!("{server}/translate");
    let mut c = curl(&url);
    // As plain ASCII: on Windows curl reads other letters by the old code page.
    c.args(["--data", &format!("q={}&source={}&target={}&format=text&alternatives=3", encode(text), encode(&short(from)), encode(&short(to)))]);
    let body = answer(c, &url, 1_000_000).map_err(|e| match e.as_str() {
        e if e.ends_with("(400)") || e.ends_with("(403)") => "The LibreTranslate server refused. It may ask for a key, or not know this language".into(),
        "No connection to the internet" => "The LibreTranslate server could not be reached".into(),
        _ => e,
    })?;
    read_libre(&String::from_utf8_lossy(&body))
}

fn read_libre(body: &str) -> Result<Translation, String> {
    let j = Json::read(body).ok_or(UNREAD)?;
    let text = j.get("translatedText").str().trim().to_string();
    if text.is_empty() {
        return Err(NOTHING.into());
    }
    let others = j.get("alternatives").list().iter().map(|o| (String::new(), o.str().trim().to_string())).filter(|o| !o.1.is_empty() && bare(&o.1) != bare(&text)).collect();
    let from = found(j.get("detectedLanguage").get("language").str());
    Ok(Translation { text, others, from })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Recorded from the service on 2026-12-28, without the fields nobody reads.
    const HI_MACHINE: &str = r#"{"responseData": {"translatedText": "merhaba", "match": 0.85}, "quotaFinished": false, "responseStatus": 200, "matches": [{"segment": "hi", "translation": "merhaba", "quality": 70, "created-by": "MT!", "match": 0.85}]}"#;
    const HI_MEMORY: &str = r#"{"responseData": {"translatedText": "\u0906\u092a\u0915\u093e \u0905\u091a\u094d\u091b\u093e \u0928\u093e\u092e \u092f\u0939\u093e\u0901 \u0909\u0930\u094d\u0926\u0942 \u092e\u0947\u0902 \u0915\u094b\u0908 \u0905\u0928\u094d\u092f \u092a\u093e\u0920 \u0939\u0948", "match": 1}, "quotaFinished": false, "responseStatus": 200, "matches": [{"segment": "hi", "translation": "\u0906\u092a\u0915\u093e \u0905\u091a\u094d\u091b\u093e \u0928\u093e\u092e \u092f\u0939\u093e\u0901 \u0909\u0930\u094d\u0926\u0942 \u092e\u0947\u0902 \u0915\u094b\u0908 \u0905\u0928\u094d\u092f \u092a\u093e\u0920 \u0939\u0948", "quality": 74, "created-by": "Public Web", "match": 1}, {"segment": "hi", "translation": "hi", "quality": "74", "created-by": "MateCat", "match": 1}, {"segment": "hi", "translation": "hi", "quality": 74, "created-by": "MateCat", "match": 0.99}]}"#;
    const BOOK_MEMORY: &str = r#"{"responseData": {"translatedText": "livre", "match": 0.99}, "quotaFinished": false, "responseStatus": 200, "matches": [{"segment": "book", "translation": "livre", "quality": 74, "created-by": "MateCat", "match": 0.99}, {"segment": "book", "translation": "livre", "quality": "74", "created-by": "MateCat", "match": 0.99}, {"segment": "book", "translation": "livre", "quality": "74", "created-by": "MateCat", "match": 0.99}]}"#;
    const HELLO_MEMORY: &str = r#"{"responseData": {"translatedText": "Ciao Mondo!", "match": 1}, "quotaFinished": false, "responseStatus": 200, "matches": [{"segment": "merhaba", "translation": "Ciao Mondo!", "quality": "74", "created-by": "MateCat", "match": 1}, {"segment": "merhaba", "translation": "Original classroom adaptation based on a newspaper report; not a verbatim extract.", "quality": 74, "created-by": "MateCat", "match": 0.98}, {"segment": "Merhaba ", "translation": "Hello ", "quality": 74, "created-by": "MateCat", "match": 0.98}]}"#;
    const FOUND_OUT: &str = r#"{"responseData":{"translatedText":"happy","match":0.85,"detectedLanguage":"tr"},"responseStatus":200,"matches":[]}"#;
    const LINES: &str = r#"{"responseData":{"translatedText":"G\u00fcnayd\u0131n.\nNas\u0131ls\u0131n\u0131z?\n\nYar\u0131n g\u00f6r\u00fc\u015f\u00fcr\u00fcz.","match":0.85},"responseStatus":200,"matches":[]}"#;
    const MARKS: &str = r#"{"responseData":{"translatedText":"Les <b>\u00ab&nbsp;meilleurs&nbsp;\u00bb</b> Tom&nbsp;&&nbsp;Jerry \u00e0 -50&nbsp;% + plus encore","match":0.85},"responseStatus":200,"matches":[]}"#;
    const NO_SUCH: &str = r#"{"responseData":{"translatedText":"'XX' IS AN INVALID TARGET LANGUAGE . EXAMPLE: LANGPAIR=EN|IT"},"responseStatus":"403","matches":[]}"#;
    const NONE: &str = r#"{"responseData":{"translatedText":null,"match":null},"quotaFinished":false,"responseStatus":200,"matches":[]}"#;

    fn machine(body: &str) -> Result<Translation, String> {
        read_machine(&Json::read(body).unwrap())
    }

    fn memory(body: &str, asked: &str, to: &str) -> Vec<String> {
        read_memory(&Json::read(body).unwrap(), asked, to).into_iter().map(|o| o.1).collect()
    }

    #[test]
    fn reads_the_machine() {
        assert_eq!(machine(HI_MACHINE).unwrap().text, "merhaba");
        let t = machine(FOUND_OUT).unwrap();
        assert_eq!((t.text.as_str(), t.from), ("happy", Some("tr")));
        assert_eq!(machine(LINES).unwrap().text, "Günaydın.\nNasılsınız?\n\nYarın görüşürüz.");
        assert_eq!(machine(MARKS).unwrap().text, "Les <b>« meilleurs »</b> Tom & Jerry à -50 % + plus encore");
        assert_eq!(machine(NO_SUCH).unwrap_err(), "MyMemory does not know this language");
        assert_eq!(machine(NONE).unwrap_err(), NOTHING);
        // Not recorded: what its users report for the end of the day's share.
        assert!(machine(r#"{"responseData":{"translatedText":"MYMEMORY WARNING: YOU USED ALL AVAILABLE FREE TRANSLATIONS FOR TODAY."},"responseStatus":"429"}"#).unwrap_err().contains("used up"));
    }

    #[test]
    fn doubts_the_memory() {
        // A sentence in Hindi for Turkish, and the question itself.
        assert!(memory(HI_MEMORY, "hi", "tr").is_empty());
        // "Ciao Mondo!", once.
        assert!(memory(HELLO_MEMORY, "merhaba", "en").is_empty());
        assert_eq!(memory(BOOK_MEMORY, "book", "fr"), ["livre"]);
        assert!(memory(BOOK_MEMORY, "notebook", "fr").is_empty());
        assert!(written_in("Teşekkürler", "tr") && written_in("Việt", "vi") && !written_in("आपका", "tr") && !written_in("Apka nam", "hi"));
    }

    #[test]
    fn cuts_long_texts() {
        let t = "One two three. Four five six.\n\nSeven eight nine ten eleven.";
        for most in [1, 7, 16, 20, 40, 500] {
            let p = pieces(t, most);
            assert_eq!(p.concat(), t);
            assert!(p.iter().all(|p| p.trim().chars().count() <= most));
        }
        assert_eq!(pieces(t, 20), ["One two three. ", "Four five six.\n\n", "Seven eight nine ", "ten eleven."]);
        // By characters, not bytes, and never through one.
        assert_eq!(pieces("سلام خوبی", 9).len(), 1);
        assert_eq!(pieces("今天天气很好。我们去公园。", 8), ["今天天气很好。", "我们去公园。"]);
        let same = |p: &str| Ok(Translation { text: p.into(), ..Translation::default() });
        assert_eq!(whole(t, 20, "de", same).unwrap().text, t);
        assert_eq!(whole("今天天气很好。我们去公园。", 8, "en", same).unwrap().text, "今天天气很好。 我们去公园。");
        assert!(whole(t, 20, "de", |p| if p.starts_with("Seven") { Err("no".into()) } else { same(p) }).is_err());
    }

    #[test]
    fn reads_libretranslate() {
        // The form its documentation gives.
        let t = read_libre(r#"{"alternatives":["salut","Bonjour."],"detectedLanguage":{"confidence":90.0,"language":"en"},"translatedText":"Bonjour"}"#).unwrap();
        assert_eq!((t.text.as_str(), t.from, t.others.len()), ("Bonjour", Some("en"), 1));
        assert!(translate("hello", "en", "de", Some("")).is_err() && translate("hello", "en", "de", Some("http://example.com")).is_err());
    }
}
