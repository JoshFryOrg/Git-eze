//! A font file's name, style and glyph count from its tables, and a sample of its letters drawn
//! as an SVG picture (dark on white), so both versions of a changed font can be compared like
//! two pictures. The font is only read, never installed or handed to the system's or gpui's font
//! engine: the letters are outlines filled as plain paths.
//!
//! Every file is treated as hostile: `ttf-parser` is safe code that returns nothing for a broken
//! table, the names, glyphs and path pieces read are capped, and drawing runs on a thread of its
//! own with a deadline, because a font's glyphs may be built from other glyphs many times over
//! (the parser limits how deep that goes, not how much there is of it).

use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use ttf_parser::{Face, GlyphId, OutlineBuilder, name_id};

/// The font containers the preview knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontFormat {
    TrueType,
    OpenType,
    /// Several fonts in one file (`.ttc`, `.otc`): the first is previewed.
    Collection,
    /// The web's compressed containers: only their header is read.
    Woff,
    Woff2,
}

/// The most name records looked at, and the longest name read, in bytes.
const MAX_NAMES: u16 = 512;
const MAX_NAME_BYTES: usize = 512;
/// The most path pieces one sample may hold: a real sample has a few thousand.
const MAX_SEGMENTS: usize = 60_000;
/// How long a sample may take to draw before it is given up.
const DEADLINE: Duration = Duration::from_secs(2);
/// The sample's size in pixels: twice what the preview shows, so it stays sharp on dense screens.
pub const WIDTH: u32 = 1280;
const MARGIN: f32 = 32.;

/// What a font's tables say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontInfo {
    /// The family name ("Inter").
    pub family: Option<String>,
    /// The style ("Bold Italic").
    pub style: Option<String>,
    pub glyphs: Option<u16>,
    /// How many fonts the file holds, when it is a collection.
    pub fonts: Option<u32>,
}

/// The container `head` starts with; the plain TrueType mark is four common bytes, so it also
/// needs a believable table count. Pure.
pub fn sniff(head: &[u8]) -> Option<FontFormat> {
    match head.get(..4)? {
        b"OTTO" => Some(FontFormat::OpenType),
        b"ttcf" => Some(FontFormat::Collection),
        b"wOFF" => Some(FontFormat::Woff),
        b"wOF2" => Some(FontFormat::Woff2),
        [0, 1, 0, 0] | b"true" => {
            let tables = u16::from_be_bytes([*head.get(4)?, *head.get(5)?]);
            (4..=128).contains(&tables).then_some(FontFormat::TrueType)
        }
        _ => None,
    }
}

/// The first readable name with one of `ids`, tried in order.
fn name(face: &Face, ids: [u16; 2]) -> Option<String> {
    let names = face.names();
    ids.into_iter().find_map(|id| {
        (0..names.len().min(MAX_NAMES)).find_map(|i| {
            let n = names.get(i)?;
            if n.name_id != id || !n.is_unicode() || n.name.len() > MAX_NAME_BYTES {
                return None;
            }
            let text: String = n.to_string()?.chars().filter(|c| !c.is_control()).collect();
            let text = text.trim();
            (!text.is_empty()).then(|| text.to_string())
        })
    })
}

/// The summary of a whole font file. Pure.
pub fn summarize(format: FontFormat, bytes: &[u8]) -> FontInfo {
    if matches!(format, FontFormat::Woff | FontFormat::Woff2) {
        return FontInfo::default();
    }
    let Ok(face) = Face::parse(bytes, 0) else {
        return FontInfo::default();
    };
    FontInfo {
        family: name(&face, [name_id::TYPOGRAPHIC_FAMILY, name_id::FAMILY]),
        style: name(&face, [name_id::TYPOGRAPHIC_SUBFAMILY, name_id::SUBFAMILY]),
        glyphs: Some(face.number_of_glyphs()),
        fonts: ttf_parser::fonts_in_collection(bytes),
    }
}

/// A drawn sample: its size in pixels and the SVG picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    pub width: u32,
    pub height: u32,
    pub svg: Vec<u8>,
}

/// One glyph's outline written as SVG path data, scaled and moved to its place on the page
/// (fonts measure up from the baseline, SVG down from the top).
struct Pen<'a> {
    out: &'a mut String,
    left: &'a mut usize,
    x: f32,
    baseline: f32,
    scale: f32,
}

impl Pen<'_> {
    fn put(&mut self, op: char, points: &[(f32, f32)]) {
        // A number a broken font made infinite would spoil the whole picture.
        if *self.left == 0 || points.iter().any(|(x, y)| !x.is_finite() || !y.is_finite()) {
            return;
        }
        *self.left -= 1;
        self.out.push(op);
        for (x, y) in points {
            let (x, y) = (self.x + x * self.scale, self.baseline - y * self.scale);
            let _ = write!(self.out, "{x:.1} {y:.1} ");
        }
    }
}

impl OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.put('M', &[(x, y)]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.put('L', &[(x, y)]);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.put('Q', &[(x1, y1), (x, y)]);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.put('C', &[(x1, y1), (x2, y2), (x, y)]);
    }
    fn close(&mut self) {
        self.put('Z', &[]);
    }
}

/// The lines of the sample and their sizes in pixels.
const LINES: [(&str, f32); 4] = [
    ("The quick brown fox jumps", 88.),
    ("over the lazy dog", 88.),
    ("ABCDEFGHIJKLMNOPQRSTUVWXYZ", 52.),
    ("abcdefghijklmnopqrstuvwxyz 0123456789", 52.),
];

/// The rows of glyphs to draw and their sizes: the sample's words, or, for a font without those
/// letters (icons, another script), its first glyphs that have a shape.
fn rows(face: &Face) -> Vec<(Vec<GlyphId>, f32)> {
    let letters = LINES[0].0.chars().filter(|c| c.is_alphabetic());
    let (have, all) = letters.fold((0, 0), |(h, a), c| {
        (h + usize::from(face.glyph_index(c).is_some()), a + 1)
    });
    if have * 2 > all {
        return LINES
            .iter()
            .map(|(text, size)| {
                // A letter the font lacks shows as the font's own "missing" box (glyph 0).
                let ids = text
                    .chars()
                    .map(|c| face.glyph_index(c).unwrap_or_default());
                (ids.collect(), *size)
            })
            .collect();
    }
    const PER_ROW: usize = 12;
    let ids: Vec<GlyphId> = (1..face.number_of_glyphs())
        .take(PER_ROW * 4)
        .map(GlyphId)
        .collect();
    ids.chunks(PER_ROW).map(|c| (c.to_vec(), 72.)).collect()
}

/// Draws the sample; `None` when the file is not a font this can draw or has no shapes. Pure,
/// but only the caps on what is written bound it: see [`sample`].
fn draw(bytes: &[u8]) -> Option<Sample> {
    let face = Face::parse(bytes, 0).ok()?;
    let em = f32::from(face.units_per_em()).max(1.);
    let mut path = String::new();
    let mut left = MAX_SEGMENTS;
    let mut y = MARGIN;
    for (ids, size) in rows(&face) {
        let advance = |id: GlyphId| f32::from(face.glyph_hor_advance(id).unwrap_or(0)) / em * size;
        // A wide font's line is shrunk to the page rather than cut off.
        let wide: f32 = ids.iter().map(|&id| advance(id)).sum();
        let shrink = ((WIDTH as f32 - 2. * MARGIN) / wide.max(1.)).min(1.);
        let mut x = MARGIN;
        y += size;
        for id in ids {
            let mut pen = Pen {
                out: &mut path,
                left: &mut left,
                x,
                baseline: y,
                scale: size * shrink / em,
            };
            face.outline_glyph(id, &mut pen);
            x += advance(id) * shrink;
        }
        y += size * 0.45;
    }
    if path.is_empty() {
        return None;
    }
    let height = (y + MARGIN).ceil() as u32;
    // The colours are the page's, not the theme's: a sample is a picture, dark on white in both.
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{WIDTH}\" height=\"{height}\">\
         <rect width=\"100%\" height=\"100%\" fill=\"#fff\"/><path fill=\"#1a1a1a\" d=\"{path}\"/></svg>"
    );
    Some(Sample {
        width: WIDTH,
        height,
        svg: svg.into_bytes(),
    })
}

/// How many fonts given up at their deadline are still being worked on. A thread cannot be
/// stopped from outside, so no other sample starts until they end: a repository full of such
/// fonts keeps a core busy, never all of them.
static STUCK: AtomicUsize = AtomicUsize::new(0);

/// Draws the sample of a whole font file within [`DEADLINE`]; `None` when it cannot. Blocks: call
/// it off the UI thread.
pub fn sample(bytes: &[u8]) -> Option<Sample> {
    let bytes = bytes.to_vec();
    within(DEADLINE, &STUCK, move || draw(&bytes))
}

/// Where one piece of work and the caller waiting for it stand.
#[derive(PartialEq)]
enum Wait {
    Working,
    Done,
    GivenUp,
}

/// Runs `work` on its own thread and waits at most `limit` for it, counting it in `stuck` from
/// when it is given up until it ends.
fn within<T: Send + 'static>(
    limit: Duration,
    stuck: &'static AtomicUsize,
    work: impl FnOnce() -> Option<T> + Send + 'static,
) -> Option<T> {
    if stuck.load(Ordering::Acquire) > 0 {
        return None;
    }
    // The lock settles which came first, the deadline or the end of the work.
    let state = Arc::new(Mutex::new(Wait::Working));
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("font sample".into())
        .spawn({
            let state = state.clone();
            move || {
                let out = work();
                let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
                if *state == Wait::GivenUp {
                    stuck.fetch_sub(1, Ordering::Release);
                } else {
                    *state = Wait::Done;
                    let _ = tx.send(out);
                }
            }
        })
        .ok()?;
    match rx.recv_timeout(limit) {
        Ok(out) => out,
        Err(mpsc::RecvTimeoutError::Disconnected) => None,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
            if *state == Wait::Done {
                return rx.recv().ok().flatten();
            }
            *state = Wait::GivenUp;
            stuck.fetch_add(1, Ordering::Release);
            None
        }
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    /// A small TrueType font of our own making: `glyphs` glyphs after the empty first one, each a
    /// square `side` units wide on a 1000-unit em, for the letters from `a` on, with `family` and
    /// `style` as its names.
    pub fn ttf(family: &str, style: &str, glyphs: u16, side: i16) -> Vec<u8> {
        let mut square = Vec::new();
        let push = |v: &mut Vec<u8>, n: i16| v.extend_from_slice(&n.to_be_bytes());
        for n in [1, 0, 0, side, side, 3, 0] {
            push(&mut square, n); // one contour, its box, its last point, no instructions
        }
        square.extend_from_slice(&[1; 4]); // four points on the line, two-byte steps
        for n in [0, 0, side, 0, 0, side, 0, -side] {
            push(&mut square, n);
        }
        font(family, style, &vec![square; usize::from(glyphs)])
    }

    /// A font whose glyph `n` is made of glyph `n - 1` many times over: 60 to the power of 25
    /// pieces from a few kilobytes.
    pub fn bomb() -> Vec<u8> {
        let mut glyphs = Vec::new();
        for n in 0u16..26 {
            let mut g = Vec::new();
            for v in [-1i16, 0, 0, 1, 1] {
                g.extend_from_slice(&v.to_be_bytes());
            }
            for part in 0..60 {
                let more = if part < 59 { 0x20u16 } else { 0 };
                g.extend_from_slice(&(more | 2).to_be_bytes());
                g.extend_from_slice(&n.to_be_bytes());
                g.extend_from_slice(&[0, 0]);
            }
            glyphs.push(g);
        }
        // The chain ends at the empty glyph 0, inside the parser's depth limit of 32.
        font("Bomb", "Regular", &glyphs)
    }

    fn font(family: &str, style: &str, glyphs: &[Vec<u8>]) -> Vec<u8> {
        let be = |v: &[u16]| -> Vec<u8> { v.iter().flat_map(|n| n.to_be_bytes()).collect() };
        let count = glyphs.len() as u16 + 1;
        let mut glyf = Vec::new();
        let mut loca = vec![0u32, 0];
        for g in glyphs {
            glyf.extend_from_slice(g);
            glyf.resize(glyf.len().next_multiple_of(4), 0);
            loca.push(glyf.len() as u32);
        }
        let mut head = vec![0u8; 54];
        head[..4].copy_from_slice(&[0, 1, 0, 0]);
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        head[50..52].copy_from_slice(&1u16.to_be_bytes()); // long offsets
        let mut hhea = vec![0u8; 36];
        hhea[..4].copy_from_slice(&[0, 1, 0, 0]);
        hhea[4..6].copy_from_slice(&800i16.to_be_bytes());
        hhea[6..8].copy_from_slice(&(-200i16).to_be_bytes());
        hhea[34..36].copy_from_slice(&count.to_be_bytes());
        let mut maxp = vec![0u8; 32];
        maxp[..4].copy_from_slice(&[0, 1, 0, 0]);
        maxp[4..6].copy_from_slice(&count.to_be_bytes());
        let hmtx = be(&[600, 0]).repeat(usize::from(count));
        // One range: the letters from `a`, as many as there are glyphs for, to glyph 1 on.
        let last = 0x60 + (count - 1).min(26);
        let cmap = be(&[
            0,
            1,
            3,
            1,
            0,
            12,
            4,
            32,
            0,
            4,
            4,
            1,
            0,
            last,
            0xFFFF,
            0,
            0x61,
            0xFFFF,
            1u16.wrapping_sub(0x61),
            1,
            0,
            0,
        ]);
        let text = |s: &str| be(&s.encode_utf16().collect::<Vec<_>>());
        let (f, s) = (text(family), text(style));
        let mut name = be(&[0, 2, 30]);
        name.extend(be(&[3, 1, 0x409, 1, f.len() as u16, 0]));
        name.extend(be(&[3, 1, 0x409, 2, s.len() as u16, f.len() as u16]));
        name.extend([f, s].concat());
        let loca: Vec<u8> = loca.iter().flat_map(|n| n.to_be_bytes()).collect();
        let tables: [(&[u8; 4], Vec<u8>); 8] = [
            (b"cmap", cmap),
            (b"glyf", glyf),
            (b"head", head),
            (b"hhea", hhea),
            (b"hmtx", hmtx),
            (b"loca", loca),
            (b"maxp", maxp),
            (b"name", name),
        ];
        let mut out = be(&[1, 0, tables.len() as u16, 0, 0, 0]);
        let mut at = out.len() + 16 * tables.len();
        let mut body = Vec::new();
        for (tag, data) in &tables {
            out.extend_from_slice(*tag);
            out.extend_from_slice(&[0; 4]);
            out.extend_from_slice(&(at as u32).to_be_bytes());
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            body.extend_from_slice(data);
            body.resize(body.len().next_multiple_of(4), 0);
            at = 12 + 16 * tables.len() + body.len();
        }
        out.extend(body);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containers_are_told_apart_by_their_first_bytes() {
        assert_eq!(sniff(b"OTTO\0\x0c"), Some(FontFormat::OpenType));
        assert_eq!(sniff(b"ttcf\0\x01"), Some(FontFormat::Collection));
        assert_eq!(sniff(b"wOFF"), Some(FontFormat::Woff));
        assert_eq!(sniff(b"wOF2"), Some(FontFormat::Woff2));
        assert_eq!(sniff(&[0, 1, 0, 0, 0, 14]), Some(FontFormat::TrueType));
        // An Access database starts with the same four bytes.
        assert_eq!(sniff(b"\0\x01\0\0Standard Jet DB"), None);
        assert_eq!(sniff(b"\0\x01"), None);
    }

    #[test]
    fn names_style_and_glyph_count() {
        let info = summarize(
            FontFormat::TrueType,
            &fixtures::ttf("Boxy", "Bold", 26, 500),
        );
        assert_eq!(info.family.as_deref(), Some("Boxy"));
        assert_eq!(info.style.as_deref(), Some("Bold"));
        assert_eq!((info.glyphs, info.fonts), (Some(27), None));
        assert_eq!(
            summarize(FontFormat::Woff2, b"wOF2...."),
            FontInfo::default()
        );
    }

    #[test]
    fn a_sample_is_drawn_from_the_outlines_and_follows_a_change() {
        let small = sample(&fixtures::ttf("Boxy", "Regular", 26, 300)).expect("drawn");
        let large = sample(&fixtures::ttf("Boxy", "Regular", 26, 500)).expect("drawn");
        assert_eq!((small.width, small.height), (large.width, large.height));
        assert_ne!(small.svg, large.svg);
        let svg = String::from_utf8(small.svg).unwrap();
        assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
        // Every lower-case letter of the four lines is one square.
        let squares = LINES[..]
            .iter()
            .flat_map(|l| l.0.chars())
            .filter(char::is_ascii_lowercase)
            .count();
        assert_eq!(svg.matches('M').count(), squares);
    }

    #[test]
    fn a_font_without_letters_shows_its_first_glyphs() {
        // Three letters of the alphabet are too few to write the sample with.
        let s = sample(&fixtures::ttf("Icons", "Regular", 3, 500)).expect("drawn");
        assert_eq!(String::from_utf8(s.svg).unwrap().matches('M').count(), 3);
    }

    #[test]
    fn broken_fonts_give_nothing_and_never_panic() {
        let full = fixtures::ttf("Boxy", "Bold", 26, 500);
        for n in 0..full.len() {
            let cut = &full[..n];
            let _ = summarize(FontFormat::TrueType, cut);
            let _ = draw(cut);
        }
        for at in 0..full.len() {
            for v in [0, 0x7F, 0xFF] {
                let mut b = full.clone();
                b[at] = v;
                let _ = summarize(FontFormat::TrueType, &b);
                let _ = draw(&b);
            }
        }
        assert_eq!(draw(b"not a font"), None);
    }

    #[test]
    fn a_glyph_bomb_is_given_up_and_holds_back_the_next() {
        static HELD: AtomicUsize = AtomicUsize::new(0);
        let bomb = fixtures::bomb();
        let start = std::time::Instant::now();
        let out = within(Duration::from_millis(200), &HELD, move || draw(&bomb));
        assert_eq!(out, None);
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(HELD.load(Ordering::Acquire), 1);
        assert_eq!(within(DEADLINE, &HELD, || Some(1)), None, "one at a time");
    }

    #[test]
    fn work_that_ends_late_frees_its_place() {
        static LATE: AtomicUsize = AtomicUsize::new(0);
        let (go, wait) = mpsc::channel::<()>();
        let out = within(Duration::from_millis(20), &LATE, move || wait.recv().ok());
        assert_eq!(out, None);
        assert_eq!(LATE.load(Ordering::Acquire), 1);
        go.send(()).unwrap();
        while LATE.load(Ordering::Acquire) > 0 {
            std::thread::yield_now();
        }
        assert_eq!(within(DEADLINE, &LATE, || Some(1)), Some(1));
    }
}
