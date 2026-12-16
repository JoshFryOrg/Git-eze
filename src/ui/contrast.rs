//! WCAG contrast checks for every theme in `assets/themes/git-eze.json`: text at 4.5:1 (AA),
//! icons, focus rings, graph lanes and status colours at 3:1 (non-text, WCAG 1.4.11). The
//! generator (`generate.py`) checks the palettes as it writes; this test holds the shipped file
//! to the same bar, so a hand edit or a new token pair cannot slip under it.

/// sRGB `#rrggbb` or `#rrggbbaa` into (r, g, b, a) in 0..1.
pub fn parse_hex(h: &str) -> Option<[f64; 4]> {
    let h = h.trim_start_matches('#');
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    let a = if h.len() == 8 { byte(6)? } else { 255 };
    Some([
        f64::from(byte(0)?) / 255.,
        f64::from(byte(2)?) / 255.,
        f64::from(byte(4)?) / 255.,
        f64::from(a) / 255.,
    ])
}

/// `top` painted over the opaque `under`.
pub fn over(top: [f64; 4], under: [f64; 4]) -> [f64; 4] {
    let a = top[3];
    [
        top[0] * a + under[0] * (1. - a),
        top[1] * a + under[1] * (1. - a),
        top[2] * a + under[2] * (1. - a),
        1.,
    ]
}

/// WCAG relative luminance.
pub fn luminance(c: [f64; 4]) -> f64 {
    let f = |v: f64| {
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

/// The WCAG contrast ratio of two opaque colours (1 to 21).
pub fn ratio(a: [f64; 4], b: [f64; 4]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_formula_matches_wcag() {
        let black = parse_hex("#000000").unwrap();
        let white = parse_hex("#ffffff").unwrap();
        assert!((ratio(black, white) - 21.).abs() < 0.01);
        assert!((ratio(white, white) - 1.).abs() < 0.01);
        let half = over(parse_hex("#00000080").unwrap(), white);
        assert!((half[0] - 0.498).abs() < 0.01);
    }

    /// Text tokens on the surfaces they are drawn on: 4.5:1.
    const TEXT: &[(&str, &str)] = &[
        ("foreground", "background"),
        ("foreground", "muted.background"),
        ("foreground", "list.hover.background"),
        ("foreground", "list.active.background"),
        ("foreground", "list.head.background"),
        ("foreground", "selection.background"),
        ("muted.foreground", "background"),
        ("muted.foreground", "muted.background"),
        ("muted.foreground", "list.head.background"),
        ("muted.foreground", "list.active.background"),
        ("popover.foreground", "popover.background"),
        ("primary.foreground", "primary.background"),
        ("secondary.foreground", "secondary.background"),
        ("accent.foreground", "accent.background"),
        ("sidebar.foreground", "sidebar.background"),
        ("tab.foreground", "tab_bar.background"),
        ("tab.active.foreground", "tab.active.background"),
        ("table.head.foreground", "background"),
        ("link", "background"),
        ("list.highlight.foreground", "background"),
        ("danger.foreground", "danger.background"),
        ("success.foreground", "success.background"),
        ("warning.foreground", "warning.background"),
        ("info.foreground", "info.background"),
    ];

    /// Icons, rings and status colours used as marks (diff added/removed, graph): 3:1.
    const MARKS: &[(&str, &str)] = &[
        ("ring", "background"),
        ("list.active.border", "background"),
        ("base.red", "background"),
        ("base.green", "background"),
        ("base.yellow", "background"),
        ("base.blue", "background"),
        ("danger.background", "background"),
        ("success.background", "background"),
        ("warning.background", "background"),
        ("info.background", "background"),
        // A text field's outline is its only edge, and the scrollbar thumb its only shape.
        ("input.border", "background"),
        ("scrollbar.thumb.background", "background"),
    ];

    /// Every colour token the app's own code reads off the theme (`theme.<field>` in `src/ui`
    /// and `src/app`), by its key in the theme file. gpui-kit's components read the rest.
    const READ: &[&str] = &[
        "background",
        "foreground",
        "border",
        "link",
        "ring",
        "overlay",
        "drag.border",
        "muted.background",
        "muted.foreground",
        "popover.background",
        "primary.background",
        "primary.foreground",
        "secondary.background",
        "secondary.hover.background",
        "secondary.active.background",
        "sidebar.background",
        "sidebar.border",
        "title_bar.background",
        "list.active.background",
        "list.hover.background",
        "danger.background",
        "success.background",
        "warning.background",
        "info.background",
        "base.red",
        "base.green",
        "base.blue",
        "base.yellow",
        "base.magenta",
    ];

    /// The four themes are all there, gpui-kit's theme schema reads the file, and each theme
    /// defines every token the app reads and every token any other theme defines, as a colour.
    #[test]
    fn all_four_themes_define_every_token_the_app_reads() {
        let set: gpui_kit::component::ThemeSet =
            serde_json::from_str(crate::ui::app_state::THEMES).expect("gpui-kit reads the themes");
        let names: Vec<String> = set.themes.iter().map(|t| t.name.to_string()).collect();
        for want in ["Git-eze Dark", "Git-eze Light", "Midnight", "Paper"] {
            assert!(names.iter().any(|n| n == want), "{want} missing: {names:?}");
        }
        let json: serde_json::Value =
            serde_json::from_str(crate::ui::app_state::THEMES).expect("themes parse");
        let themes = json["themes"].as_array().expect("themes");
        let all: std::collections::BTreeSet<&str> = themes
            .iter()
            .flat_map(|t| t["colors"].as_object().expect("colors").keys())
            .map(String::as_str)
            .chain(READ.iter().copied())
            .collect();
        let mut gaps = Vec::new();
        for t in themes {
            let name = t["name"].as_str().unwrap_or("?");
            for key in &all {
                match t["colors"][*key].as_str() {
                    Some(v) if parse_hex(v).is_some() => {}
                    Some(v) => gaps.push(format!("{name}: {key} = {v:?} is not a colour")),
                    None => gaps.push(format!("{name}: {key} missing")),
                }
            }
            let lanes = t["lanes"].as_array().map_or(0, Vec::len);
            if lanes == 0 {
                gaps.push(format!("{name}: no graph lanes"));
            }
        }
        assert!(gaps.is_empty(), "theme gaps:\n{}", gaps.join("\n"));
    }

    #[test]
    fn every_theme_meets_wcag_aa() {
        let json: serde_json::Value =
            serde_json::from_str(crate::ui::app_state::THEMES).expect("themes parse");
        let mut low = Vec::new();
        for t in json["themes"].as_array().expect("themes") {
            let name = t["name"].as_str().unwrap_or("?");
            let colors = &t["colors"];
            let get = |k: &str| colors[k].as_str().and_then(parse_hex);
            let bg = get("background").expect("background");
            let solid = |k: &str| get(k).map(|c| over(c, bg));
            let mut check = |pairs: &[(&str, &str)], need: f64| {
                for (fg, on) in pairs {
                    let (Some(f), Some(b)) = (get(fg), solid(on)) else {
                        low.push(format!("{name}: {fg} or {on} missing"));
                        continue;
                    };
                    let r = ratio(over(f, b), b);
                    if r < need {
                        low.push(format!("{name}: {fg} on {on} is {r:.2}, needs {need}"));
                    }
                }
            };
            check(TEXT, 4.5);
            check(MARKS, 3.0);
            // Diff lines: text on the added and removed washes (`diff_view`, 14% over the page).
            for wash in ["success.background", "danger.background"] {
                if let (Some(w), Some(f)) = (get(wash), get("foreground")) {
                    let b = over([w[0], w[1], w[2], 0.14], bg);
                    let r = ratio(f, b);
                    if r < 4.5 {
                        low.push(format!(
                            "{name}: foreground on the {wash} diff wash is {r:.2}"
                        ));
                    }
                }
            }
            for lane in t["lanes"].as_array().into_iter().flatten() {
                let c = lane.as_str().and_then(parse_hex).expect("lane colour");
                let r = ratio(c, bg);
                if r < 3.0 {
                    low.push(format!("{name}: lane {lane} is {r:.2}, needs 3"));
                }
            }
        }
        assert!(
            low.is_empty(),
            "contrast below WCAG AA:\n{}",
            low.join("\n")
        );
    }
}
