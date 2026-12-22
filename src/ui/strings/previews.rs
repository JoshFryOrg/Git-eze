//! The words of the file previews' page strip and fonts (`ui::tab::file_preview`).

use crate::app::file_preview::font::{FontFormat, FontInfo};
use crate::app::file_preview::pdf_render::PageChange;

pub const FP_NOT_DRAWN: &str = "This picture can't be shown.";
pub const FP_PAGES_SAME: &str = "These pages look the same in both versions.";
pub const FP_PAGE_TIP: &str = "Show this page of both versions";

/// A page's button in the strip: "Page 2, changed". Nothing is added when there is one version.
pub fn fp_page(n: usize, change: Option<PageChange>) -> String {
    let word = match change {
        None | Some(PageChange::Unknown) => return format!("Page {n}"),
        Some(PageChange::Same) => "same",
        Some(PageChange::Changed) => "changed",
        Some(PageChange::Added) => "added",
        Some(PageChange::Removed) => "removed",
    };
    format!("Page {n}, {word}")
}

/// The line under the strip when a version has more pages than are drawn.
pub fn fp_first_pages(shown: usize, total: usize) -> String {
    if shown == 1 {
        format!("Only the first of {total} pages is shown.")
    } else {
        format!("Only the first {shown} of {total} pages are shown.")
    }
}

pub fn fp_font_kind(f: FontFormat) -> &'static str {
    match f {
        FontFormat::TrueType => "TrueType font",
        FontFormat::OpenType => "OpenType font",
        FontFormat::Collection => "Font collection",
        FontFormat::Woff => "WOFF web font",
        FontFormat::Woff2 => "WOFF2 web font",
    }
}

/// What a font's tables say, for its summary line: its name and style, glyphs, and fonts.
pub fn fp_font(f: &FontInfo) -> Vec<String> {
    let mut parts = Vec::new();
    let name: Vec<&str> = [&f.family, &f.style]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect();
    if !name.is_empty() {
        parts.push(format!("“{}”", name.join(" ")));
    }
    if let Some(n) = f.fonts.filter(|&n| n > 1) {
        parts.push(format!("{n} fonts, the first shown"));
    }
    match f.glyphs {
        Some(1) => parts.push("1 glyph".into()),
        Some(n) => parts.push(format!("{n} glyphs")),
        None => {}
    }
    parts
}
