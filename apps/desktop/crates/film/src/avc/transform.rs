//! From frequencies back to pixels, added to what was foretold.

#[inline]
fn clip(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

#[inline]
fn put<const N: usize>(px: &mut [u8], stride: usize, d: &[[i32; N]; N]) {
    for (row, d) in px.chunks_mut(stride).zip(d) {
        for (p, d) in row[..N].iter_mut().zip(d) {
            *p = clip(*p as i32 + ((d + 32) >> 6));
        }
    }
}

/// The same for the whole block, when nothing else is there.
#[inline]
fn flat<const N: usize>(px: &mut [u8], stride: usize, dc: i32) {
    let v = (dc + 32) >> 6;
    for row in px.chunks_mut(stride).take(N) {
        for p in &mut row[..N] {
            *p = clip(*p as i32 + v);
        }
    }
}

#[inline]
fn turn<const N: usize>(d: &[[i32; N]; N]) -> [[i32; N]; N] {
    std::array::from_fn(|y| std::array::from_fn(|x| d[x][y]))
}

/// Each of the four sums is over a whole row, so that they are made at once.
#[inline]
fn pass4(d: &[[i32; 4]; 4]) -> [[i32; 4]; 4] {
    let mut o = [[0; 4]; 4];
    for i in 0..4 {
        let (e, f) = (d[0][i] + d[2][i], d[0][i] - d[2][i]);
        let (g, h) = ((d[1][i] >> 1) - d[3][i], d[1][i] + (d[3][i] >> 1));
        o[0][i] = e + h;
        o[1][i] = f + g;
        o[2][i] = f - g;
        o[3][i] = e - h;
    }
    o
}

/// Leaves the block empty.
pub fn add4(px: &mut [u8], stride: usize, c: &mut [i16]) {
    let c: &mut [i16; 16] = c.try_into().unwrap();
    if c[1..].iter().all(|&v| v == 0) {
        flat::<4>(px, stride, c[0] as i32);
        c[0] = 0;
        return;
    }
    // Rows first: turned, a row is a column.
    let d: [[i32; 4]; 4] = std::array::from_fn(|y| std::array::from_fn(|x| c[x * 4 + y] as i32));
    let d = pass4(&turn(&pass4(&d)));
    put(px, stride, &d);
    *c = [0; 16];
}

#[inline]
fn pass8(d: &[[i32; 8]; 8]) -> [[i32; 8]; 8] {
    let mut o = [[0; 8]; 8];
    for i in 0..8 {
        let d = |k: usize| d[k][i];
        let (e0, e2) = (d(0) + d(4), d(0) - d(4));
        let (e4, e6) = ((d(2) >> 1) - d(6), d(2) + (d(6) >> 1));
        let e1 = d(5) - d(3) - d(7) - (d(7) >> 1);
        let e3 = d(1) + d(7) - d(3) - (d(3) >> 1);
        let e5 = d(7) - d(1) + d(5) + (d(5) >> 1);
        let e7 = d(3) + d(5) + d(1) + (d(1) >> 1);
        let (f0, f2, f4, f6) = (e0 + e6, e2 + e4, e2 - e4, e0 - e6);
        let (f1, f3, f5, f7) = (e1 + (e7 >> 2), e3 + (e5 >> 2), (e3 >> 2) - e5, e7 - (e1 >> 2));
        o[0][i] = f0 + f7;
        o[1][i] = f2 + f5;
        o[2][i] = f4 + f3;
        o[3][i] = f6 + f1;
        o[4][i] = f6 - f1;
        o[5][i] = f4 - f3;
        o[6][i] = f2 - f5;
        o[7][i] = f0 - f7;
    }
    o
}

pub fn add8(px: &mut [u8], stride: usize, c: &mut [i16]) {
    let c: &mut [i16; 64] = c.try_into().unwrap();
    if c[1..].iter().all(|&v| v == 0) {
        flat::<8>(px, stride, c[0] as i32);
        c[0] = 0;
        return;
    }
    let d: [[i32; 8]; 8] = std::array::from_fn(|y| std::array::from_fn(|x| c[x * 8 + y] as i32));
    let d = pass8(&turn(&pass8(&d)));
    put(px, stride, &d);
    *c = [0; 64];
}

/// The averages of 16 blocks, which were made into frequencies once more. In rows of blocks.
pub fn averages(c: &[i32; 16], scale: i32, sixth: i32) -> [i16; 16] {
    let pass = |c: &[i32; 16]| -> [i32; 16] {
        let mut o = [0; 16];
        for i in 0..4 {
            let (a, b, d, e) = (c[i], c[4 + i], c[8 + i], c[12 + i]);
            // Turned at the same time.
            o[i * 4] = a + b + d + e;
            o[i * 4 + 1] = a + b - d - e;
            o[i * 4 + 2] = a - b - d + e;
            o[i * 4 + 3] = a - b + d - e;
        }
        o
    };
    pass(&pass(c)).map(|f| {
        let f = f.wrapping_mul(scale);
        (if sixth >= 6 { f << (sixth - 6) } else { (f + (1 << (5 - sixth))) >> (6 - sixth) }) as i16
    })
}

/// The same for the four of a colour.
pub fn averages2(c: &[i32; 4], scale: i32, sixth: i32) -> [i16; 4] {
    let [a, b, d, e] = *c;
    [a + b + d + e, a - b + d - e, a + b - d - e, a - b - d + e].map(|f| ((f.wrapping_mul(scale) << sixth) >> 5) as i16)
}
