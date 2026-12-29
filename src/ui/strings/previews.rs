//! The words of the file previews' page strip and fonts (`ui::tab::file_preview`).

use super::Text;
use crate::msg;

use crate::app::file_preview::font::{FontFormat, FontInfo};
use crate::app::file_preview::pdf_render::PageChange;

pub const FP_NOT_DRAWN: Text = Text::new("fp-not-drawn");
pub const FP_PAGES_SAME: Text = Text::new("fp-pages-same");
pub const FP_PAGE_TIP: Text = Text::new("fp-page-tip");

/// A page's button in the strip: "Page 2, changed". Nothing is added when there is one version.
pub fn fp_page(n: usize, change: Option<PageChange>) -> String {
    match change {
        None | Some(PageChange::Unknown) => msg!("fp-page", n),
        Some(PageChange::Same) => msg!("fp-page-same", n),
        Some(PageChange::Changed) => msg!("fp-page-changed", n),
        Some(PageChange::Added) => msg!("fp-page-added", n),
        Some(PageChange::Removed) => msg!("fp-page-removed", n),
    }
}

/// The line under the strip when a version has more pages than are drawn.
pub fn fp_first_pages(shown: usize, total: usize) -> String {
    msg!("fp-first-pages", shown, total)
}

pub fn fp_font_kind(f: FontFormat) -> &'static str {
    match f {
        FontFormat::TrueType => Text::new("fp-font-kind-truetype-font").get(),
        FontFormat::OpenType => Text::new("fp-font-kind-opentype-font").get(),
        FontFormat::Collection => Text::new("fp-font-kind-font-collection").get(),
        FontFormat::Woff => Text::new("fp-font-kind-woff-web-font").get(),
        FontFormat::Woff2 => Text::new("fp-font-kind-woff2-web-font").get(),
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
        parts.push(msg!("fp-font-name", name = name.join(" ")));
    }
    if let Some(n) = f.fonts.filter(|&n| n > 1) {
        parts.push(msg!("fp-fonts", n));
    }
    if let Some(n) = f.glyphs {
        parts.push(msg!("fp-glyphs", n));
    }
    parts
}
