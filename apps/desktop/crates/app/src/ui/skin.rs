//! How the window looks: its colours, what it is made of, how round it is and
//! where it stands. All of it follows from the settings under Appearance.

use crate::{desk, prefs};
use crate::ui::kit::Kit;
use engine::settings::Settings;
use host::Place;
use paint::canvas::{Canvas, Color, Fill, Rect, rect};
use paint::glass::Edge;
use paint::look::{Look, Stuff};
use paint::text::Fonts;

/// The accent where the desktop has none of its own.
pub const ACCENT: Color = Color::rgb(0x3f82f7);

/// The colours of the window: top, bottom, and how much of them there is over
/// a blurred desktop, in 255ths.
struct Theme {
    name: &'static str,
    top: u32,
    bottom: u32,
    thick: (u32, u32),
    light: bool,
}

const fn dark(name: &'static str, top: u32, bottom: u32) -> Theme {
    Theme { name, top, bottom, thick: (0xcc, 0xda), light: false }
}

const fn light(name: &'static str, top: u32, bottom: u32) -> Theme {
    Theme { name, top, bottom, thick: (0xd2, 0xde), light: true }
}

/// In the order they are offered.
const THEMES: [Theme; 25] = [
    Theme { name: "Glass", top: 0x1e2128, bottom: 0x13151a, thick: (0xb8, 0xc8), light: false },
    Theme { name: "Midnight", top: 0x0b0c11, bottom: 0x050609, thick: (0xd8, 0xe4), light: false },
    Theme { name: "Clear", top: 0x1e2128, bottom: 0x13151a, thick: (0x7c, 0x94), light: false },
    Theme { name: "Graphite", top: 0x26282d, bottom: 0x1b1d21, thick: (255, 255), light: false },
    Theme { name: "Black", top: 0, bottom: 0, thick: (255, 255), light: false },
    dark("Nord", 0x343b4a, 0x272d39),
    dark("Dracula", 0x2f3142, 0x22232f),
    dark("Mocha", 0x232334, 0x161622),
    dark("Tokyo", 0x1d1f30, 0x13141f),
    dark("Gruvbox", 0x322f2c, 0x211f1e),
    dark("Solarized", 0x07394a, 0x012630),
    dark("Rosewood", 0x2b2039, 0x191724),
    dark("Forest", 0x17301f, 0x0c1a12),
    dark("Ocean", 0x0f2c44, 0x081826),
    dark("Plum", 0x331a3f, 0x1c0f24),
    dark("Ember", 0x3b1d22, 0x241310),
    dark("Coffee", 0x32271f, 0x1e1712),
    dark("Aurora", 0x123a3c, 0x241a45),
    dark("Sunset", 0x47203f, 0x3b2414),
    // Its colours are read from the desktop.
    dark("Desktop", 0x232629, 0x1b1e20),
    light("Light", 0xfafbfd, 0xeef0f4),
    light("Paper", 0xf9f3e6, 0xefe6d3),
    light("Snow", 0xeef3fb, 0xdde6f3),
    light("Mint", 0xe9f7ef, 0xd8ecdf),
    light("Rose", 0xfcedf1, 0xf3dde4),
];
/// What they are called.
pub const THEME_NAMES: [&str; THEMES.len()] = {
    let mut names = [""; THEMES.len()];
    let mut i = 0;
    while i < names.len() {
        names[i] = THEMES[i].name;
        i += 1;
    }
    names
};

/// What the window is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Style {
    Glass,
    Liquid,
    Bubble,
    Matt,
    Plasma,
    Flat,
}

/// What they are called, in the same order.
pub const STYLES: &[&str] = &["Glass", "Liquid glass", "Bubble", "Matt", "Plasma", "Flat"];

/// How a style is where nothing else was chosen.
struct Normal {
    stuff: Stuff,
    /// The corners of the window, and how round its parts are beside those of glass.
    radius: f32,
    round: f32,
    shadow: f32,
}

impl Style {
    fn named(name: &str) -> Style {
        use Style::*;
        STYLES.iter().zip([Glass, Liquid, Bubble, Matt, Plasma, Flat]).find(|s| *s.0 == name).map_or(Glass, |s| s.1)
    }

    fn normal(self) -> Normal {
        let of = |stuff, radius, round, shadow| Normal { stuff, radius, round, shadow };
        match self {
            Style::Glass => of(Stuff::Glass, 18.0, 1.0, 1.0),
            Style::Liquid => of(Stuff::Liquid, 26.0, 1.25, 1.0),
            Style::Bubble => of(Stuff::Liquid, 34.0, 1.8, 0.8),
            Style::Matt => of(Stuff::Matt, 16.0, 0.9, 1.0),
            Style::Plasma => of(Stuff::Plain, 7.0, 0.42, 0.8),
            Style::Flat => of(Stuff::Plain, 10.0, 0.6, 0.45),
        }
    }

    /// How much of the window there is over the desktop, in 255ths at the top
    /// and at the bottom, from what the theme says.
    fn thick(self, theme: (u32, u32)) -> (u32, u32) {
        let thin = |k: f32| ((theme.0 as f32 * k) as u32, (theme.1 as f32 * k) as u32);
        let least = |n: u32| (theme.0.max(n), theme.1.max(n));
        match self {
            Style::Glass => theme,
            Style::Liquid => thin(0.74),
            Style::Bubble => thin(0.62),
            Style::Matt => least(0xdc),
            Style::Plasma => least(0xf4),
            Style::Flat => (255, 255),
        }
    }

    /// One even colour, without light from above.
    fn even(self) -> bool {
        matches!(self, Style::Matt | Style::Plasma | Style::Flat)
    }
}

/// Row by row, as they are on the screen, and one more.
pub const PLACES: &[&str] = &["Top left", "Top", "Top right", "Left", "Middle", "Right", "Bottom left", "Bottom", "Bottom right", "Upper middle"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Soft,
    Accent,
    Outline,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Outline {
    Style,
    None,
    Thin,
    Accent,
}

#[derive(Clone, Debug)]
pub struct Skin {
    pub look: Look,
    pub radius: f32,
    /// Whether to ask the desktop to blur what is behind.
    pub blur: bool,
    pub mark: Mark,
    /// How large everything is.
    pub size: f32,
    pub place: Place,
    style: Style,
    top: Color,
    bottom: Color,
    outline: Outline,
}

impl Default for Skin {
    fn default() -> Skin {
        Skin::new(&Settings::default(), true)
    }
}

impl Skin {
    pub fn new(s: &Settings, blurs: bool) -> Skin {
        Skin::with(s, blurs, prefs::get(s, "look.style"), prefs::get(s, "look.theme"))
    }

    /// The same settings with another style and theme.
    pub fn with(s: &Settings, blurs: bool, style: &str, theme: &str) -> Skin {
        let get = |k: &str| prefs::get(s, k);
        let style = Style::named(style);
        let normal = style.normal();
        let t = THEMES.iter().find(|t| t.name == theme).unwrap_or(&THEMES[0]);
        let (mut top, mut bottom, mut light) = (t.top, t.bottom, t.light);
        if t.name == "Desktop"
            && let Some((a, b)) = desk::system().window_colors()
        {
            (top, bottom) = (a, b);
            light = Color::rgb(b).luma() > 0.5;
        }
        let blur = blurs
            && match get("look.blur") {
                "On" => true,
                "Off" => false,
                _ => style != Style::Flat,
            };
        let (ta, ba) = match get("look.through") {
            "None" => (255, 255),
            "A little" => (0xec, 0xf0),
            "Normal" => (0xb8, 0xc8),
            "A lot" => (0x70, 0x80),
            _ => {
                let v = style.thick(t.thick);
                // Sharp text behind text cannot be read.
                if blur { v } else { (v.0.max(0xf2), v.1.max(0xf5)) }
            }
        };
        if style.even() {
            let even = Color::rgb(top).mix(Color::rgb(bottom), 0.5).0 & 0xff_ffff;
            (top, bottom) = (even, even);
        }
        let radius = match get("window.corners") {
            "Square" => 0.0,
            "Slight" => 7.0,
            "Round" => 18.0,
            "Very round" => 32.0,
            _ => normal.radius,
        };
        let round = match get("window.parts") {
            "Square" => 0.0,
            "Slight" => 0.42,
            "Round" => 1.0,
            "Very round" => 1.8,
            _ => normal.round,
        };
        let shadow = match get("window.shadow") {
            "None" => 0.0,
            "Soft" => 0.5,
            "Deep" => 1.6,
            _ => normal.shadow,
        };
        let base = Color::rgb(top).mix(Color::rgb(bottom), 0.4);
        let look = Look {
            light,
            round,
            shadow,
            stuff: normal.stuff,
            plain: base.mix(Color::WHITE, if light { 0.6 } else { 0.07 }),
        };
        let gap = match get("window.gap") {
            "None" => 0.0,
            "Small" => 12.0,
            "Large" => 80.0,
            _ => 32.0,
        };
        let (x, y) = match PLACES.iter().position(|p| *p == get("window.place")).unwrap_or(4) {
            9 => (0, 2),
            i => (i as i8 % 3 - 1, i as i8 / 3 - 1),
        };
        Skin {
            look,
            radius,
            blur,
            mark: match get("window.mark") {
                "Accent" => Mark::Accent,
                "Outline" => Mark::Outline,
                "Soft" => Mark::Soft,
                _ => if style == Style::Plasma { Mark::Outline } else { Mark::Soft },
            },
            size: match get("window.size") {
                "Smallest" => 0.8,
                "Small" => 0.9,
                "Large" => 1.12,
                "Largest" => 1.25,
                _ => 1.0,
            },
            place: Place { x, y, gap },
            style,
            top: Color(ta << 24 | top),
            bottom: Color(ba << 24 | bottom),
            outline: match get("window.outline") {
                "None" => Outline::None,
                "Thin" => Outline::Thin,
                "Accent" => Outline::Accent,
                _ => Outline::Style,
            },
        }
    }

    /// Make this the look of all that is drawn from now on.
    pub fn wear(&self, kit: &mut Kit, s: &Settings) {
        paint::look::set(self.look);
        kit.accent = accent(s);
        kit.glyphs.grey = !prefs::on(s, "text.signs");
        letters(&mut kit.fonts, s);
    }

    /// The window itself, before anything is drawn on it.
    pub fn panel(&self, c: &mut Canvas, r: Rect, shadow: (f32, f32)) {
        self.body(c, r, self.radius, shadow);
    }

    pub fn body(&self, c: &mut Canvas, r: Rect, radius: f32, shadow: (f32, f32)) {
        c.shadow_exact(r, radius, shadow.0, shadow.1, Color(0x90000000));
        c.fill_exact(r, radius, Fill::Down(self.top, self.bottom));
        match self.style {
            Style::Bubble => {
                // The light that gathers at the top of a bubble.
                let h = (r.h * 0.5).min(180.0);
                c.fill_exact(rect(r.x, r.y, r.w, h), radius, Fill::Down(Color(0x24ffffff), Color(0x00ffffff)));
            }
            Style::Matt => c.grain(r, radius, 0.045),
            _ => {}
        }
    }

    /// The rim, after everything else.
    pub fn rim(&self, c: &mut Canvas, r: Rect, accent: Color) {
        self.edge(c, r, self.radius, accent, 1.0);
    }

    pub fn edge(&self, c: &mut Canvas, r: Rect, radius: f32, accent: Color, k: f32) {
        let light = self.look.light;
        match self.outline {
            Outline::None => {}
            Outline::Accent => c.stroke_exact(r, radius, 1.5, accent),
            Outline::Thin => c.stroke_exact(r, radius, 1.0, if light { Color(0x30000000) } else { Color(0x38ffffff) }),
            Outline::Style => match self.style {
                Style::Liquid => c.edge(r, radius, &Edge { width: 15.0 * k, light: 0.85, hue: 0.0 }),
                Style::Bubble => c.edge(r, radius, &Edge { width: 30.0 * k, light: 0.8, hue: 0.6 }),
                Style::Plasma | Style::Flat => c.stroke_exact(r, radius, 1.0, if light { Color(0x34000000) } else { Color(0x34ffffff) }),
                Style::Matt => c.stroke_exact(r, radius, 1.0, if light { Color(0x18000000) } else { Color(0x16ffffff) }),
                Style::Glass if light => {
                    c.stroke_exact(r, radius, 1.0, Fill::Down(Color(0xd0ffffff), Color(0x50ffffff)));
                    c.stroke_exact(r.inset(-0.5), radius + 0.5, 0.5, Color(0x26000000));
                }
                // Light from above, along the very edge.
                Style::Glass => c.stroke_exact(r, radius, 1.0, Fill::Down(Color(0x46ffffff), Color(0x16ffffff))),
            },
        }
    }

    /// The highlight of what is selected.
    pub fn mark(&self, c: &mut Canvas, r: Rect, radius: f32, accent: Color) {
        match self.mark {
            Mark::Soft => c.fill_round(r, radius, Color(0x1effffff)),
            Mark::Accent => c.fill_round(r, radius, accent.fade(0.42)),
            Mark::Outline => {
                c.fill_round(r, radius, accent.fade(0.24));
                c.stroke_round(r, radius, 1.0, accent.fade(0.9));
            }
        }
    }
}

/// The desktop's own accent colour, or ours where it has none.
pub fn desktop_accent() -> Color {
    desk::system().accent().map_or(ACCENT, Color::rgb)
}

/// The accent colour that was chosen.
pub fn accent(s: &Settings) -> Color {
    let name = prefs::get(s, "look.accent");
    if name == "Your own"
        && let Some(c) = own(prefs::get(s, "look.own"))
    {
        return c;
    }
    prefs::accent(name).unwrap_or_else(desktop_accent)
}

/// A colour written as #rrggbb, #rgb or a name.
pub fn own(text: &str) -> Option<Color> {
    engine::colors::Shade::read(text.trim()).map(|c| Color::rgb(c.code() & 0xff_ffff))
}

/// Whether things may move, by the settings or else the desktop's own.
pub fn moves(s: &Settings) -> bool {
    match prefs::get(s, "window.motion") {
        "Full" => true,
        "None" => false,
        _ => desk::system().animations(),
    }
}

/// Give the letters their family and size.
fn letters(f: &mut Fonts, s: &Settings) {
    f.grow = match prefs::get(s, "text.size") {
        "Small" => 0.92,
        "Large" => 1.08,
        "Largest" => 1.16,
        _ => 1.0,
    };
    let family = prefs::get(s, "text.font");
    f.choose((family != "Automatic").then_some(family), prefs::on(s, "text.heavy"));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stands_in_the_middle_unless_told() {
        let k = Skin::default();
        assert_eq!((k.place.x, k.place.y, k.radius, k.size), (0, 0, 18.0, 1.0));
        let s = Settings::read("window.place = Bottom right\nwindow.corners = Square\nlook.theme = Paper\n");
        let k = Skin::new(&s, true);
        assert_eq!((k.place.x, k.place.y, k.radius, k.look.light), (1, 1, 0.0, true));
    }
}
