//! Small films made with x264, and what FFmpeg says their pictures are.

use film::{Movie, Pic, poster};
use paint::Ask;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;

/// They are in here, as these tests also run on computers without the code.
const PLAIN: (&str, &[u8]) = ("plain.mp4", include_bytes!("films/plain.mp4"));
const PACKED: (&str, &[u8]) = ("packed.mkv", include_bytes!("films/packed.mkv"));
const PIECES: (&str, &[u8]) = ("pieces.mp4", include_bytes!("films/pieces.mp4"));

/// A film in a file, for as long as this is there.
struct Film(String);

impl Film {
    fn new((name, data): (&str, &[u8])) -> Film {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let to = std::env::temp_dir().join(format!("zeph-film-{}-{}-{name}", std::process::id(), COUNT.fetch_add(1, Relaxed)));
        std::fs::write(&to, data).unwrap();
        Film(to.to_str().unwrap().into())
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Adds what is seen of a picture to a sum.
fn sum(h: u64, p: &Pic, (w, high): (usize, usize), mono: bool) -> u64 {
    let part = |h: u64, px: &[u8], wide: usize, w: usize, high: usize| {
        px.chunks(wide).take(high).flat_map(|r| &r[..w]).fold(h, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
    };
    let h = part(h, &p.y, p.w * 16, w, high);
    if mono { h } else { p.c.iter().fold(h, |h, c| part(h, c, p.w * 8, w / 2, high / 2)) }
}

const START: u64 = 0xcbf2_9ce4_8422_2325;

fn same(film: (&str, &[u8]), size: (usize, usize), mono: bool, wanted: u64) {
    let (name, f) = (film.0, Film::new(film));
    let mut m = Movie::open(&f.0).unwrap();
    let (mut all, mut each) = (START, Vec::new());
    while let Some((p, at)) = m.next(false) {
        all = sum(all, &p, size, mono);
        each.push((at, sum(START, &p, size, mono)));
    }
    assert_eq!(each.len(), 16);
    assert_eq!(all, wanted, "{name}");
    assert!(each.is_sorted_by(|a, b| a.0 < b.0));
    assert!((m.length() - 1.6).abs() < 0.11, "{}", m.length());
    // Every place in it is found again.
    for (at, h) in each.iter().rev() {
        m.seek(*at, Duration::MAX);
        let (p, t) = m.next(false).unwrap();
        assert_eq!((t, sum(START, &p, size, mono)), (*at, *h), "{name} at {at}");
    }
    // Past its end there is still the last one.
    m.seek(100.0, Duration::MAX);
    assert_eq!(m.next(false).unwrap().0.w * 16, 96);
    assert!(m.next(false).is_none());
    // Those that are left out are not missed by others.
    m.seek(0.0, Duration::MAX);
    let mut n = 0;
    while let Some((p, t)) = m.next(true) {
        let one = each.iter().find(|e| e.0 == t).unwrap();
        assert_eq!(sum(START, &p, size, mono), one.1);
        n += 1;
    }
    assert!((4..16).contains(&n), "{n}");
}

#[test]
fn simple_coding_and_several_slices() {
    same(PLAIN, (96, 80), false, 0x059f_fabe_9ccf_ee52);
}

#[test]
fn arithmetic_coding_and_own_scales() {
    same(PACKED, (96, 80), false, 0x4acc_3559_6c34_68da);
}

#[test]
fn grey_in_pieces() {
    same(PIECES, (90, 70), true, 0x8623_255c_0fbd_f8d4);
}

#[test]
fn turned_and_with_long_pixels() {
    let f = Film::new(PIECES);
    let mut m = Movie::open(&f.0).unwrap();
    // 90 x 70 with pixels of 4 : 3, standing.
    assert_eq!(m.size(), Some((70.0, 120.0)));
    let (p, _) = m.next(false).unwrap();
    let all = m.draw(&p, &Ask::ALL).unwrap();
    assert_eq!((all.w, all.h), (70, 120));
    let part = m.draw(&p, &Ask { w: 35, h: 60, part: Some([0.5, 0.5, 1.0, 1.0]) }).unwrap();
    for (x, y) in [(3, 3), (30, 50), (17, 8)] {
        let (a, b) = (all.px[(y + 60) * 70 + x + 35] & 255, part.px[y * 35 + x] & 255);
        assert!(a.abs_diff(b) <= 1, "{a} {b}");
    }
}

#[test]
fn a_poster_fits() {
    let p = poster(&Film::new(PLAIN).0, 48, 48).unwrap();
    assert_eq!((p.w, p.h), (48, 40));
    assert!(p.px.iter().all(|p| p >> 24 == 255));
}

#[test]
fn what_is_cut_off_or_changed_does_no_harm() {
    let mut seed = 7u32;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % n
    };
    for (name, good) in [PLAIN, PACKED, PIECES] {
        for i in 0..60 {
            let mut b = good.to_vec();
            if i % 5 == 0 {
                b.truncate(next(good.len()));
            }
            for _ in 0..i % 7 {
                let at = next(b.len().max(1));
                if let Some(b) = b.get_mut(at) {
                    *b = next(256) as u8;
                }
            }
            let f = Film::new((name, &b));
            if let Some(mut m) = Movie::open(&f.0) {
                while m.next(false).is_some() {}
            }
        }
    }
}
