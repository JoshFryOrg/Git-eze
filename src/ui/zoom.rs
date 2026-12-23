//! The interface zoom. Every fixed length in `src/ui` goes through [`px`], which multiplies it by
//! the zoom; lengths in rems already follow it (the theme's font size, which sets the rem, is
//! scaled too, in `app_state`). Layout maths (`layout.rs`, column widths, breakpoints) works in
//! unzoomed pixels: a window width or a pointer position is turned into them with [`unzoom`].

use std::sync::atomic::{AtomicU32, Ordering};

/// The zoom steps, in percent (maintainer, 2026-12-15).
pub const STEPS: [u32; 13] = [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300];

static PERCENT: AtomicU32 = AtomicU32::new(100);

/// Sets the zoom every window draws at (called when the settings are applied).
pub fn set(percent: u32) {
    PERCENT.store(percent, Ordering::Relaxed);
}

/// The zoom as a factor (1.0 at 100%).
pub fn factor() -> f32 {
    PERCENT.load(Ordering::Relaxed) as f32 / 100.
}

/// A fixed length at the current zoom. Shadows `gpui::px` in every UI module.
pub fn px(v: f32) -> gpui_kit::Pixels {
    gpui_kit::px(v * factor())
}

/// A real (zoomed) pixel length in the unzoomed pixels the layout works in.
pub fn unzoom(v: gpui_kit::Pixels) -> f32 {
    f32::from(v) / factor()
}

/// The next step up (`up`) or down from `current`; an off-list value goes to its neighbour.
pub fn step(current: u32, up: bool) -> u32 {
    if up {
        STEPS
            .iter()
            .copied()
            .find(|&s| s > current)
            .unwrap_or(STEPS[STEPS.len() - 1])
    } else {
        STEPS
            .iter()
            .rev()
            .copied()
            .find(|&s| s < current)
            .unwrap_or(STEPS[0])
    }
}

#[cfg(test)]
mod tests {
    use super::{STEPS, step};

    #[test]
    fn zoom_steps_go_through_the_list_and_stop_at_its_ends() {
        assert_eq!(step(100, true), 110);
        assert_eq!(step(100, false), 90);
        assert_eq!(step(110, true), 125);
        assert_eq!(step(50, false), 50);
        assert_eq!(step(300, true), 300);
        assert_eq!(step(105, true), 110);
        assert_eq!(step(105, false), 100);
        for w in STEPS.windows(2) {
            assert_eq!(step(w[0], true), w[1]);
            assert_eq!(step(w[1], false), w[0]);
        }
    }

    /// Every fixed length in the UI goes through `zoom::px`: a module that writes `px(` must import
    /// it, so the glob-imported `gpui::px` (which ignores the zoom) is never the one called.
    #[test]
    fn every_ui_module_that_uses_px_takes_the_zoomed_one() {
        let skip = [
            "zoom.rs",
            "app_state.rs",
            "autoscroll.rs",
            "cursor_scan.rs",
            // The consistency scan: `px(` appears only in its patterns and fixtures.
            "scan.rs",
            "size.rs",
            // UI tests: pointer positions and scroll geometry are gpui's own window pixels.
            "ui_tests.rs",
            "ui_tests_drag.rs",
        ];
        let mut bad = Vec::new();
        for entry in walk(std::path::Path::new("src/ui")) {
            let name = entry.file_name().unwrap().to_string_lossy().to_string();
            if skip.contains(&name.as_str()) {
                continue;
            }
            let text = std::fs::read_to_string(&entry).unwrap();
            let uses = text
                .lines()
                .any(|l| !l.trim_start().starts_with("//") && l.contains("px("));
            if uses && !text.contains("use crate::ui::zoom::px;") {
                bad.push(entry.display().to_string());
            }
        }
        assert!(bad.is_empty(), "modules using gpui's px: {bad:?}");
    }

    fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
        out
    }
}
