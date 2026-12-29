//! Languages: their names, and which one a text is in.

use crate::os;
use std::sync::OnceLock;

/// Languages, with the code the service knows them by.
#[rustfmt::skip]
pub const LANGUAGES: &[(&str, &str)] = &[
    ("English","en"),("Spanish","es"),("French","fr"),("German","de"),("Italian","it"),("Portuguese","pt"),("Dutch","nl"),("Swedish","sv"),("Norwegian","no"),("Danish","da"),("Finnish","fi"),
    ("Polish","pl"),("Czech","cs"),("Slovak","sk"),("Hungarian","hu"),("Romanian","ro"),("Bulgarian","bg"),("Greek","el"),("Turkish","tr"),("Russian","ru"),("Ukrainian","uk"),("Serbian","sr"),("Croatian","hr"),
    ("Persian","fa"),("Arabic","ar"),("Hebrew","he"),("Hindi","hi"),("Urdu","ur"),("Bengali","bn"),("Japanese","ja"),("Korean","ko"),("Chinese","zh-CN"),("Vietnamese","vi"),("Thai","th"),("Indonesian","id"),("Malay","ms"),
    ("Swahili","sw"),("Latin","la"),("Catalan","ca"),("Estonian","et"),("Latvian","lv"),("Lithuanian","lt"),("Slovenian","sl"),("Icelandic","is"),("Irish","ga"),("Welsh","cy"),("Armenian","hy"),("Georgian","ka"),("Kurdish","ku"),
];

/// Everyday words, which give a language away.
#[rustfmt::skip]
const COMMON: &[(&str, &str)] = &[
    ("en", "the and is are was you your i he she it we they this that what how where when who why with for not have has do does can will would my me of to in on at from hello good morning thanks please yes hi hey thank night evening bye sorry an be am there no see need want love"),
    ("de", "der die das und ist sind ich du er sie es wir ihr nicht ein eine einen mit für auf wie was wo wer warum geht dir mir haben hat kann guten gute tag morgen danke bitte ja nein auch von zu heute sehr nacht abend liebe alles keine kein bis"),
    ("fr", "le la les un une des et est sont je tu il elle nous vous ils ne pas que qui quoi où comment pourquoi avec pour dans sur mon ma mes bonjour merci oui non bien très ça c'est du au ce cette suis nuit bonsoir salut plaît demain j'ai je t'aime"),
    ("es", "el la los las un una y es son yo tú él ella nosotros no que qué cómo dónde cuándo por para con en mi tu su hola gracias buenos buenas días sí está estás estoy muy bien del al pero buenas noches tardes favor hasta mañana quiero adiós"),
    ("it", "il lo la gli le un una e è sono io tu lui lei noi non che chi come dove quando perché con per di da ciao grazie buongiorno sì molto bene questo questa mio stai sto della buona notte ho ti favore sera"),
    ("pt", "o a os as um uma e é são eu você ele ela nós não que quem como onde quando porque com para em meu minha olá obrigado obrigada bom dia sim muito bem está estou isso do da boa noite tarde tudo bem você"),
    ("nl", "de het een en is zijn ik jij je hij zij wij niet wat hoe waar wie waarom met voor op mijn goede goed dag dank bedankt ja nee ook van naar gaat vandaag heel dit dat goedenavond geen"),
    ("sv", "och är jag du han hon vi inte en ett den det som vad hur var när varför med för på min hej tack god morgon ja nej också från till mycket mår idag"),
    ("da", "og er jeg du han hun vi ikke en et den det som hvad hvordan hvor hvornår hvorfor med for på min hej tak god morgen ja nej også fra til meget idag af"),
    ("no", "og er jeg du han hun vi ikke en et den det som hva hvordan hvor når hvorfor med for på min hei takk god morgen ja nei også fra til veldig dag av"),
    ("fi", "ja on ei se minä sinä hän me että mitä miten missä kuka miksi kun mutta kiitos hyvää huomenta päivää kyllä olen olet hei moi"),
    ("pl", "i jest są nie to ja ty on ona my w na z do co jak gdzie kto dlaczego się dzień dobry dziękuję proszę tak bardzo mój cześć jestem dobranoc gdzie"),
    ("cs", "a je jsou není to já ty on ona my v na s do co jak kde kdo proč se dobrý den děkuji prosím ano velmi můj ahoj jsem dobrou noc"),
    ("tr", "ve bir bu ne ben sen o biz değil mi nasıl nerede kim neden için ile merhaba teşekkürler teşekkür günaydın iyi evet hayır çok nasılsın benim var yok gece geceler gündüz lütfen hoşça seni sana bana şu nerede tamam istiyorum"),
    ("ro", "și este sunt nu eu tu el ea noi un o ce cum unde cine când pentru cu în la bună ziua mulțumesc da foarte noapte"),
    ("hu", "és egy a az nem én te mi hogy hol ki miért jó reggelt napot köszönöm igen nagyon van vagyok szia hogyan"),
    ("id", "dan yang ini itu saya kamu dia kami tidak apa bagaimana di mana siapa untuk dengan selamat pagi terima kasih ya sangat baik malam siang sore"),
    ("vi", "và là tôi bạn không có của cho với xin chào cảm ơn gì như thế nào ở đâu rất"),
    ("fa", "سلام خوب خوبه من تو شما ما از را به در با این آن است هست شب روز صبح بخیر ممنون لطفا خداحافظ خدا حافظ دوست دارم بله نه چه کجا"),
    ("ar", "مرحبا شكرا من في على إلى عن هذا هذه أنا أنت هو هي لا نعم كيف حالك أين متى صباح مساء الخير السلام عليكم تصبح خير جدا ما هل"),
    ("ru", "и в не на я что он она это как где кто почему с по мы вы ты да нет привет спасибо пожалуйста доброе утро хорошо мне"),
    ("uk", "і в не на я що він вона це як де хто чому з ми ви ти так ні привіт дякую ласка добре мені"),
    ("bg", "и в не на аз че той тя това как къде кой защо с по ние вие ти да е са съм се здравей благодаря моля добър ден утро добре"),
    ("sr", "и у не на ја да он она то како где ко зашто са ми ви ти је су сам здраво хвала молим добар дан јутро добро вам"),
];

/// Letters that hardly another language has.
#[rustfmt::skip]
const LETTERS: &[(&str, &str)] = &[
    ("de", "ß"), ("es", "ñ¿¡"), ("pt", "ã"), ("tr", "ğıİ"), ("pl", "łżźśŁŻŹŚ"), ("cs", "řěůŘĚŮ"), ("sk", "ľĺŕĽ"), ("hu", "őűŐŰ"), ("ro", "țșȚȘ"), ("is", "ðþÐÞ"), ("lv", "ģķļņĢĶĻŅ"), ("lt", "ėįųĖĮŲ"), ("vi", "ơưƠƯạảấầẩậắằặẹẻẽếềểệỉịọỏốồổộớờởợụủứừửữựỳỷỹ"),
    ("ur", "ٹڈڑںےہھ"), ("fa", "پچژگکی"), ("ar", "ةىأإيك"), ("ru", "ыэёЫЭЁ"), ("uk", "іїєґІЇЄҐ"), ("sr", "ђјљњћџЂЈЉЊЋЏ"), ("bg", "ъЪ"),
];

/// The other languages that have a code of two letters, from the system's list.
/// Too many to offer, but there for whoever names one.
fn more_languages() -> &'static [(String, String)] {
    static MORE: OnceLock<Vec<(String, String)>> = OnceLock::new();
    MORE.get_or_init(|| os::languages::all().into_iter().filter(|l| !LANGUAGES.iter().any(|k| k.0 == l.0 || k.1 == l.1)).collect())
}

/// A language by its name, code, or the beginning of its name.
pub fn language(q: &str) -> Option<(&'static str, &'static str)> {
    let q = q.trim().to_lowercase();
    let q = if q == "farsi" { "persian" } else { &q };
    let known = LANGUAGES.iter().find(|l| l.0.eq_ignore_ascii_case(q) || l.1.eq_ignore_ascii_case(q)).or_else(|| LANGUAGES.iter().find(|l| q.len() > 2 && l.0.to_lowercase().starts_with(q)));
    known.copied().or_else(|| more_languages().iter().find(|l| l.0.eq_ignore_ascii_case(q)).map(|l| (l.0.as_str(), l.1.as_str())))
}

/// The name of the language with this code.
pub fn language_name(code: &str) -> &'static str {
    let known = LANGUAGES.iter().find(|l| l.1 == code).map(|l| l.0);
    known.or_else(|| more_languages().iter().find(|l| l.1 == code).map(|l| l.0.as_str())).unwrap_or("")
}

/// By everyday words and by letters, where one language stands out.
fn by_words(text: &str) -> Option<&'static str> {
    // A Turkish İ becomes two characters in lower case.
    let low = text.to_lowercase().replace('\u{307}', "").replace('’', "'");
    let words: Vec<&str> = low.split(|c: char| !c.is_alphabetic() && c != '\'').filter(|w| !w.is_empty()).collect();
    let (mut best, mut most, mut alone) = (None, 0, true);
    for (_, code) in LANGUAGES {
        let list = COMMON.iter().find(|l| l.0 == *code).map_or("", |l| l.1);
        let known = words.iter().filter(|w| list.split(' ').any(|k| k == **w)).count();
        let own = LETTERS.iter().find(|l| l.0 == *code).is_some_and(|l| text.contains(|c| l.1.contains(c)));
        // Urdu has the letters of Persian too, and is known by its own.
        let n = known + if own { if *code == "ur" { 4 } else { 2 } } else { 0 };
        if n > most {
            (best, most, alone) = (Some(*code), n, true);
        } else if n == most {
            alone = false;
        }
    }
    // One known word in a long text says little.
    best.filter(|_| alone && most * 6 >= words.len())
}

/// The language a text is most likely in, from its letters and words. None
/// when it could as well be another.
pub fn guess(text: &str) -> Option<&'static str> {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let count = |a: char, b: char| text.chars().filter(|c| (a..=b).contains(c)).count();
    let has = |a: char, b: char| count(a, b) * 3 > letters;
    let kana = count('\u{3040}', '\u{30ff}');
    Some(match () {
        _ if letters == 0 => return None,
        // Japanese can be mostly Chinese characters.
        _ if kana > 0 && (kana + count('\u{4e00}', '\u{9fff}')) * 3 > letters => "ja",
        _ if has('\u{ac00}', '\u{d7af}') => "ko",
        _ if has('\u{4e00}', '\u{9fff}') => "zh-CN",
        _ if has('\u{0600}', '\u{06ff}') => by_words(text).unwrap_or("ar"),
        _ if has('\u{0590}', '\u{05ff}') => "he",
        _ if has('\u{0400}', '\u{04ff}') => by_words(text).unwrap_or("ru"),
        _ if has('\u{0370}', '\u{03ff}') => "el",
        _ if has('\u{0900}', '\u{097f}') => "hi",
        _ if has('\u{0980}', '\u{09ff}') => "bn",
        _ if has('\u{0e00}', '\u{0e7f}') => "th",
        _ if has('\u{0530}', '\u{058f}') => "hy",
        _ if has('\u{10a0}', '\u{10ff}') => "ka",
        _ => return by_words(text),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn knows_languages() {
        for (t, l) in [("guten tag, wie geht es dir", "de"), ("how are you today", "en"), ("hello", "en"), ("comment allez-vous, mon ami", "fr"), ("hola, cómo estás", "es"), ("ciao come stai", "it"), ("hoe gaat het met jou", "nl"), ("سلام چطوری", "fa"), ("سلام دنیا چطوری", "fa"), ("teşekkürler çok iyi", "tr"), ("dzień dobry", "pl"), ("привет", "ru")] {
            assert_eq!(guess(t), Some(l), "{t}");
        }
        for (t, l) in [("hi", "en"), ("سلام", "fa"), ("خداحافظ", "fa"), ("مرحبا", "ar"), ("آپ کیسے ہیں؟", "ur"), ("Де знаходиться вокзал?", "uk"), ("Къде е гарата?", "bg"), ("Где је станица?", "sr"), ("東京大学は有名です", "ja"), ("火车站在哪里？", "zh-CN"), ("lütfen", "tr"), ("İyi geceler", "tr"), ("գիրք", "hy")] {
            assert_eq!(guess(t), Some(l), "{t}");
        }
        // The service finds out what these are.
        assert!(["Zxqv", "kedi", "no", "12"].iter().all(|t| guess(t).is_none()));
    }
}
