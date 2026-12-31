use super::text;
use super::words::*;

fn stream(s: &str) -> String {
    format!("<</Length {}>> stream\n{s}\nendstream", s.len())
}

fn file(objects: &[(u32, String)]) -> Vec<u8> {
    let mut t = String::from("%PDF-1.7\n");
    for (id, o) in objects {
        t += &format!("{id} 0 obj\n{o}\nendobj\n");
    }
    (t + "trailer <</Root 1 0 R>>\n%%EOF").into_bytes()
}

fn page(content: &str) -> Vec<(u32, String)> {
    vec![
        (1, "<</Type/Catalog/Pages 2 0 R>>".into()),
        (2, "<</Kids[3 0 R]/Count 1/Resources<</Font<</F1 5 0 R/F2 6 0 R>>/XObject<</X 9 0 R>>>>>>".into()),
        (3, "<</Type/Page/Parent 2 0 R/Contents[4 0 R]>>".into()),
        (4, stream(content)),
        (5, "<</Type/Font/Subtype/Type1/FirstChar 0/Widths 8 0 R/Encoding<</Differences[1/fi/eacute/uni0416/f_f]>>>>".into()),
        (6, "<</Subtype/Type0/DescendantFonts[<</DW 500/W[1[600 600]5 7 300]>>]/ToUnicode 7 0 R>>".into()),
        (7, stream("2 beginbfchar <0001> <0048> <0002> <00690021> endbfchar 1 beginbfrange <0005> <0007> <0061> endbfrange")),
        (8, format!("[{}]", "500 ".repeat(256))),
        (9, "<</Subtype/Form/Length 24>> stream\nBT /F1 10 Tf (inner) Tj ET\nendstream".into()),
    ]
}

fn said(content: &str) -> String {
    text(&file(&page(content)), 10_000, &|| false).unwrap()
}

#[test]
fn words_and_lines_are_seen_from_where_letters_go() {
    assert_eq!(said("BT /F1 10 Tf 50 700 Td (Hello) Tj 0 -12 Td (wor) Tj 15 0 Td (ld) Tj 20 0 Td (again) Tj ET"), "Hello\nworld again\n");
    assert_eq!(said("BT /F1 10 Tf [(Ke) 20 (rn) -300 (ed)] TJ T* 12 TL (a\\(b\\)\\101) ' ET"), "Kern ed\na(b)A\n");
    assert_eq!(said("q 2 0 0 2 0 0 cm BT /F1 1 Tf 10 0 0 10 5 5 Tm (big) Tj ET Q BT /F1 20 Tf 40 10 Td (ger) Tj ET /X Do"), "bigger\ninner\n");
    assert_eq!(said("BT /F1 10 Tf (\\001n caf\\002 \\003 \\004) Tj ET"), "fin café Ж ff\n");
    assert_eq!(said("BT /F2 10 Tf <00010002000500060007> Tj ET BI /W 1 ID (((( EI BT /F1 9 Tf 0 -30 Td (on) Tj ET"), "Hi!abc\non\n");
}

#[test]
fn lines_from_right_to_left_are_turned() {
    // Each with a place, as the letters may come in any order.
    let line = |v: &[(f32, &str)]| {
        let (mut line, mut spots, mut out) = (String::new(), Vec::new(), String::new());
        for (x, t) in v {
            for (i, c) in t.chars().enumerate() {
                let at = line.len();
                line.push(c);
                spots.push(Spot { from: x + i as f32 * 5.0, to: x + i as f32 * 5.0 + 5.0, high: 10.0, at, end: line.len() });
            }
        }
        turned(&line, &mut spots, &mut out);
        out
    };
    assert_eq!(line(&[(0.0, "مالس")]), "سلام");
    assert_eq!(line(&[(50.0, "نم"), (30.0, "هب"), (0.0, "1405")]), "من به 1405");
    assert_eq!(line(&[(0.0, "ات Open Source 2.5 زا")]), "از Open Source 2.5 تا");
    assert_eq!(line(&[(0.0, "ات 12 34 (زا)")]), "(از) 34 12 تا");
    let mut s = String::new();
    "ﺳﻼم ﭘﮋﮔﯽﻙ ﻱ".chars().for_each(|c| put(c, &mut s));
    assert_eq!(s, "سلام پژگیک ی");
    assert_eq!([0xfe80u32, 0xfe8e, 0xfeb6, 0xfef2, 0xfef4].map(|c| alone(char::from_u32(c).unwrap()).unwrap()), ['ء', 'ا', 'ش', 'ي', 'ي']);
}

#[test]
fn packed_ones_are_read_too() {
    let z = |s: &str| sys::inflate::deflate(s.as_bytes());
    let inner = ["<</Type/Catalog/Pages 2 0 R>>", "<</Kids[3 0 R]>>", "<</Contents 4 0 R/Resources<</Font<</F 11 0 R>>>>>>", "<</Subtype/TrueType>>"];
    let (mut head, mut body) = (String::new(), String::new());
    for (id, o) in [1, 2, 3, 11].iter().zip(inner) {
        head += &format!("{id} {} ", body.len());
        body += o;
        body.push(' ');
    }
    let mut b = b"%PDF-1.5\n".to_vec();
    for (id, more, data) in [(4, String::new(), z("BT /F 9 Tf (packed words) Tj ET")), (10, format!("/Type/ObjStm/N 4/First {}", head.len()), z(&(head.clone() + &body)))]
    {
        b.extend(format!("{id} 0 obj <</Filter/FlateDecode{more}/Length {}>>stream\r\n", data.len()).bytes());
        b.extend(data);
        b.extend(b"\nendstream endobj\n");
    }
    b.extend(b"12 0 obj <</Type/XRef/Root 1 0 R>> endobj");
    assert_eq!(text(&b, 1000, &|| false).as_deref(), Some("packed words\n"));
    b.extend(b" trailer <</Encrypt 9 0 R>>");
    assert_eq!(text(&b, 1000, &|| false), None);
}

#[test]
fn broken_ones_do_no_harm() {
    let whole = file(&page("BT /F1 10 Tf 50 700 Td (Hello) Tj [(a) -900 (b)] TJ /X Do ET BI ID x EI"));
    let mut n = 3u32;
    let mut next = |most: usize| {
        n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (n >> 8) as usize % most
    };
    for i in 0..3000 {
        let mut b = whole.clone();
        for _ in 0..1 + i % 6 {
            let at = next(b.len());
            b[at] = b"<>[]()/0 9R%\xff"[next(13)];
        }
        text(&b, 10_000, &|| false);
        text(&whole[..i % whole.len()], 10_000, &|| false);
    }
    text(&[b"%PDF-1 1 0 obj".to_vec(), b"[<<".repeat(50_000)].concat(), 1000, &|| false);
    // One that goes round in circles.
    let round = file(&[(1, "<</Pages 2 0 R>>".into()), (2, "<</Kids[2 0 R 2 0 R]>>".into()), (3, "3 0 R".into())]);
    assert_eq!(text(&round, 1000, &|| false).as_deref(), Some(""));
}

/// `ZEPH_PDF=a.pdf:b.pdf`: what is read of these, next to each as `.zeph`.
#[test]
#[ignore]
fn read_these() {
    for (i, p) in std::env::var("ZEPH_PDF").unwrap().split(':').enumerate() {
        let b = std::fs::read(p).unwrap();
        let t = std::time::Instant::now();
        let s = text(&b, 1 << 20, &|| false);
        println!("{i}: {} KB in {:?}: {:?} letters", b.len() / 1024, t.elapsed(), s.as_ref().map(String::len));
        std::fs::write(format!("{}/{i}.zeph", std::env::var("ZEPH_OUT").unwrap()), s.unwrap_or_default()).unwrap();
    }
}
