//! The terminal's colours: the sixteen named ones come from the app's theme, the other 240 are the
//! fixed cube and greys every terminal has, and a program may ask for any other. Text that would
//! vanish into its background is moved until it can be read, in either theme.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};

/// The theme's part of the colours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    /// Black, red, green, yellow, blue, magenta, cyan, white, then the bright eight.
    pub named: [Rgb; 16],
    pub text: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
}

impl Palette {
    /// Colour `index` as the emulator counts them: 0 to 255, then text, background, cursor and the
    /// dimmed ones.
    pub fn indexed(&self, index: usize) -> Rgb {
        const DIM: usize = NamedColor::DimBlack as usize;
        const DIM_LAST: usize = NamedColor::DimWhite as usize;
        match index {
            0..=15 => self.named[index],
            16..=231 => {
                let i = index - 16;
                let level = |n: usize| if n == 0 { 0 } else { (n * 40 + 55) as u8 };
                rgb(level(i / 36), level(i / 6 % 6), level(i % 6))
            }
            232..=255 => {
                let v = ((index - 232) * 10 + 8) as u8;
                rgb(v, v, v)
            }
            DIM..=DIM_LAST => dimmed(self.named[index - DIM], self.background),
            i if i == NamedColor::Background as usize => self.background,
            i if i == NamedColor::Cursor as usize => self.cursor,
            i if i == NamedColor::DimForeground as usize => dimmed(self.text, self.background),
            _ => self.text,
        }
    }

    /// `colour` as shown: what a program set in its place (`set`), else the theme's.
    pub fn resolve(&self, colour: Color, set: &Colors) -> Rgb {
        let index = match colour {
            Color::Spec(c) => return c,
            Color::Named(n) => n as usize,
            Color::Indexed(i) => i as usize,
        };
        set[index].unwrap_or_else(|| self.indexed(index))
    }
}

pub fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

/// `a` moved towards `b` by `part` (0 to 1).
pub fn mix(a: Rgb, b: Rgb, part: f32) -> Rgb {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * part).round() as u8;
    rgb(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b))
}

/// Faint text: a third of the way to its background.
pub fn dimmed(c: Rgb, background: Rgb) -> Rgb {
    mix(c, background, 0.33)
}

/// How light a colour is (WCAG's relative luminance).
fn light(c: Rgb) -> f32 {
    let part = |v: u8| {
        let v = f32::from(v) / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b)
}

/// The contrast between two colours, 1 (none) to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The least contrast text keeps with its background (WCAG's for large text and shapes): a
/// program's white on the light theme, or its dark blue on the dark one.
const READABLE: f32 = 3.;

/// `text` moved towards white or black until it can be read on `background`.
pub fn readable(text: Rgb, background: Rgb) -> Rgb {
    if contrast(text, background) >= READABLE {
        return text;
    }
    let (white, black) = (rgb(255, 255, 255), rgb(0, 0, 0));
    let to = if contrast(white, background) >= contrast(black, background) {
        white
    } else {
        black
    };
    (1..=10)
        .map(|n| mix(text, to, n as f32 / 10.))
        .find(|c| contrast(*c, background) >= READABLE)
        .unwrap_or(to)
}

#[cfg(test)]
pub(crate) fn sample() -> Palette {
    Palette {
        named: std::array::from_fn(|i| rgb(i as u8 * 10, 100, 200)),
        text: rgb(230, 230, 230),
        background: rgb(20, 20, 20),
        cursor: rgb(255, 128, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_index_the_emulator_can_ask_for_has_a_colour() {
        let p = sample();
        for i in 0..600 {
            p.indexed(i);
        }
        assert_eq!(p.indexed(1), p.named[1]);
        assert_eq!(p.indexed(16), rgb(0, 0, 0));
        assert_eq!(p.indexed(196), rgb(255, 0, 0));
        assert_eq!(p.indexed(231), rgb(255, 255, 255));
        assert_eq!(p.indexed(255), rgb(238, 238, 238));
        assert_eq!(p.indexed(NamedColor::Background as usize), p.background);
        assert_eq!(p.indexed(NamedColor::Foreground as usize), p.text);
        assert_eq!(p.indexed(NamedColor::Cursor as usize), p.cursor);
    }

    #[test]
    fn a_program_can_change_a_colour_for_itself() {
        let p = sample();
        let mut set = Colors::default();
        set[3] = Some(rgb(1, 2, 3));
        assert_eq!(p.resolve(Color::Indexed(3), &set), rgb(1, 2, 3));
        let yellow = Color::Named(NamedColor::Yellow);
        assert_eq!(p.resolve(yellow, &set), rgb(1, 2, 3));
        assert_eq!(p.resolve(Color::Spec(rgb(9, 9, 9)), &set), rgb(9, 9, 9));
    }

    #[test]
    fn text_can_always_be_read() {
        let (white, black) = (rgb(255, 255, 255), rgb(0, 0, 0));
        for bg in [white, black, rgb(128, 128, 128), rgb(0, 0, 128)] {
            for text in [rgb(250, 250, 250), rgb(5, 5, 5), rgb(0, 0, 139)] {
                assert!(
                    contrast(readable(text, bg), bg) >= READABLE,
                    "{text:?} on {bg:?}"
                );
            }
            assert!(contrast(readable(bg, bg), bg) >= READABLE);
        }
        assert_eq!(readable(black, white), black);
    }
}
