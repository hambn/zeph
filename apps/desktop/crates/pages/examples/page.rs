//! Draw pages of a PDF as pictures: FILE OUT WIDTH [PAGE [X0,Y0,X1,Y1]]

use paint::shrink::Ask;
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let b = std::fs::read(&a[0]).expect("a file");
    let t = Instant::now();
    let Some(d) = pages::Doc::open(&b, &|| false) else {
        println!("cannot be opened");
        return;
    };
    println!("{} pages, opened in {:?}", d.pages(), t.elapsed());
    let w: usize = a[2].parse().expect("a width");
    let one: Option<usize> = a.get(3).and_then(|p| p.parse().ok());
    let part = a.get(4).map(|p| {
        let v: Vec<f32> = p.split(',').map(|n| n.parse().expect("a number")).collect();
        [v[0], v[1], v[2], v[3]]
    });
    for i in one.map_or(0..d.pages(), |p| p..p + 1) {
        let (pw, ph) = d.size(i).expect("a size");
        let whole = part.map_or(ph / pw, |p| ph * (p[3] - p[1]) / (pw * (p[2] - p[0])));
        let ask = Ask { w, h: (w as f32 * whole).round() as usize, part: Some(part.unwrap_or([0.0, 0.0, 1.0, 1.0])) };
        let t = Instant::now();
        let p = d.draw(i, &ask, &|| false).expect("a picture");
        println!("{i}: {pw} x {ph}, {:?}", t.elapsed());
        if a[1] != "-" {
            let name = if one.is_some() { a[1].clone() } else { format!("{}-{i:03}.png", a[1].trim_end_matches(".png")) };
            std::fs::write(name, paint::png::encode(p.w, p.h, &p.px)).expect("written");
        }
    }
}
