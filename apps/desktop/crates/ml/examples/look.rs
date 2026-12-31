//! `look MODELS FINDER READER[,READER…] FILES…`: what is read, and how long it
//! takes. The pictures are in the simplest format there is, PGM.
use std::fs;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let file = |m: &str, f: &str| fs::read(format!("{}/{m}/{f}", a[0])).unwrap();
    let t = std::time::Instant::now();
    let readers = a[2].split(',').map(|r| ml::ocr::Reader::new(&file(r, "inference.onnx"), &String::from_utf8(file(r, "inference.yml")).unwrap()).unwrap()).collect();
    let eyes = ml::ocr::Eyes::new(&file(&a[1], "inference.onnx"), readers).unwrap();
    println!("load {:.0?}", t.elapsed());
    for f in &a[3..] {
        let b = fs::read(f).unwrap();
        let head: Vec<&[u8]> = b.splitn(5, |c| c.is_ascii_whitespace()).collect();
        assert_eq!(head[0], b"P5");
        let size = |i: usize| String::from_utf8_lossy(head[i]).parse().unwrap();
        let g = ml::ocr::Gray { w: size(1), h: size(2), px: head[4].to_vec() };
        let t = std::time::Instant::now();
        let n = eyes.find(&g, &|| false).len();
        let find = t.elapsed();
        let v = eyes.look(&g, &|| false);
        println!("== {f} {}x{}: found {n} in {find:.0?}, read {} in {:.0?}", g.w, g.h, v.len(), t.elapsed() - find * 2);
        v.iter().for_each(|s| println!("{:.2}\t{:.0?}\t{}", s.sure, s.line.around(), s.text));
    }
}
