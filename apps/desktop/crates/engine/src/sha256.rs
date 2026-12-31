//! SHA-256, to know that a file came as it was published.

pub fn hex(data: &[u8]) -> String {
    raw(data).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn raw(data: &[u8]) -> [u8; 32] {
    // The first bits after the point of the roots of the first primes.
    let after = |root: f64| (root.fract() * 4294967296.0) as u32;
    let primes: Vec<f64> = (2u32..).filter(|n| (2..*n).take_while(|d| d * d <= *n).all(|d| n % d != 0)).take(64).map(f64::from).collect();
    let k: Vec<u32> = primes.iter().map(|p| after(p.cbrt())).collect();
    let mut h: Vec<u32> = primes[..8].iter().map(|p| after(p.sqrt())).collect();

    let whole = data.chunks_exact(64);
    let mut end = whole.remainder().to_vec();
    end.push(0x80);
    while end.len() % 64 != 56 {
        end.push(0);
    }
    end.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for block in whole.chain(end.chunks_exact(64)) {
        let mut w = [0u32; 64];
        for (w, b) in w.iter_mut().zip(block.chunks_exact(4)) {
            *w = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let (a, b) = (w[i - 15], w[i - 2]);
            let a = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
            let b = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
            w[i] = w[i - 16].wrapping_add(a).wrapping_add(w[i - 7]).wrapping_add(b);
        }
        let mut v: [u32; 8] = std::array::from_fn(|i| h[i]);
        for i in 0..64 {
            let [a, b, c, d, e, f, g, last] = v;
            let one = last.wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25)).wrapping_add((e & f) ^ (!e & g)).wrapping_add(k[i]).wrapping_add(w[i]);
            let two = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22)).wrapping_add((a & b) ^ (a & c) ^ (b & c));
            v = [one.wrapping_add(two), a, b, c, d.wrapping_add(one), e, f, g];
        }
        for (h, v) in h.iter_mut().zip(v) {
            *h = h.wrapping_add(v);
        }
    }
    std::array::from_fn(|i| h[i / 4].to_be_bytes()[i % 4])
}

#[test]
fn known() {
    assert_eq!(hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    // Its length needs a block of its own.
    assert_eq!(hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    assert_eq!(hex(&vec![b'a'; 1_000_000]), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
}
