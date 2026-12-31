use super::super::find::Want;
use super::super::index::Tells;
use super::super::inside::inside_in;
use super::super::keeper::keep;
use super::super::scene::Scene;
use super::super::text::tests::zip;
use super::*;
use std::sync::atomic::AtomicU64;

/// As if each picture showed what is written in it.
fn follow(s: &Scene, version: u64) -> usize {
    s.list();
    let mut n = 0;
    let mut read = |p: &str, _: &dyn Fn() -> bool| {
        n += 1;
        Some(std::fs::read_to_string(p).unwrap())
    };
    keep(&s.base, &s.walk(), &mut Eyes { version, read: &mut read }, true, &|| false).unwrap();
    n
}

fn found(s: &Scene, q: &str, want: Want, brief: bool) -> Vec<(String, String)> {
    let ask = Ask { text: q, want: &want, limit: 20, brief, used: &[], turn: &AtomicU64::new(1), mine: 1 };
    inside_in(&s.base, &ask, |_| {}).into_iter().map(|h| (h.item.path[s.home.len() + 1..].to_string(), h.line)).collect()
}

#[test]
fn text_in_pictures_is_found() {
    let s = Scene::new("seen", Tells::Time);
    s.put("shots/bill.png", b"Invoice No. 1O01\nTotal amount due\n  42,50 EUR ");
    s.put("shots/sign.JPG", "Осторожно\nДвeри закрываются".as_bytes());
    s.put("shots/menu.webp", "北京烤鸭 88元\nمی خواهم كتاب".as_bytes());
    s.put("shots/loose.png", b"amount\nof things that are due");
    s.put("shots/none.png", b"");
    s.put("notes/bill.txt", b"the total amount due was paid");
    assert_eq!(follow(&s, 7), 5);
    let find = |q: &str| found(&s, q, Want::default(), false);
    let names = |q: &str| find(q).into_iter().map(|h| h.0).collect::<Vec<_>>();
    assert_eq!(find("invoice"), [("shots/bill.png".into(), "Invoice No. 1O01".to_string())]);
    // The very words before those that are here and there.
    let all = names("total amount due");
    assert!(all.len() == 2 && all.contains(&"shots/bill.png".into()) && all.contains(&"notes/bill.txt".into()), "{all:?}");
    assert_eq!(names("amount due").last().unwrap(), "shots/loose.png");
    assert_eq!(names("\"amount due\"").len(), 2);
    // What only looks the same is the same.
    assert_eq!(names("1001"), ["shots/bill.png"]);
    assert_eq!(find("двери")[0].1, "Двeри закрываются");
    assert_eq!(names("烤鸭"), ["shots/menu.webp"]);
    assert_eq!(names("میخواهم"), ["shots/menu.webp"]);
    assert_eq!(names("می\u{200c}خواهم کتاب"), ["shots/menu.webp"]);
    assert_eq!(names("42,50"), ["shots/bill.png"]);
    // A letter may be wrong in a long word, but not in quotes, nor in passing.
    assert_eq!(names("invoise"), ["shots/bill.png"]);
    assert_eq!(names("закрывеются"), ["shots/sign.JPG"]);
    assert!(names("\"invoise\"").is_empty() && names("invuise").is_empty() && names("bull").is_empty());
    assert!(found(&s, "invoise", Want::default(), true).is_empty());
    // Narrowed down.
    let ends = Want { ends: vec!["jpg".into()], ..Default::default() };
    assert!(found(&s, "invoice", ends.clone(), false).is_empty() && found(&s, "двери", ends, false).len() == 1);
    assert!(found(&s, "invoice", Want { under: Some(s.at("notes")), ..Default::default() }, false).is_empty());
    std::fs::remove_file(s.at("shots/bill.png")).unwrap();
    assert!(names("invoice").is_empty(), "one that is gone is not shown");
}

#[test]
fn read_once_and_again_with_other_networks() {
    let s = Scene::new("seen-again", Tells::Time);
    s.put("a/1.png", b"one two three");
    s.put("a/2.mp4", b"");
    s.put("b/3.pdf", b"four five");
    s.file("b/plain.txt");
    assert_eq!((follow(&s, 7), follow(&s, 7)), (3, 0));
    s.put("a/4.png", b"six");
    assert_eq!((follow(&s, 7), follow(&s, 8), follow(&s, 8)), (1, 4, 0));
}

#[test]
fn ends_in_the_middle_of_a_file() {
    let s = Scene::new("seen-stop", Tells::Time);
    s.put("a/1.png", b"one two three");
    s.list();
    let stop = std::cell::Cell::new(false);
    let mut read = |_: &str, _: &dyn Fn() -> bool| {
        stop.set(true);
        None
    };
    keep(&s.base, &s.walk(), &mut Eyes { version: 7, read: &mut read }, true, &|| stop.get()).unwrap();
    assert_eq!(follow(&s, 7), 1, "it is not taken for one without text");
    assert_eq!(found(&s, "two three", Want::default(), false).len(), 1);
}

#[test]
fn text_is_kept_as_far_as_it_fits() {
    let mut out = Vec::new();
    put_text(&mut out, "a.png", " one\u{0}\n\n\ttwo \r\n");
    assert_eq!(out, b"a.png\0one \x01two");
    out.clear();
    put_text(&mut out, "a.png", " \n\n");
    assert!(out.is_empty());
    put_text(&mut out, "a.png", &"many words\n".repeat(20_000));
    assert!(out.len() > MOST - 100 && out.len() <= MOST + 1 && out.ends_with(b"words"));
}

#[test]
fn pictures_are_taken_out_of_documents() {
    let s = Scene::new("seen-in", Tells::Time);
    s.put("a.docx", &zip(&[("word/document.xml", "<w:p>x</w:p>"), ("word/media/image10.png", "ten"), ("word/media/image2.PNG", "two"), ("word/media/x.emf", "no")]));
    let mut got = Vec::new();
    pictures_in(&s.at("a.docx"), &mut |d| {
        got.push(String::from_utf8(d).unwrap());
        true
    });
    assert_eq!(got, ["two", "ten"]);
    assert_eq!((Sight::of("/x/a.DOCX"), Sight::of("/x/a.b/c.Png"), Sight::of("/x/a.mkv"), Sight::of("/x/a.pdf")), (Sight::Inside, Sight::Picture, Sight::Film, Sight::Pages));
}

/// How long a search takes among very many pictures.
#[test]
#[ignore]
fn measure() {
    let s = Scene::new("many", Tells::Time);
    let word = |n: usize| ["window", "file", "settings", "network", "invoice", "total", "update", "folder", "menu", "account", "please", "open"][n * 7 % 12];
    for i in 0..20_000 {
        let text: String = (0..160).map(|w| format!("{}{}", word(i * 31 + w * w), if w % 8 == 7 { "\n" } else { " " })).collect();
        s.put(&format!("p{}/{i}.png", i % 100), format!("{text}number {i}").as_bytes());
    }
    let from = std::time::Instant::now();
    follow(&s, 7);
    eprintln!("made in {:.2?}: {:?} kB", from.elapsed(), std::fs::read_dir(&s.base).unwrap().flatten().map(|f| (f.file_name(), f.metadata().unwrap().len() / 1000)).collect::<Vec<_>>());
    for q in ["i", "invoice", "number 14817", "settings network", "nothing like it", "netwark"] {
        let mut best = (std::time::Duration::MAX, 0);
        for _ in 0..5 {
            let from = std::time::Instant::now();
            let n = found(&s, q, Want::default(), false).len();
            best = best.min((from.elapsed(), n));
        }
        eprintln!("{q}: {best:.2?}");
    }
}
