use super::super::text::tests::zip;
use super::*;

pub fn of(b: &[u8]) -> Tags {
    let mut t = Tags::default();
    let _ = look(&mut Src::of(b.to_vec()), &mut t);
    t
}

fn is(t: &Tags, all: &[(Tag, &str)]) {
    for (tag, text) in all {
        assert!(t.0.iter().any(|x| x.0 == *tag && x.1 == *text), "{tag:?} {text:?} in {t:?}");
    }
}

/// Whatever is cut off or broken, it comes to an end.
fn withstands(name: &str, b: &[u8]) {
    for n in 0..b.len().min(1500) {
        of(&b[..n]);
    }
    let mut seed = 7u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize
    };
    for _ in 0..4000 {
        let mut c = b.to_vec();
        for _ in 0..1 + next() % 3 {
            let i = next() % c.len();
            c[i] = [0, 0xff, 0x7f, 0x80, 1, next() as u8][next() % 6];
        }
        let t = of(&c);
        assert!(t.0.len() <= MOST, "{name}");
    }
}

// ---- making files ----------------------------------------------------------

fn frame(name: &[u8], b: &[u8]) -> Vec<u8> {
    [name, &(b.len() as u32).to_be_bytes(), &[0, 0], b].concat()
}

/// ID3 of the third version, with nothing after it.
pub fn mp3(artist: &str, title: &str, album: &str) -> Vec<u8> {
    let text = |t: &str| [&[1, 0xff, 0xfe][..], &t.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>()].concat();
    id3(3, &[frame(b"TPE1", &text(artist)), frame(b"TIT2", &text(title)), frame(b"TALB", &text(album)), frame(b"TYER", b"\x001995"), frame(b"TCON", b"\0(17)")].concat())
}

fn id3(version: u8, b: &[u8]) -> Vec<u8> {
    let n = b.len() as u32;
    let len = [n >> 21 & 127, n >> 14 & 127, n >> 7 & 127, n & 127].map(|c| c as u8);
    [b"ID3", &[version, 0, 0][..], &len, b].concat()
}

fn comments(all: &[&str]) -> Vec<u8> {
    let one = |t: &str| [&(t.len() as u32).to_le_bytes()[..], t.as_bytes()].concat();
    [one("by hand"), (all.len() as u32).to_le_bytes().to_vec(), all.iter().flat_map(|t| one(t)).collect()].concat()
}

pub fn flac(all: &[&str]) -> Vec<u8> {
    let c = comments(all);
    [&b"fLaC\0\0\0\x22"[..], &[0; 34], &(0x8400_0000 | c.len() as u32).to_be_bytes(), &c].concat()
}

/// A table of texts, and one behind it.
fn tiff_of(first: &[(u16, &[u8])], second: &[(u16, &[u8])]) -> Vec<u8> {
    let mut out = b"MM\0*\0\0\0\x08".to_vec();
    let table = |out: &mut Vec<u8>, all: &[(u16, &[u8])], next: bool| {
        let count = all.len() + next as usize;
        let mut data = out.len() + 2 + count * 12 + 4;
        out.extend((count as u16).to_be_bytes());
        let mut after: Vec<u8> = Vec::new();
        for (id, b) in all {
            out.extend(id.to_be_bytes());
            out.extend([0, 2]);
            out.extend((b.len() as u32).to_be_bytes());
            if b.len() <= 4 {
                out.extend(b.iter().copied().chain([0; 4]).take(4));
            } else {
                out.extend((data as u32).to_be_bytes());
                data += b.len();
                after.extend_from_slice(b);
            }
        }
        if next {
            out.extend([0x87, 0x69, 0, 4, 0, 0, 0, 1]);
            out.extend((data as u32).to_be_bytes());
        }
        out.extend([0; 4]);
        out.extend(after);
    };
    table(&mut out, first, !second.is_empty());
    if !second.is_empty() {
        table(&mut out, second, false);
    }
    out
}

pub fn photo(make: &str, model: &str, taken: &str) -> Vec<u8> {
    let e = tiff_of(&[(0x10f, make.as_bytes()), (0x110, model.as_bytes()), (0x132, b"2024:01:01 00:00:00\0")], &[(0x9003, taken.as_bytes()), (0xa434, b"RF 50mm F1.8\0")]);
    jpeg(&[(0xe1, [b"Exif\0\0", &e[..]].concat())])
}

fn jpeg(parts: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut out = b"\xff\xd8".to_vec();
    for (sort, b) in parts {
        out.extend([0xff, *sort]);
        out.extend((b.len() as u16 + 2).to_be_bytes());
        out.extend(b);
    }
    out.extend(b"\xff\xda\0\0");
    out
}

fn atom(name: &[u8; 4], b: &[u8]) -> Vec<u8> {
    [&(b.len() as u32 + 8).to_be_bytes()[..], name, b].concat()
}

fn film_of(inner: &[Vec<u8>]) -> Vec<u8> {
    [atom(b"ftyp", b"isom\0\0\0\0"), atom(b"moov", &inner.concat())].concat()
}

fn ebml(name: u32, b: &[u8]) -> Vec<u8> {
    let name = name.to_be_bytes();
    let from = name.iter().position(|c| *c != 0).unwrap();
    [&name[from..], &(b.len() as u32 | 0x1000_0000).to_be_bytes(), b].concat()
}

/// With a table of the old kind.
pub fn paper(title: &[u8], author: &str) -> Vec<u8> {
    let mut b = b"%PDF-1.4\n".to_vec();
    let mut places = vec![];
    for (i, o) in [b"<< /Type /Catalog >>".to_vec(), [b"<< /Title (", title, b") /Author 3 0 R /Producer (LaTeX) >>"].concat(), format!("({author})").into_bytes()].into_iter().enumerate() {
        places.push(b.len());
        b.extend(format!("{} 0 obj\n", i + 1).bytes());
        b.extend(o);
        b.extend(b"\nendobj\n");
    }
    let at = b.len();
    b.extend(b"xref\n0 4\n0000000000 65535 f \n");
    places.iter().for_each(|p| b.extend(format!("{p:010} 00000 n \n").bytes()));
    b.extend(format!("trailer\n<< /Size 4 /Root 1 0 R /Info 2 0 R >>\nstartxref\n{at}\n%%EOF\n").bytes());
    b
}

// ---- reading them ------------------------------------------------------------

#[test]
fn music_says_who_plays_it() {
    let b = mp3("Björk", "Jóga", "Homogenic");
    is(&of(&b), &[(Tag::Artist, "Björk"), (Tag::Title, "Jóga"), (Tag::Album, "Homogenic"), (Tag::Year, "1995"), (Tag::Genre, "Rock")]);
    assert_eq!(of(&b).lines(), ("Björk · Jóga · Homogenic · 1995".into(), "Rock".into()));
    withstands("mp3", &b);

    // Lengths as the fourth version writes them, several artists in one, a
    // note with its language, and a picture that is passed over.
    let long = "x".repeat(150);
    let seven = |n: usize| [0, 0, (n >> 7) as u8, (n & 127) as u8];
    let four = |name: &[u8], b: &[u8]| [name, &seven(b.len()), &[0, 0], b].concat();
    let b = id3(4, &[four(b"APIC", &[7; 9000]), four(b"TIT2", format!("\x03{long}").as_bytes()), four(b"TPE1", b"\x03One\0Two"), four(b"COMM", b"\x03eng\0for the road")].concat());
    is(&of(&b), &[(Tag::Title, &long), (Tag::Artist, "One"), (Tag::Artist, "Two"), (Tag::Note, "for the road")]);
    withstands("mp3 4", &b);
    // And as programs write them that never read about it.
    let wrong = id3(4, &[frame(b"TIT2", format!("\x03{long}").as_bytes()), frame(b"TPE1", b"\x03One")].concat());
    is(&of(&wrong), &[(Tag::Title, &long), (Tag::Artist, "One")]);
    // The second version, and the first at the end.
    let two = |name: &[u8], b: &[u8]| [name, &[0, 0, b.len() as u8], b].concat();
    is(&of(&id3(2, &[two(b"TP1", b"\0Somebody"), two(b"TT2", b"\0Song")].concat())), &[(Tag::Artist, "Somebody"), (Tag::Title, "Song")]);
    let mut one = vec![0xff, 0xfb, 0x90, 0];
    one.extend([0; 400]);
    one.extend(b"TAG");
    for (t, n) in [("Old song", 30), ("Old band", 30), ("Old album", 30), ("1987", 4), ("", 30)] {
        one.extend(t.bytes().chain([0; 30]).take(n));
    }
    one.push(8);
    is(&of(&one), &[(Tag::Title, "Old song"), (Tag::Artist, "Old band"), (Tag::Album, "Old album"), (Tag::Year, "1987"), (Tag::Genre, "Jazz")]);

    let b = flac(&["ARTIST=Nina Simone", "title=Sinnerman", "DATE=1965-10-01", "ALBUM=Pastel Blues", "ENCODER=x"]);
    assert_eq!(of(&b).lines().0, "Nina Simone · Sinnerman · Pastel Blues · 1965");
    withstands("flac", &b);

    // Over two pages.
    let c = [b"\x03vorbis", &comments(&["ARTIST=Somebody", &format!("COMMENT={}", "a word ".repeat(90)), "TITLE=Last"])[..]].concat();
    let page = |table: &[u8], b: &[u8]| [b"OggS", &[0; 22][..], &[table.len() as u8], table, b].concat();
    let b = [page(&[4], b"\x01vor"), page(&[255], &c[..255]), page(&[255, (c.len() - 510) as u8], &c[255..])].concat();
    is(&of(&b), &[(Tag::Artist, "Somebody"), (Tag::Title, "Last")]);
    withstands("ogg", &b);

    let part = |name: &[u8], b: &[u8]| [name, &(b.len() as u32).to_le_bytes(), b, &vec![0; b.len() % 2]].concat();
    let b = [b"RIFF\0\0\0\0WAVE", &part(b"fmt ", &[0; 16])[..], &part(b"LIST", &[b"INFO", &part(b"IART", b"Somebody\0")[..], &part(b"INAM", b"A sound")].concat())].concat();
    is(&of(&b), &[(Tag::Artist, "Somebody"), (Tag::Title, "A sound")]);
    withstands("wav", &b);

    let w = |t: &str| t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let n = |b: &[u8]| (b.len() as u16).to_le_bytes();
    let (title, artist, name, album) = (w("Song"), w("Band"), w("WM/AlbumTitle"), w("Record"));
    let about = [&n(&title)[..], &n(&artist), &[0; 6], &title, &artist].concat();
    let words = [&[1, 0][..], &n(&name), &name, &[0, 0], &n(&album), &album].concat();
    let object = |id: [u8; 4], b: &[u8]| [&id[..], &[0; 12], &(b.len() as u64 + 24).to_le_bytes(), b].concat();
    let b = [&[0x30, 0x26, 0xb2, 0x75, 0x8e, 0x66, 0xcf, 0x11][..], &[0; 16], &2u32.to_le_bytes(), &[1, 2], &object([0x33, 0x26, 0xb2, 0x75], &about), &object([0x40, 0xa4, 0xd0, 0xd2], &words)].concat();
    is(&of(&b), &[(Tag::Title, "Song"), (Tag::Artist, "Band"), (Tag::Album, "Record")]);
    withstands("wma", &b);
}

#[test]
fn photos_say_when_and_with_what() {
    let b = photo("Canon\0", "Canon EOS R6\0", "2023:07:14 18:03:11\0");
    assert_eq!(of(&b).lines(), ("14 July 2023 · Canon EOS R6".into(), "RF 50mm F1.8 · 2023-07-14".into()));
    withstands("jpeg", &b);
    is(&of(&photo("Apple\0", "iPhone 15 Pro\0", "2024:12:01 00:00:00\0")), &[(Tag::Camera, "Apple iPhone 15 Pro"), (Tag::Taken, "1 December 2024")]);
    // A clock that was never set.
    assert_eq!(of(&photo("X\0", "Y1\0", "0000:00:00 00:00:00\0")).get(Tag::Taken), None);

    let x = br#"http://ns.adobe.com/xap/1.0/ <x:xmpmeta><rdf:Description photoshop:City="Porto" xmp:Rating="5"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">Boats &amp; bridge</rdf:li></rdf:Alt></dc:title><dc:subject><rdf:Bag><rdf:li>river</rdf:li><rdf:li>evening</rdf:li></rdf:Bag></dc:subject><Iptc4xmpExt:PersonInImage><rdf:Bag><rdf:li>Ada</rdf:li></rdf:Bag></Iptc4xmpExt:PersonInImage></rdf:Description></x:xmpmeta>"#;
    let mut x = x.to_vec();
    x[28] = 0;
    let i = |id: u8, t: &str| [&[0x1c, 2, id, 0, t.len() as u8], t.as_bytes()].concat();
    let i = [i(80, "Grace"), i(25, "boat")].concat();
    let p = [b"Photoshop 3.0\x008BIM\x04\x04\0\0", &(i.len() as u32).to_be_bytes()[..], &i].concat();
    let b = jpeg(&[(0xe1, x), (0xed, p)]);
    is(&of(&b), &[(Tag::Title, "Boats & bridge"), (Tag::Place, "Porto"), (Tag::Keywords, "river, evening"), (Tag::People, "Ada"), (Tag::Author, "Grace"), (Tag::Keywords, "boat")]);
    withstands("jpeg with words", &b);

    let part = |name: &[u8], b: &[u8]| [&(b.len() as u32).to_be_bytes(), name, b, &[0; 4]].concat();
    let b = [&b"\x89PNG\r\n\x1a\n"[..], &part(b"IHDR", &[0; 13]), &part(b"tEXt", b"Author\0Me"), &part(b"iTXt", "Title\0\0\0\0\0Größe".as_bytes()), &part(b"IDAT", &[0; 50]), &part(b"eXIf", &tiff_of(&[(0x110, b"Pixel 8\0")], &[])), &part(b"IEND", b"")].concat();
    is(&of(&b), &[(Tag::Author, "Me"), (Tag::Title, "Größe"), (Tag::Camera, "Pixel 8")]);
    withstands("png", &b);

    let part = |name: &[u8], b: &[u8]| [name, &(b.len() as u32).to_le_bytes(), b, &vec![0; b.len() % 2]].concat();
    let b = [b"RIFF\0\0\0\0WEBP", &part(b"VP8X", &[0; 10])[..], &part(b"EXIF", &tiff_of(&[(0x110, b"Pixel 8\0")], &[]))].concat();
    is(&of(&b), &[(Tag::Camera, "Pixel 8")]);
    withstands("webp", &b);
    is(&of(&tiff_of(&[(0x10f, b"NIKON CORPORATION\0"), (0x110, b"NIKON Z 6\0")], &[])), &[(Tag::Camera, "NIKON Z 6")]);
}

#[test]
fn films_say_what_they_are() {
    let data = |b: &[u8]| atom(b"data", &[&[0, 0, 0, 1, 0, 0, 0, 0], b].concat());
    let hdlr = || atom(b"hdlr", &[0; 25]);
    let list = atom(b"ilst", &[atom(b"\xa9nam", &data(b"Holiday")), atom(b"\xa9ART", &data(b"Us")), atom(b"covr", &data(&[9; 40]))].concat());
    let day = |year, month, day| ((Date { year, month, day }.days() + 24107) * 86400) as u32;
    let head = atom(b"mvhd", &[&[0; 4][..], &day(2022, 8, 3).to_be_bytes(), &[0; 90]].concat());
    let b = film_of(&[head.clone(), atom(b"udta", &atom(b"meta", &[&[0; 4][..], &hdlr(), &list].concat()))]);
    assert_eq!(of(&b).lines().0, "Us · Holiday · 3 August 2022");
    withstands("mp4", &b);

    // As Apple's telephones write it: names in one list, values in the other.
    let names: Vec<u8> = ["make", "model", "creationdate"].iter().flat_map(|n| atom(b"mdta", format!("com.apple.quicktime.{n}").as_bytes())).collect();
    let values: Vec<u8> = [&b"Apple"[..], b"iPhone 15", b"2022-08-04T01:10:00+0200"].iter().enumerate().flat_map(|(i, v)| atom(&(i as u32 + 1).to_be_bytes(), &data(v))).collect();
    let b = film_of(&[head, atom(b"meta", &[hdlr(), atom(b"keys", &[&[0, 0, 0, 0, 0, 0, 0, 3][..], &names].concat()), atom(b"ilst", &values)].concat())]);
    assert_eq!(of(&b).lines().0, "4 August 2022 · Apple iPhone 15");
    withstands("mov", &b);

    // A photo in the same boxes. Its place is counted from the beginning.
    let e = [&[0, 0, 0, 6][..], b"Exif\0\0", &tiff_of(&[(0x110, b"Galaxy S24\0")], &[(0x9003, b"2024:05:06 07:08:09\0")])].concat();
    let make = |at: u32| {
        let info = atom(b"iinf", &[&[0, 0, 0, 0, 0, 1][..], &atom(b"infe", b"\x02\0\0\0\0\x07\0\0Exif\0")].concat());
        let place = atom(b"iloc", &[&[1, 0, 0, 0, 0x44, 0, 0, 1, 0, 7, 0, 0, 0, 0, 0, 1][..], &at.to_be_bytes(), &(e.len() as u32).to_be_bytes()].concat());
        [atom(b"ftyp", b"heic\0\0\0\0"), atom(b"meta", &[&[0; 4][..], &hdlr(), &info, &place].concat()), atom(b"mdat", &e)].concat()
    };
    let b = make((make(0).len() - e.len()) as u32);
    assert_eq!(of(&b).lines().0, "6 May 2024 · Galaxy S24");
    withstands("heic", &b);

    let tag = |k: &str, v: &str| ebml(0x7373, &ebml(0x67c8, &[ebml(0x45a3, k.as_bytes()), ebml(0x4487, v.as_bytes())].concat()));
    let tags = ebml(0x1254_c367, &[tag("ARTIST", "Somebody"), tag("DATE_RELEASED", "1999")].concat());
    let about = ebml(0x1549_a966, &ebml(0x7ba9, b"The film"));
    let film = ebml(0x1f43_b675, &[0; 3000]);
    let seek = |at: usize| ebml(0x114d_9b74, &ebml(0x4dbb, &[ebml(0x53ab, &0x1254_c367u32.to_be_bytes()), ebml(0x53ac, &(at as u32).to_be_bytes())].concat()));
    let at = [seek(0), about.clone(), film.clone()].concat().len();
    let b = [ebml(0x1a45_dfa3, b"\x42\x86\x81\x01"), ebml(0x1853_8067, &[seek(at), about, film, tags].concat())].concat();
    is(&of(&b), &[(Tag::Title, "The film"), (Tag::Artist, "Somebody"), (Tag::Year, "1999")]);
    withstands("mkv", &b);
}

#[test]
fn documents_say_who_wrote_them() {
    let b = paper(b"On \\(small\\) things", "Ada Lovelace");
    is(&of(&b), &[(Tag::Title, "On (small) things"), (Tag::Author, "Ada Lovelace")]);
    withstands("pdf", &b);
    is(&of(&paper(b"\xfe\xff\0G\0r\0\xf6\0\xdf\0e", "x y")), &[(Tag::Title, "Größe")]);
    // Its table is gone.
    is(&of(&b[..b.len() - 60]), &[(Tag::Title, "On (small) things"), (Tag::Author, "Ada Lovelace")]);
    let locked = String::from_utf8(b).unwrap().replace("/Size 4", "/Encrypt 1 0 R");
    assert_eq!(of(locked.as_bytes()), Tags::default());

    let of_zip = |all: &[(&str, &str)]| {
        let b = zip(all);
        let dir = std::env::temp_dir().join(format!("zeph-tags-{}-{}", std::process::id(), b.len()));
        std::fs::write(&dir, &b).unwrap();
        let t = read(&mut File::open(&dir).unwrap(), b.len() as u64);
        std::fs::remove_file(&dir).unwrap();
        t
    };
    let t = of_zip(&[("word/document.xml", "<w:t>text</w:t>"), ("docProps/core.xml", "<cp:coreProperties><dc:title>Plan &amp; costs</dc:title><dc:creator>Grace</dc:creator><cp:lastModifiedBy>Ada</cp:lastModifiedBy><cp:keywords>money, time</cp:keywords></cp:coreProperties>")]);
    is(&t, &[(Tag::Title, "Plan & costs"), (Tag::Author, "Grace"), (Tag::Author, "Ada"), (Tag::Keywords, "money, time")]);
    let t = of_zip(&[("OEBPS/book.opf", r#"<package><metadata><dc:title id="t">A book</dc:title><dc:creator opf:role="aut">Somebody</dc:creator><meta name="calibre:series" content="All of them"/></metadata></package>"#)]);
    is(&t, &[(Tag::Title, "A book"), (Tag::Author, "Somebody"), (Tag::Album, "All of them")]);

    // Word before 2007: a header, a table of pieces, a list of files, and the
    // small file in pieces of 512 bytes, as if it were a large one.
    let mut b = vec![0; 512 * 5];
    let mut put = |at: usize, v: &[u8]| b[at..at + v.len()].copy_from_slice(v);
    put(0, b"\xd0\xcf\x11\xe0");
    put(30, &[9, 0, 6, 0]);
    put(48, &1u32.to_le_bytes());
    put(56, &100u32.to_le_bytes());
    put(76, &0u32.to_le_bytes());
    for (i, n) in [0xffff_fffdu32, 0xffff_fffe, 3, 0xffff_fffe].iter().enumerate() {
        put(512 + i * 4, &n.to_le_bytes());
    }
    let name: Vec<u8> = "\u{5}SummaryInformation".encode_utf16().flat_map(u16::to_le_bytes).collect();
    put(1024 + 128, &name);
    put(1024 + 128 + 116, &[2, 0, 0, 0, 0, 3, 0, 0]);
    put(1536 + 44, &48u32.to_le_bytes());
    put(1536 + 48, &[200, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 24, 0, 0, 0, 4, 0, 0, 0, 60, 0, 0, 0]);
    put(1536 + 48 + 24, &[0x1e, 0, 0, 0, 7, 0, 0, 0]);
    put(1536 + 48 + 32, b"Letter\0");
    put(1536 + 48 + 60, &[0x1e, 0, 0, 0, 4, 0, 0, 0]);
    put(1536 + 48 + 68, b"Ada\0");
    is(&of(&b), &[(Tag::Title, "Letter"), (Tag::Author, "Ada")]);
    withstands("doc", &b);
}

#[test]
fn what_says_nothing_is_left_out() {
    let mut t = Tags::default();
    for x in ["", "  ", "Untitled", "Unknown Artist", "\u{fffd}\u{fffd}x", "--"] {
        t.add(Tag::Title, x);
    }
    assert!(!t.any());
    t.add(Tag::Title, " A \n\t song\0 ");
    t.add(Tag::Album, "a song");
    assert_eq!(t.0, [(Tag::Title, "A song".to_string())]);
    t.add(Tag::Note, &"word ".repeat(500));
    assert!(t.get(Tag::Note).unwrap().len() <= LONGEST);
    for b in [&b""[..], b"\0", b"hello", &[0xff; 300]] {
        assert_eq!(of(b), Tags::default());
    }
}

/// What the files say that are named in `FILES`, one in a line.
#[test]
#[ignore]
fn show() {
    for p in std::env::var("FILES").unwrap().lines() {
        let mut f = File::open(p).unwrap();
        let len = f.metadata().unwrap().len();
        let now = std::time::Instant::now();
        let t = read(&mut f, len);
        println!("{} {:?} {:?}", p.rsplit('/').next().unwrap(), now.elapsed(), t.0);
    }
}
