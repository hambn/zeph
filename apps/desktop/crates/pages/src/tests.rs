use super::*;
use func::Func;
use std::cell::Cell;

fn stream(about: &str, s: &str) -> String {
    format!("<<{about}/Length {}>> stream\n{s}\nendstream", s.len())
}

/// A page of 100 by 100, and more objects from 5 on.
fn file(content: &str, with: &str, more: &[String]) -> Vec<u8> {
    let mut t = String::from("%PDF-1.7\n");
    let first = [
        "<</Type/Catalog/Pages 2 0 R>>".into(),
        "<</Kids[3 0 R]/Count 1>>".into(),
        format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Contents 4 0 R/Resources<<{with}>>>>"),
        stream("", content),
    ];
    for (i, o) in first.iter().chain(more).enumerate() {
        t += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    (t + "trailer <</Root 1 0 R>>\n%%EOF").into_bytes()
}

const ALL: Ask = Ask { w: 100, h: 100, part: None };

fn drawn(b: &[u8]) -> Picture {
    Doc::open(b, &|| false).unwrap().draw(0, &ALL, &|| false).unwrap()
}

/// The pixel at a point of the page, from below.
fn at(p: &Picture, x: usize, y: usize) -> u32 {
    p.px[(99 - y) * p.w + x] & 0xff_ffff
}

#[test]
fn what_is_painted_is_seen() {
    let p = drawn(&file("1 0 0 rg 10 10 30 30 re f q 60 60 20 20 re W n 0 0 1 rg 0 0 100 100 re f Q", "", &[]));
    assert_eq!([at(&p, 20, 20), at(&p, 70, 70), at(&p, 50, 50)], [0xff0000, 0x0000ff, 0xffffff]);
}

#[test]
fn a_form_in_itself_comes_to_an_end() {
    let form = stream("/Subtype/Form/BBox[0 0 100 100]/Resources<</XObject<</X 5 0 R>>>>", "/X Do /X Do /X Do 0 1 0 rg 0 0 50 50 re f");
    assert_eq!(at(&drawn(&file("/X Do", "/XObject<</X 5 0 R>>", &[form])), 20, 20), 0x00ff00);
}

#[test]
fn a_page_ends_when_it_is_no_longer_wanted() {
    let b = file(&"0 0 100 100 re f ".repeat(100_000), "", &[]);
    let (d, asked) = (Doc::open(&b, &|| false).unwrap(), Cell::new(0));
    let over = || {
        asked.set(asked.get() + 1);
        asked.get() > 10
    };
    assert!(d.draw(0, &ALL, &over).is_none());
    assert!(asked.get() < 100);
}

#[test]
fn a_picture_too_large_is_left_out() {
    let picture = stream("/Subtype/Image/Width 60000/Height 60000/BitsPerComponent 8/ColorSpace/DeviceRGB", "abc");
    let p = drawn(&file("100 0 0 100 0 0 cm /X Do 1 0 0 rg 0 0 1 1 re f", "/XObject<</X 5 0 R>>", &[picture]));
    assert_eq!(at(&p, 50, 0), 0xff0000);
    assert!(room::Room::of(room::MOST).is_some());
}

#[test]
fn functions_made_of_functions_come_to_an_end() {
    let list = |id: u32| format!("{id} 0 R ").repeat(100);
    let parts = |id| format!("<</FunctionType 3/Domain[0 1]/Bounds[{}]/Encode[{}]/Functions[{}]>>", "0 ".repeat(99), "0 1 ".repeat(100), list(id));
    let last = String::from("<</FunctionType 2/Domain[0 1]/N 1>>");
    let b = file("", "", &[parts(6), parts(7), last]);
    let f = File::open(&b, &|| false).unwrap();
    assert!(Func::read(&f, Some(&Obj::Ref(7))).is_some() && Func::read(&f, Some(&Obj::Ref(6))).is_some());
    assert!(Func::read(&f, Some(&Obj::Ref(5))).is_none());
}
