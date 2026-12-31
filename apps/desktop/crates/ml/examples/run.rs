//! `run NETWORK NUMBERS RESULT DIMENSION…`: for comparing with other programs.
use std::fs;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let dims: Vec<usize> = a[3..].iter().map(|d| d.parse().unwrap()).collect();
    let x: Vec<f32> = fs::read(&a[1]).unwrap().as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    let t = std::time::Instant::now();
    let net = ml::runtime::Net::new(&fs::read(&a[0]).unwrap()).unwrap();
    let load = t.elapsed();
    let x = ml::runtime::Table::new(&dims, x);
    let out = net.run(x.clone());
    let t = std::time::Instant::now();
    net.run(x.clone());
    net.run(x.clone());
    println!("load {load:.0?}, run {:.0?}, gives {:?}", t.elapsed() / 2, out.dims);
    net.measure(x).iter().take(9).for_each(|(s, t)| println!("  {t:.1?} {s}"));
    fs::write(&a[2], out.numbers().iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()).unwrap();
}
