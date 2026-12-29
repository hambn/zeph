//! The few loops that touch most of the pixels. They are plain code, built
//! twice: for any processor, and for those that take eight pixels at a time.

use crate::canvas::{noise, over, scale};

/// Make a function that runs its body in the widest steps there are.
macro_rules! wide {
    ($(#[$doc:meta])* $name:ident($($arg:ident: $of:ty),* $(,)?) $body:block) => {
        $(#[$doc])*
        pub fn $name($($arg: $of),*) {
            #[inline(always)]
            fn plain($($arg: $of),*) $body
            #[cfg(target_arch = "x86_64")]
            {
                #[target_feature(enable = "avx2")]
                fn eight($($arg: $of),*) {
                    plain($($arg),*)
                }
                if std::is_x86_feature_detected!("avx2") {
                    // Safe: the processor was just asked.
                    return unsafe { eight($($arg),*) };
                }
            }
            plain($($arg),*)
        }
    };
}
pub(crate) use wide;

wide! {
    /// Lay one colour, premultiplied, over a row.
    solid(row: &mut [u32], c: u32) {
        for p in row {
            *p = over(*p, c);
        }
    }
}

wide! {
    /// Lay a colour with eight more bits of depth over a row, which noise
    /// makes up for. `x` and `y` are where the row starts.
    even(row: &mut [u32], x: i32, y: i32, c: [u32; 3], alpha: u32, k: u32) {
        for (i, p) in row.iter_mut().enumerate() {
            let n = noise(x + i as i32, y);
            let q = |v: u32| ((v + n) >> 8).min(alpha);
            *p = over(*p, scale(alpha << 24 | q(c[0]) << 16 | q(c[1]) << 8 | q(c[2]), k));
        }
    }
}

wide! {
    /// Darken a row by `line`, in 256ths.
    shadow(row: &mut [u32], line: &[u32], x: i32, y: i32, color: u32, k: u32) {
        for (i, (p, &v)) in row.iter_mut().zip(line).enumerate() {
            // Nothing stays nothing: the noise alone is less than one.
            let a = ((v + noise(x + i as i32, y)) >> 8).min(255) * k;
            // Divided by 255.
            *p = over(*p, scale(color, (a + 1 + (a >> 8)) >> 8));
        }
    }
}
