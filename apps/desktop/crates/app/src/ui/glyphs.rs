//! Line icons, drawn on a 24 by 24 grid with one pen.

use paint::canvas::{Canvas, Color, Rect};
use paint::path::{Mask, Matrix, Path, Stroke};
use std::collections::HashMap;

macro_rules! glyphs {
    ($($name:ident $d:literal)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum Glyph { $($name),* }
        impl Glyph {
            fn path(self) -> &'static str {
                match self { $(Glyph::$name => $d),* }
            }
        }
    };
}

glyphs! {
    Maximize "M7 6h10a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1z"
    Restore "M6 9h9v9H6zM9 9V6h9v9h-3"
    Search "M10.5 4a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13M15.3 15.3L20 20"
    Help "M9 9.2a3.1 3.1 0 0 1 6.1.7c0 2.1-3.1 2.6-3.1 4.6M12 18v.1"
    Apps "M5 4h4a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1M15 4h4a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1M5 14h4a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1M15 14h4a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1"
    Folder "M3 7a2 2 0 0 1 2-2h4l2.5 2.5H19a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"
    File "M13.5 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8.5zM13.5 3v5.5H19"
    Clipboard "M9 5H7a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-2M10 3h4a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1M9 12h6M9 16h4"
    Window "M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2M3 9.5h18M6.3 7.25v.01M8.8 7.25v.01"
    Smile "M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 1 0 0-17M8.5 14.2c1.7 2.3 5.3 2.3 7 0M9 9.5v.5M15 9.5v.5"
    Translate "M3.5 6h9M8 4v2M10.7 6c-.8 3.8-3.3 6.6-6.7 8M5.6 9c1.2 2.3 3.2 4.2 5.9 5.3M12.5 20l4-9.5l4 9.5M14 16.8h5"
    Book "M12 6.5C10 5 7 4.5 3.5 4.8v13C7 17.5 10 18 12 19.5c2-1.5 5-2 8.5-1.7v-13C17 4.5 14 5 12 6.5zM12 6.5v13"
    Sigma "M17.5 8V5H6.5l6 7l-6 7h11v-3"
    Graph "M4 4v14a2 2 0 0 0 2 2h14M7.5 15c2.5 0 2.8-7.5 5.5-7.5S15.8 13 20 6"
    Palette "M12 3.5a8.5 8.5 0 0 0 0 17c1.5 0 2.2-.9 2.2-1.9c0-1.3-1-1.6-1-2.8c0-1 .8-1.7 1.9-1.7h2.2c1.9 0 3.2-1.3 3.2-3.2c0-4.2-3.8-7.4-8.5-7.4M7.5 12v.1M9.7 8v.1M14.3 8v.1"
    Globe "M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 1 0 0-17M3.5 12h17M12 3.5c5 5 5 12 0 17c-5-5-5-12 0-17"
    Ruler "M15.5 3.5l5 5l-12 12l-5-5zM12.5 6.5l2 2M9.5 9.5l2.8 2.8M6.5 12.5l2 2"
    Power "M12 3.5v8M7.2 6.5a7.5 7.5 0 1 0 9.6 0"
    Music "M9 17.5V6l11-2v11.5M6.5 15a2.5 2.5 0 1 0 0 5a2.5 2.5 0 1 0 0-5M17.5 13a2.5 2.5 0 1 0 0 5a2.5 2.5 0 1 0 0-5"
    Terminal "M5 4.5h14a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-11a2 2 0 0 1 2-2M7 9l3 3l-3 3M12.5 15H17"
    Copy "M10.5 8.5h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2M5.5 15.5a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2"
    Open "M13.5 4H20v6.5M20 4l-9 9M9.5 5H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-3.5"
    Trash "M4 6.5h16M9 6.5V4.5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2M6 6.5l.8 12.2a2 2 0 0 0 2 1.8h6.4a2 2 0 0 0 2-1.8L18 6.5M10 10.5v6M14 10.5v6"
    Pin "M9 3.5h6M10 3.5v6l-3.5 4v1.5h11v-1.5l-3.5-4v-6M12 15v6"
    Clock "M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 1 0 0-17M12 7.5V12l3 2"
    Lock "M7 10.5h10a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-5.5a2 2 0 0 1 2-2M8 10.5V8a4 4 0 0 1 8 0v2.5"
    Restart "M19.5 12a7.5 7.5 0 1 1-2.3-5.4L20 9.3M20 4.5v4.8h-4.8"
    Moon "M20 14.2A8.3 8.3 0 0 1 9.8 4A8.3 8.3 0 1 0 20 14.2z"
    Sleep "M19.5 14.5A8 8 0 1 1 10.5 4.6A6.3 6.3 0 0 0 19.5 14.5zM15 4h4.5L15 9.5h4.5"
    Down "M6 9.5l6 6l6-6"
    Gear "M12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6M12 3.2l1.1 2.5l2.2.9l2.5-1l1.6 2.7l-1.7 2.1v2.4l1.7 2.1l-1.6 2.7l-2.5-1l-2.2.9L12 20.800l-1.100-2.500l-2.200-.900l-2.500 1l-1.600-2.700l1.700-2.100v-2.400l-1.700-2.100l1.600-2.700l2.500 1l2.200-.900z"
    Sliders "M4 7h8.5M17.500 7H20M15 4.500a2.500 2.500 0 1 0 0 5a2.500 2.500 0 1 0 0-5M4 17h2.500M11.500 17H20M9 14.500a2.500 2.500 0 1 0 0 5a2.500 2.500 0 1 0 0-5"
    Star "M12 4l2.500 5.100l5.600.800l-4 4l.900 5.600l-5-2.600l-5 2.600l.900-5.600l-4-4l5.600-.800z"
    Filter "M4 6.500h16M7 12h10M10 17.500h4"
    Puzzle "M9.500 5.500a2 2 0 1 1 4 0V7H17a1.500 1.500 0 0 1 1.500 1.500V11H20a2 2 0 1 1 0 4h-1.500v3a1.500 1.500 0 0 1-1.500 1.500H7A1.500 1.500 0 0 1 5.500 18V8.500A1.500 1.500 0 0 1 7 7h2.500z"
    Download "M12 4v11M7.500 11l4.500 4.500l4.500-4.500M5 19.500h14"
    Exit "M10 4H6.5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2H10M15.5 8l4 4l-4 4M19.5 12H10"
    User "M12 4a4 4 0 1 0 0 8a4 4 0 1 0 0-8M4.5 20c.5-3.5 3.5-5 7.5-5s7 1.5 7.5 5"
    Play "M7.5 4.5v15l12-7.5z"
    Pause "M8.5 5v14M15.5 5v14"
    Next "M5.5 5.5v13l10-6.5zM18.5 5.5v13"
    Prev "M18.5 5.5v13l-10-6.5zM5.5 5.5v13"
    Close "M6 6l12 12M18 6L6 18"
    Minimize "M6 12h12"
    Check "M5 12.5l4.5 4.5L19 7.5"
    Stack "M12 4l8.5 4.5L12 13L3.5 8.5zM3.5 12.5L12 17l8.5-4.5M3.5 16.5L12 21l8.5-4.5"
    Right "M9.5 6l6 6l-6 6"
    Back "M14.5 6l-6 6l6 6"
    Link "M10 13.5a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10.5a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"
    Text "M5.5 7.5V5h13v2.5M12 5v14M9.5 19h5"
    Swap "M4 8.5h15M15.5 5L19 8.5L15.5 12M20 15.5H5M8.5 12L5 15.5L8.5 19"
    Pipette "M13 7.5l3.5 3.5M14.7 5.8l1.5-1.5a2.5 2.5 0 0 1 3.5 3.5l-1.5 1.5l1 1l-1.5 1.5l-6-6l1.5-1.5zM12.3 8.2l-7 7L4 20l4.8-1.3l7-7"
    Volume "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4.2 4.2 0 0 1 0 6M18 6.5a7.8 7.8 0 0 1 0 11"
    Mic "M12 3.5a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0v-5a3 3 0 0 1 3-3M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v2.5M9 20.5h6"
    Phone "M6.500 4h2.700l1.700 4.200l-2 1.500a11 11 0 0 0 5.400 5.400l1.500-2l4.200 1.700v2.700a2 2 0 0 1-2.200 2A15.500 15.500 0 0 1 4.500 6.200A2 2 0 0 1 6.500 4z"
    Mute "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM16 9.5l5 5M21 9.5l-5 5"
    Sun "M12 8a4 4 0 1 0 0 8a4 4 0 1 0 0-8M12 3v1.5M12 19.5V21M3 12h1.5M19.5 12H21M5.6 5.6l1.1 1.1M17.3 17.3l1.1 1.1M5.6 18.4l1.1-1.1M17.3 6.7l1.1-1.1"
    Bolt "M13 3.5L5.5 13.5H11l-1 7L18 10.5h-5.5z"
    Plus "M12 5v14M5 12h14"
    Heart "M12 19.5C6 15.5 3.5 12.5 3.5 9.2a4.5 4.5 0 0 1 8.5-2a4.5 4.5 0 0 1 8.5 2c0 3.3-2.5 6.3-8.5 10.3z"
    Leaf "M5 19C4 10 9 4.5 20 4.5C20.5 14 15.5 19.5 8 17.5M5 19c2-4.5 5-7.5 9.5-9.5"
    Cup "M5 9h12v5.5a5 5 0 0 1-5 5h-2a5 5 0 0 1-5-5zM17 10.5h1.5a2.3 2.3 0 0 1 0 4.5H17M9 3.5v2.5M13 3.5v2.5"
    Car "M4 16.5v-4l2-5.5a1.5 1.5 0 0 1 1.4-1h9.2A1.5 1.5 0 0 1 18 7l2 5.5v4zM4.3 12h15.4M6 16.5v2M18 16.5v2M7.5 14.2v.1M16.5 14.2v.1"
    Ball "M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 1 0 0-17M12 8.3l3.6 2.6l-1.4 4.3H9.8l-1.4-4.3zM12 8.3V3.7M15.6 10.9l4.3-1.5M14.2 15.2l2.7 3.6M9.8 15.2l-2.7 3.6M8.4 10.9L4.1 9.4"
    Bulb "M9.5 17.5h5M10.2 20.5h3.6M9.5 17.5c0-2.5-3-3.6-3-7.5a5.5 5.5 0 0 1 11 0c0 3.9-3 5-3 7.5"
    Flag "M5.5 21V4.5c4-2 8 2 13 0V14c-5 2-9-2-13 0"
    Keyboard "M4.5 6.5h15a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2M6.5 10v.1M10 10v.1M14 10v.1M17.5 10v.1M8 14h8"
    Undo "M8.5 5L4.5 9l4 4M5 9h9a5 5 0 0 1 0 10H9"
    Pulse "M3 12.5h4l2.500-7l4 13l2.500-6H21"
    Screen "M5 5h14a2 2 0 0 1 2 2v8.500a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2M10.200 8.500v5.500l4.600-2.750zM8.500 20.500h7"
    Grid "M4.5 4.5h15v15h-15zM4.5 12h15M12 4.5v15"
    Scan "M4 8V5.5A1.5 1.5 0 0 1 5.5 4H8M16 4h2.5A1.5 1.5 0 0 1 20 5.5V8M20 16v2.5A1.5 1.5 0 0 1 18.5 20H16M8 20H5.5A1.5 1.5 0 0 1 4 18.5V16M7.5 9.5h9M7.5 14.5h6"
    Crop "M6.5 3.5v12.5a1.5 1.5 0 0 0 1.5 1.5h12.5M3.5 6.5h12.5a1.5 1.5 0 0 1 1.5 1.5v12.5"
}

/// Drawn coverage, kept because the same few are used all the time.
#[derive(Default)]
pub struct Glyphs {
    kept: HashMap<(Glyph, u32, u32), Mask>,
    /// All in one grey, whatever colour is asked for.
    pub grey: bool,
}

impl Glyphs {
    pub fn draw(&mut self, c: &mut Canvas, g: Glyph, x: f32, y: f32, size: f32, color: impl Into<Color>) {
        let s = c.scale;
        let pen = if size > 40.0 { 1.35 } else { 1.65 };
        let m = self.kept.entry((g, (size * s * 8.0) as u32, (pen * 100.0) as u32)).or_insert_with(|| {
            let k = size * s / 24.0;
            let side = (size * s).ceil() as usize + 2;
            let mut p = Path::parse(g.path()).stroke(&Matrix::scale(k, k), pen, Stroke::ROUND, side, side);
            if matches!(g, Glyph::Play | Glyph::Next | Glyph::Prev) {
                // The solid ones read better at small sizes.
                let f = Path::parse(g.path()).fill(&Matrix::scale(k, k), false, side, side);
                p = join(p, f);
            }
            p
        });
        let mut color = color.into();
        let v = [16, 8, 0].map(|n| color.0 >> n & 255);
        if self.grey && v.iter().max().unwrap() - v.iter().min().unwrap() > 0x30 {
            color = Color(color.0 & 0xff00_0000 | 0xd5d9e0);
        }
        c.mask(&m.data, m.w, m.h, (x * s).round() as i32 + m.x, (y * s).round() as i32 + m.y, color);
    }

    pub fn center(&mut self, c: &mut Canvas, g: Glyph, r: Rect, size: f32, color: impl Into<Color>) {
        self.draw(c, g, r.x + (r.w - size) / 2.0, r.y + (r.h - size) / 2.0, size, color);
    }
}

fn join(a: Mask, b: Mask) -> Mask {
    let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
    let x1 = (a.x + a.w as i32).max(b.x + b.w as i32);
    let y1 = (a.y + a.h as i32).max(b.y + b.h as i32);
    let mut o = Mask { x: x0, y: y0, w: (x1 - x0) as usize, h: (y1 - y0) as usize, data: vec![0; ((x1 - x0) * (y1 - y0)) as usize] };
    for m in [a, b] {
        for y in 0..m.h {
            for x in 0..m.w {
                let v = &mut o.data[((m.y - y0) as usize + y) * o.w + (m.x - x0) as usize + x];
                *v = (*v).max(m.data[y * m.w + x]);
            }
        }
    }
    o
}
