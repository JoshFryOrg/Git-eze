//! A PDF's first pages drawn as pictures, through the PDFium library shipped beside the
//! executable (`pdfium.dll`, `libpdfium.so`, `libpdfium.dylib`; the release packages put it
//! there). Loaded at run time on first use, so a build without the library (a local dev build)
//! still runs and the preview falls back to the page-count summary (`pdf::summarize`).
//! Runs off the UI thread; PDFium is bound once for the whole process.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use pdfium_render::prelude::{PdfPage, PdfRenderConfig, Pdfium, PdfiumError};

/// The longest side of a drawn page, in pixels: enough for the preview, small in memory.
pub const MAX_SIDE: u16 = 1200;

/// The longest side of a page's small picture, in pixels: twice what the page strip shows.
pub const THUMB_SIDE: u16 = 160;

/// The most pages drawn of one file.
pub const MAX_PAGES: usize = 5;

/// How long the pages of one file may take: past it no further page is started, so a heavy
/// document shows fewer pages rather than nothing for a long time.
const BUDGET: Duration = Duration::from_secs(5);

/// The first pages of a document, drawn, and how many it has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pages {
    pub pages: Vec<Page>,
    pub total: usize,
}

/// How one page of the newer version compares with the same page of the older.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageChange {
    Same,
    Changed,
    Added,
    Removed,
    /// One version has this page but it was not drawn in time.
    Unknown,
}

/// How each drawn page of two versions compares, by what it looks like: page by page, so a page
/// put in at the start moves every later one. Pure.
pub fn compare(old: &Pages, new: &Pages) -> Vec<PageChange> {
    (0..old.pages.len().max(new.pages.len()))
        .map(|i| match (old.pages.get(i), new.pages.get(i)) {
            (Some(a), Some(b)) if a.full == b.full => PageChange::Same,
            (Some(_), Some(_)) => PageChange::Changed,
            (None, _) if i >= old.total => PageChange::Added,
            (_, None) if i >= new.total => PageChange::Removed,
            _ => PageChange::Unknown,
        })
        .collect()
}

/// A page drawn for reading and small for the page strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub full: Bitmap,
    pub thumb: Bitmap,
}

/// A drawn picture: its size in pixels and its BMP bytes (which gpui draws).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub bmp: Vec<u8>,
}

/// Why a page was not drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    /// No PDFium library beside the executable (or it would not load): show the summary.
    NoLibrary,
    /// PDFium could not open or draw the file.
    Failed(String),
}

/// Where the library is looked for: beside the running executable.
pub fn library_beside_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(Pdfium::pdfium_platform_library_name_at_path(exe.parent()?))
}

/// The process's one PDFium, bound on first use from `lib`; `None` when it would not load.
/// Behind a lock: PDFium itself is not reentrant.
fn pdfium(lib: &Path) -> Option<&'static Mutex<Pdfium>> {
    static PDFIUM: OnceLock<Option<Mutex<Pdfium>>> = OnceLock::new();
    PDFIUM
        .get_or_init(|| {
            if !lib.is_file() {
                return None;
            }
            match Pdfium::bind_to_library(lib) {
                Ok(b) => Some(Mutex::new(Pdfium::new(b))),
                Err(e) => {
                    tracing::warn!("PDFium at {} did not load: {e}", lib.display());
                    None
                }
            }
        })
        .as_ref()
}

/// Draws the first [`MAX_PAGES`] pages of the PDF in `bytes` with the library beside the
/// executable.
pub fn first_pages(bytes: &[u8]) -> Result<Pages, RenderError> {
    let lib = library_beside_exe().ok_or(RenderError::NoLibrary)?;
    first_pages_with(&lib, bytes, BUDGET)
}

/// Draws the first pages with the library at `lib` (bound once per process: a later `lib` is
/// ignored), starting none after `budget`. The first page must draw; a later one that will not
/// ends the list there.
pub fn first_pages_with(lib: &Path, bytes: &[u8], budget: Duration) -> Result<Pages, RenderError> {
    let lock = pdfium(lib).ok_or(RenderError::NoLibrary)?;
    let pdfium = lock
        .lock()
        .map_err(|e| RenderError::Failed(e.to_string()))?;
    let start = Instant::now();
    let doc = pdfium.load_pdf_from_byte_slice(bytes, None).map_err(fail)?;
    let mut pages = Vec::new();
    for index in doc.pages().as_range().take(MAX_PAGES) {
        if !pages.is_empty() && start.elapsed() >= budget {
            break;
        }
        let drawn = doc.pages().get(index).map_err(fail).and_then(|page| {
            Ok(Page {
                full: draw(&page, MAX_SIDE)?,
                thumb: draw(&page, THUMB_SIDE)?,
            })
        });
        match drawn {
            Ok(p) => pages.push(p),
            Err(e) if pages.is_empty() => return Err(e),
            Err(_) => break,
        }
    }
    if pages.is_empty() {
        return Err(RenderError::Failed("no pages".into()));
    }
    let total = usize::try_from(doc.pages().len()).unwrap_or(pages.len());
    Ok(Pages { pages, total })
}

fn fail(e: PdfiumError) -> RenderError {
    RenderError::Failed(e.to_string())
}

/// One page drawn within `side` by `side` pixels.
fn draw(page: &PdfPage, side: u16) -> Result<Bitmap, RenderError> {
    let config = PdfRenderConfig::new()
        .set_maximum_width(i32::from(side))
        .set_maximum_height(i32::from(side));
    let bitmap = page.render_with_config(&config).map_err(fail)?;
    let (width, height) = (bitmap.width() as u32, bitmap.height() as u32);
    let bmp = rgba_to_bmp(width, height, &bitmap.as_rgba_bytes())
        .ok_or_else(|| RenderError::Failed("unexpected bitmap size".into()))?;
    Ok(Bitmap { width, height, bmp })
}

/// A 32-bit top-down BMP of `width` by `height` RGBA pixels; `None` when the buffer is not
/// exactly that size. Pure.
pub fn rgba_to_bmp(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let pixels = (width as usize).checked_mul(height as usize)?;
    if width == 0 || height == 0 || rgba.len() != pixels.checked_mul(4)? {
        return None;
    }
    let data = u32::try_from(rgba.len()).ok()?;
    const HEADER: u32 = 14 + 40;
    let mut out = Vec::with_capacity(HEADER as usize + rgba.len());
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(HEADER.checked_add(data)?).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&HEADER.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&i32::try_from(width).ok()?.to_le_bytes());
    // Negative height: rows top to bottom, as PDFium gives them.
    out.extend_from_slice(&(-i32::try_from(height).ok()?).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&data.to_le_bytes());
    out.extend_from_slice(&[0; 16]);
    for p in rgba.as_chunks::<4>().0 {
        out.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bmp_holds_the_pixels_top_down_in_bgra() {
        let bmp = rgba_to_bmp(2, 1, &[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        assert_eq!(&bmp[..2], b"BM");
        assert_eq!(bmp.len(), 54 + 8);
        assert_eq!(u32::from_le_bytes(bmp[2..6].try_into().unwrap()), 62);
        assert_eq!(i32::from_le_bytes(bmp[22..26].try_into().unwrap()), -1);
        assert_eq!(&bmp[54..], &[3, 2, 1, 4, 7, 6, 5, 8]);
        assert!(rgba_to_bmp(2, 2, &[0; 8]).is_none());
        assert!(rgba_to_bmp(0, 0, &[]).is_none());
    }

    #[test]
    fn no_library_means_the_summary() {
        let missing = Path::new("no-such-dir").join("pdfium.dll");
        // Only meaningful when nothing bound PDFium earlier in this test process.
        if std::env::var_os("GIT_EZE_TEST_PDFIUM").is_none() {
            assert_eq!(
                first_pages_with(&missing, b"%PDF-1.4", BUDGET),
                Err(RenderError::NoLibrary)
            );
        }
    }

    /// Draws real pages when `GIT_EZE_TEST_PDFIUM` names a downloaded PDFium library (CI and
    /// local proofs); skipped otherwise.
    #[test]
    fn draws_the_first_pages_with_a_real_library() {
        let Some(lib) = std::env::var_os("GIT_EZE_TEST_PDFIUM") else {
            return;
        };
        let lib = Path::new(&lib);
        let pdf = super::super::pdf::fixtures::pdf(7, "Plan");
        let drawn = first_pages_with(lib, &pdf, Duration::from_secs(60)).expect("drawn");
        assert_eq!((drawn.pages.len(), drawn.total), (MAX_PAGES, 7));
        for p in &drawn.pages {
            for (b, side) in [(&p.full, MAX_SIDE), (&p.thumb, THUMB_SIDE)] {
                assert!(b.width > 0 && b.height > 0);
                assert!(b.width.max(b.height) <= u32::from(side));
                assert_eq!(b.bmp.len(), 54 + (b.width * b.height * 4) as usize);
            }
        }
        // Out of time: the first page is still drawn, and no page is called removed.
        let short = first_pages_with(lib, &pdf, Duration::ZERO).expect("drawn");
        assert_eq!((short.pages.len(), short.total), (1, 7));
        assert_eq!(
            compare(&drawn, &short)[..2],
            [PageChange::Same, PageChange::Unknown]
        );
        assert!(first_pages_with(lib, b"%PDF-1.4 broken", BUDGET).is_err());
    }

    #[test]
    fn pages_are_compared_by_what_they_look_like() {
        let page = |shade: u8| {
            let b = Bitmap {
                width: 1,
                height: 1,
                bmp: vec![shade],
            };
            Page {
                full: b.clone(),
                thumb: b,
            }
        };
        let doc = |shades: &[u8]| Pages {
            pages: shades.iter().map(|&s| page(s)).collect(),
            total: shades.len(),
        };
        use PageChange::*;
        assert_eq!(
            compare(&doc(&[1, 2]), &doc(&[1, 3, 4])),
            [Same, Changed, Added]
        );
        assert_eq!(compare(&doc(&[1, 2]), &doc(&[1])), [Same, Removed]);
    }
}
