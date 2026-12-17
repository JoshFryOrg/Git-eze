//! A PDF's first page drawn as a picture, through the PDFium library shipped beside the
//! executable (`pdfium.dll`, `libpdfium.so`, `libpdfium.dylib`; the release packages put it
//! there). Loaded at run time on first use, so a build without the library (a local dev build)
//! still runs and the preview falls back to the page-count summary (`pdf::summarize`).
//! Runs off the UI thread; PDFium is bound once for the whole process.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use pdfium_render::prelude::{PdfRenderConfig, Pdfium};

/// The longest side of a drawn page, in pixels: enough for the preview, small in memory.
pub const MAX_SIDE: u16 = 1200;

/// A drawn page: its size in pixels and the picture as BMP bytes (which gpui draws).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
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

/// Draws the first page of the PDF in `bytes` with the library beside the executable.
pub fn first_page(bytes: &[u8]) -> Result<Page, RenderError> {
    let lib = library_beside_exe().ok_or(RenderError::NoLibrary)?;
    first_page_with(&lib, bytes)
}

/// Draws the first page with the library at `lib` (bound once per process: a later `lib` is
/// ignored).
pub fn first_page_with(lib: &Path, bytes: &[u8]) -> Result<Page, RenderError> {
    let lock = pdfium(lib).ok_or(RenderError::NoLibrary)?;
    let pdfium = lock
        .lock()
        .map_err(|e| RenderError::Failed(e.to_string()))?;
    let fail = |e: pdfium_render::prelude::PdfiumError| RenderError::Failed(e.to_string());
    let doc = pdfium.load_pdf_from_byte_slice(bytes, None).map_err(fail)?;
    let page = doc.pages().first().map_err(fail)?;
    let config = PdfRenderConfig::new()
        .set_maximum_width(i32::from(MAX_SIDE))
        .set_maximum_height(i32::from(MAX_SIDE));
    let bitmap = page.render_with_config(&config).map_err(fail)?;
    let (width, height) = (bitmap.width() as u32, bitmap.height() as u32);
    let rgba = bitmap.as_rgba_bytes();
    let bmp = rgba_to_bmp(width, height, &rgba)
        .ok_or_else(|| RenderError::Failed("unexpected bitmap size".into()))?;
    Ok(Page { width, height, bmp })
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
                first_page_with(&missing, b"%PDF-1.4"),
                Err(RenderError::NoLibrary)
            );
        }
    }

    /// Draws a real page when `GIT_EZE_TEST_PDFIUM` names a downloaded PDFium library (CI and
    /// local proofs); skipped otherwise.
    #[test]
    fn draws_the_first_page_with_a_real_library() {
        let Some(lib) = std::env::var_os("GIT_EZE_TEST_PDFIUM") else {
            return;
        };
        let pdf = super::super::pdf::fixtures::pdf(2, "Plan");
        let page = first_page_with(Path::new(&lib), &pdf).expect("drawn");
        assert!(page.width > 0 && page.height > 0);
        assert!(page.width.max(page.height) <= u32::from(MAX_SIDE));
        assert_eq!(page.bmp.len(), 54 + (page.width * page.height * 4) as usize);
    }
}
