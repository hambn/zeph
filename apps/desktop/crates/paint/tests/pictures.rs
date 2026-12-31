//! Pictures as they come: whole, small, in part, turned and broken.

use paint::{Ask, Picture, moving::Moving, png};
use std::io::Cursor;

const PLAIN: &[u8] = include_bytes!("pictures/plain.jpg");
const ROUNDS: &[u8] = include_bytes!("pictures/rounds.jpg");
const TURNED: &[u8] = include_bytes!("pictures/turned.jpg");
const LINES: &[u8] = include_bytes!("pictures/rounds.png");
const LOSSY: &[u8] = include_bytes!("pictures/lossy.webp");
const EXACT: &[u8] = include_bytes!("pictures/exact.webp");
const FILM: &[u8] = include_bytes!("pictures/film.gif");
const FILM_WEBP: &[u8] = include_bytes!("pictures/film.webp");

/// What the pictures show at a place.
fn color(x: f32, y: f32) -> [i32; 3] {
    [(x * 5.0) as i32, (y * 7.0) as i32, if x < 25.0 { 200 } else { 40 }]
}

fn read(d: &[u8], ask: &Ask) -> Picture {
    Picture::read(Cursor::new(d), ask).unwrap()
}

/// `at` says which place of the picture a pixel shows.
fn check(p: &Picture, near: i32, at: impl Fn(f32, f32) -> (f32, f32)) {
    for y in 0..p.h {
        for x in 0..p.w {
            let (sx, sy) = at(x as f32 + 0.5, y as f32 + 0.5);
            // Next to the edge in the middle anything goes.
            if (sx - 25.0).abs() < 5.0 {
                continue;
            }
            let (px, want) = (p.px[y * p.w + x], color(sx - 0.5, sy - 0.5));
            for (i, w) in want.iter().enumerate() {
                let c = (px >> (16 - 8 * i) & 255) as i32;
                assert!((c - w).abs() <= near, "{x},{y}: {c} instead of {w}");
            }
        }
    }
}

#[test]
fn every_way_gives_the_same_picture() {
    for (d, near) in [(PLAIN, 14), (ROUNDS, 10), (LINES, 0), (LOSSY, 14), (EXACT, 0)] {
        let p = read(d, &Ask::ALL);
        assert_eq!((p.w, p.h), (50, 34));
        check(&p, near, |x, y| (x, y));
        let p = read(d, &Ask::fit(25, 25));
        assert_eq!((p.w, p.h), (25, 17));
        check(&p, near + 8, |x, y| (x * 2.0, y * 2.0));
        // The right half, larger than it is.
        let p = read(d, &Ask { w: 100, h: 68, part: Some([0.5, 0.0, 1.0, 1.0]) });
        assert_eq!((p.w, p.h), (100, 68));
        check(&p, near + 8, |x, y| (25.0 + x / 4.0, y / 2.0));
    }
}

/// A square that goes to the right over nothing, four at a step.
#[test]
fn films_go_on_step_by_step() {
    for d in [FILM, FILM_WEBP] {
        assert_eq!(Picture::measure(Cursor::new(d)), Some((24, 10)));
        let mut m = Moving::new(Cursor::new(d)).unwrap();
        for _ in 0..2 {
            for i in 0..4 {
                assert_eq!(m.next(), Some(70));
                for (k, p) in m.now.px.iter().enumerate() {
                    let (x, y) = (k % 24, k / 24);
                    let there = (i * 4..i * 4 + 6).contains(&x) && (2..7).contains(&y);
                    assert_eq!(*p, if there { 0xffff0000 } else { 0 }, "{i}: {x},{y}");
                }
            }
            assert_eq!(m.next(), None);
            m.begin();
        }
        assert_eq!(read(d, &Ask::ALL).px[2 * 24], 0xffff0000);
    }
}

#[test]
fn turned_as_the_camera_says() {
    assert_eq!(Picture::measure(Cursor::new(TURNED)), Some((34, 50)));
    assert_eq!(Picture::measure(Cursor::new(LINES)), Some((50, 34)));
    let p = read(TURNED, &Ask::ALL);
    assert_eq!((p.w, p.h), (34, 50));
    check(&p, 14, |x, y| (y, 34.0 - x));
    let p = read(TURNED, &Ask { w: 34, h: 25, part: Some([0.0, 0.5, 1.0, 1.0]) });
    check(&p, 14, |x, y| (25.0 + y, 34.0 - x));
}

#[test]
fn what_png_writes_it_reads() {
    let px: Vec<u32> = (0..70 * 9).map(|i| if i % 5 == 0 { 0 } else { 0xff00_0000 | i * 7919 }).collect();
    let p = read(&png::encode(70, 9, &px), &Ask::ALL);
    assert_eq!((p.w, p.h), (70, 9));
    assert!(p.px == px);
}

/// Whatever is wrong with a file, it ends, and nothing falls over.
#[test]
fn broken_ones_do_no_harm() {
    let mut n = 0x2545_f491_4f6c_dd1du64;
    let mut any = |most: usize| {
        n ^= n << 13;
        n ^= n >> 7;
        n ^= n << 17;
        (n >> 20) as usize % most
    };
    let bmp =
        [&b"BM"[..], &[0; 8], &54u32.to_le_bytes(), &40u32.to_le_bytes(), &9i32.to_le_bytes(), &5i32.to_le_bytes(), &[1, 0, 24, 0], &[0; 24], &[90; 28 * 5]].concat();
    let svg = br##"<svg viewBox="0 0 9 9"><g fill="#f00"><path d="M1 1h7v7z"/><circle cx="4" cy="4" r="2" stroke="#fff"/></g></svg>"##;
    let rounds = std::env::var("ZEPH_BREAK").ok().and_then(|n| n.parse().ok()).unwrap_or(150);
    for whole in [PLAIN, ROUNDS, TURNED, LINES, LOSSY, EXACT, FILM, FILM_WEBP, &bmp, svg] {
        assert!(Picture::read(Cursor::new(whole), &Ask::fit(9, 9)).is_some());
        for _ in 0..rounds {
            let mut d = whole.to_vec();
            for _ in 0..1 + any(4) {
                let i = any(d.len());
                d[i] = any(256) as u8;
            }
            if any(3) == 0 {
                d.truncate(any(d.len()));
            }
            for ask in [Ask::fit(20, 20), Ask::fit(60, 60), Ask { w: 30, h: 30, part: Some([0.6, 0.2, 0.9, 0.7]) }] {
                let _ = Picture::read(Cursor::new(&d), &ask);
            }
            let _ = Picture::measure(Cursor::new(&d));
            if let Some(mut m) = Moving::new(Cursor::new(&d)) {
                while m.at < 9 && m.next().is_some() {}
            }
        }
    }
}
