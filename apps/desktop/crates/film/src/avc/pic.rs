//! A picture, and what later pictures want to know of how it was made.

/// Without a border: what lies outside is made when it is needed.
#[derive(Default)]
pub struct Pic {
    /// In blocks of 16.
    pub w: usize,
    pub h: usize,
    pub y: Vec<u8>,
    pub c: [Vec<u8>; 2],
    /// For each of the two lists, how far away every 4 x 4 pixels were taken from, in quarters.
    pub mv: [Vec<[i16; 2]>; 2],
    /// Which picture of the list every 8 x 8 pixels were taken from, or -1.
    pub from: [Vec<i8>; 2],
    /// The `id` of that picture, or 0.
    pub who: [Vec<u32>; 2],
    pub id: u32,
    /// Its place in the order of being seen.
    pub poc: i32,
}

impl Pic {
    pub fn new(w: usize, h: usize) -> Pic {
        let n = w * h;
        Pic {
            w,
            h,
            y: vec![128; n * 256],
            c: std::array::from_fn(|_| vec![128; n * 64]),
            mv: std::array::from_fn(|_| vec![[0; 2]; n * 16]),
            from: std::array::from_fn(|_| vec![-1; n * 4]),
            who: std::array::from_fn(|_| vec![0; n * 4]),
            id: 0,
            poc: 0,
        }
    }
}
