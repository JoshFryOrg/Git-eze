//! Scan tests for "Consistent by default" (rulebook `ui.md`): views size buttons only through
//! `ui::button`, name icons only through `ui::icons`, give no control a fixed height and tint no
//! banner of their own; and the icon map gives each picture one meaning. Each check has a
//! negative control, a bad snippet it must catch, so a broken scanner cannot pass silently.

#[cfg(test)]
pub(crate) mod tests {
    use std::path::{Path, PathBuf};

    /// Files that build the shared components themselves, with the reason.
    const OWNERS: &[(&str, &str)] = &[
        ("button.rs", "the button set wraps gpui-kit's Button"),
        (
            "toolbar.rs",
            "the toolbar pill is drawn from plain elements and a kit caret",
        ),
        ("icons.rs", "the icon map"),
        ("size.rs", "the size tokens"),
        ("pattern.rs", "the shared patterns"),
        ("scan.rs", "this test names what it looks for"),
        ("cursor_scan.rs", "the cursor test names Button::new"),
    ];

    /// What a view must not write, and what to use instead.
    const RULES: &[(&str, &str)] = &[
        (".xsmall()", "a ui::button size or a ui::icons size"),
        (".small()", "a ui::button size or a ui::icons size"),
        (
            "Button::new(",
            "ui::button::{primary, secondary, ghost, danger, choice, split}",
        ),
        (".primary()", "ui::button::primary or choice"),
        (".ghost()", "ui::button::ghost"),
        (".danger()", "ui::button::danger"),
        ("IconName::", "a ui::icons constant"),
        ("Icon::new(", "ui::icons::{toolbar, row, inline}"),
        (".opacity(0.15))", "ui::pattern::banner"),
        ("Switch::new(", "ui::button::switch"),
        (".rounded_sm()", "ui::size::Radius::radius_row"),
        (".rounded_md()", "ui::size::Radius::radius_box"),
        (".rounded_lg()", "ui::size::Radius::radius_overlay"),
    ];

    /// Spacing methods, and the steps off the scale (`ui::size`: `_0` to `_4`).
    const SPACING: &[&str] = &[
        "gap", "gap_x", "gap_y", "p", "px", "py", "pt", "pb", "pl", "pr", "m", "mx", "my", "mt",
        "mb", "ml", "mr",
    ];
    const OFF_SCALE: &[&str] = &[
        "0p5", "1p5", "2p5", "3p5", "5", "6", "7", "8", "9", "10", "11", "12", "16", "20", "24",
    ];

    /// The hover styles in `text` on an element with no `.id(..)`, by line. Without one GPUI keeps
    /// no hover state and repaints for no change of it, so the style stays on whichever element was
    /// under the pointer at the last repaint (the graph's stacked labels, 2026-12-30).
    fn hovers_without_an_id(text: &str) -> Vec<usize> {
        let code: String = text
            .lines()
            .map(|l| format!("{}\n", l.split("//").next().unwrap_or("")))
            .collect();
        let b = code.as_bytes();
        // The method chain before `at` with its arguments left out, and where it starts.
        let chain = |at: usize| {
            let (mut i, mut depth, mut own) = (at, 0, Vec::new());
            while i > 0 {
                match b[i - 1] {
                    b')' | b']' | b'}' => depth += 1,
                    b'(' | b'[' | b'{' if depth == 0 => break,
                    b'(' | b'[' | b'{' => depth -= 1,
                    b';' | b',' | b'=' | b'|' if depth == 0 => break,
                    c if depth == 0 && !c.is_ascii_whitespace() => own.push(c),
                    _ => {}
                }
                i -= 1;
            }
            own.reverse();
            (String::from_utf8_lossy(&own).into_owned(), i)
        };
        let mut out = Vec::new();
        for style in [".hover(|", ".group_hover("] {
            for (found, _) in code.match_indices(style) {
                let mut at = found;
                let named = loop {
                    let (own, start) = chain(at);
                    if own.contains(".id") {
                        break true;
                    }
                    // `d` inside `.when(.., |d| d.hover(..))` is the element `.when` is called on.
                    let root = own.split('.').next().unwrap_or("");
                    let param = root.chars().all(|c| c.is_ascii_lowercase() || c == '_');
                    let mut open = start;
                    let mut depth = 0;
                    let outer = loop {
                        if open == 0 {
                            break None;
                        }
                        open -= 1;
                        match b[open] {
                            b')' | b']' | b'}' => depth += 1,
                            b'(' | b'[' | b'{' if depth > 0 => depth -= 1,
                            b'(' => {
                                let before = &code[..open];
                                break [".when", ".when_some", ".map"]
                                    .iter()
                                    .find(|m| before.ends_with(**m))
                                    .map(|m| open - m.len());
                            }
                            _ => {}
                        }
                    };
                    match outer.filter(|_| param) {
                        Some(o) => at = o,
                        None => break false,
                    }
                };
                if !named {
                    out.push(code[..found].matches('\n').count() + 1);
                }
            }
        }
        out
    }

    #[test]
    fn a_hover_style_is_on_an_element_with_an_id() {
        let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut all = Vec::new();
        files(&ui, &mut all);
        let mut bad = Vec::new();
        for path in all.iter().filter(|p| !p.ends_with("scan.rs")) {
            for line in hovers_without_an_id(&std::fs::read_to_string(path).unwrap()) {
                bad.push(format!("{}:{line}", path.display()));
            }
        }
        assert!(bad.is_empty(), "give each an .id(..):\n{}", bad.join("\n"));
    }

    #[test]
    fn the_hover_check_catches_a_missing_id() {
        for ok in [
            "div().id(x).p_1().hover(|d| d.bg(c))",
            "div().id(x).when(a, |d| { d.p_1().hover(|d| d.bg(c)) })",
            "chip(a, b).id(x).hover(|d| d)",
        ] {
            assert!(hovers_without_an_id(ok).is_empty(), "{ok}");
        }
        for bad in [
            "div().p_1().hover(|d| d.bg(c))",
            "div().id(x).child(chip(a, b).p_1().hover(|d| d.bg(c)))",
            "div().when(a, |d| d.hover(|d| d.bg(c)))",
        ] {
            assert_eq!(hovers_without_an_id(bad), [1], "{bad}");
        }
    }

    /// Every rule broken in `text`, as `file:line: found (use ...)`.
    fn violations(file: &str, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            for (bad, instead) in RULES {
                if code.contains(bad) {
                    out.push(format!("{file}:{}: {bad} (use {instead})", i + 1));
                }
            }
            // Spacing off the scale: `.gap_1p5()`, `.p_8()`, or literal pixels `.px(px(6.))`.
            for m in SPACING {
                for step in OFF_SCALE {
                    if code.contains(&format!(".{m}_{step}()")) {
                        out.push(format!(
                            "{file}:{}: .{m}_{step}() (spacing uses the steps _0 to _4)",
                            i + 1
                        ));
                    }
                }
                if let Some(at) = code.find(&format!(".{m}(px(")) {
                    // Only a bare number (`px(6.))`); a computed indent (`px(4. + depth * 14.)`)
                    // follows content and is fine.
                    let rest = &code[at + m.len() + 5..];
                    let num: String = rest
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '.')
                        .collect();
                    if !num.is_empty() && rest[num.len()..].starts_with("))") {
                        out.push(format!(
                            "{file}:{}: literal spacing (spacing uses the steps _0 to _4)",
                            i + 1
                        ));
                    }
                }
            }
            // A fixed height on a control: `.h(px(26.))` or `.h(px(if ..))`. Computed heights
            // (`px(row_h)`, `px(layout::LOG_HEIGHT)`) are fine.
            if let Some(at) = code.find(".h(px(") {
                let rest = code[at + 6..].trim_start();
                if rest.starts_with(|c: char| c.is_ascii_digit()) || rest.starts_with("if ") {
                    out.push(format!(
                        "{file}:{}: fixed height (use a ui::size token or a layout constant)",
                        i + 1
                    ));
                }
            }
        }
        out
    }

    /// Pictures that the icon map gives to more than one constant.
    fn duplicate_icons(map: &str) -> Vec<String> {
        let mut seen: Vec<(String, String)> = Vec::new();
        let mut out = Vec::new();
        for line in map.lines() {
            let line = line.trim();
            let Some(rest) = line.strip_prefix("pub const ") else {
                continue;
            };
            let Some((name, value)) = rest.split_once(": IconName = IconName::") else {
                continue;
            };
            let pic = value.trim_end_matches(';').to_string();
            if let Some((other, _)) = seen.iter().find(|(_, p)| *p == pic) {
                out.push(format!("{pic}: {other} and {name}"));
            }
            seen.push((name.to_string(), pic));
        }
        out
    }

    /// Every Rust file, with its path.
    pub(crate) fn sources() -> Vec<(String, String)> {
        let mut all = Vec::new();
        files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        (all.into_iter())
            .map(|p| {
                let text = std::fs::read_to_string(&p)
                    .unwrap_or_else(|e| panic!("reading {}: {e}", p.display()));
                (p.display().to_string(), text)
            })
            .collect()
    }

    fn files(dir: &Path, out: &mut Vec<PathBuf>) {
        let entries =
            std::fs::read_dir(dir).unwrap_or_else(|e| panic!("listing {}: {e}", dir.display()));
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    #[test]
    fn views_use_the_shared_buttons_icons_and_sizes() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut all = Vec::new();
        files(&root, &mut all);
        let mut found = Vec::new();
        for f in all {
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            if OWNERS.iter().any(|(n, _)| *n == name) {
                continue;
            }
            let rel = f.strip_prefix(&root).unwrap().display().to_string();
            found.extend(violations(&rel, &std::fs::read_to_string(&f).unwrap()));
        }
        assert!(
            found.is_empty(),
            "not through ui::button / ui::icons / ui::size:\n{}",
            found.join("\n")
        );
    }

    /// A UI test that presses Ctrl+A passes on Windows and Linux and fails on macOS, which only
    /// runs at a release tag (0.1.6 and 0.1.8 were never published for it).
    #[test]
    fn ui_tests_press_no_shortcut_by_its_platform_key() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut all = Vec::new();
        files(&root, &mut all);
        all.retain(|f| {
            f.file_name()
                .unwrap()
                .to_string_lossy()
                .contains("ui_tests")
        });
        assert!(!all.is_empty());
        for f in all {
            let text = std::fs::read_to_string(&f).unwrap();
            assert!(
                !text.contains("\"ctrl-") && !text.contains("\"cmd-"),
                "{}: name the shortcut in ui::test_harness, for both platforms",
                f.display()
            );
        }
    }

    #[test]
    fn the_scan_catches_each_rule() {
        let bad = "Button::new(\"x\").ghost().xsmall()\n\
                   Icon::new(IconName::Folder).small()\n\
                   div().h(px(26.)).bg(theme.info.opacity(0.15))\n\
                   div().h(px(if narrow { 40. } else { 54. }))\n\
                   b.primary().danger()\n\
                   Switch::new(\"s\").rounded_sm().rounded_md().rounded_lg()\n\
                   div().gap_1p5().p_8()\n\
                   div().py(px(2.))";
        let v = violations("bad.rs", bad);
        for (rule, _) in RULES {
            assert!(v.iter().any(|l| l.contains(rule)), "missed {rule}: {v:?}");
        }
        assert_eq!(v.iter().filter(|l| l.contains("fixed height")).count(), 2);
        assert!(v.iter().any(|l| l.contains(".gap_1p5()")));
        assert!(v.iter().any(|l| l.contains(".p_8()")));
        assert!(v.iter().any(|l| l.contains("literal spacing")));
        let good = "crate::ui::button::ghost(\"x\", Size::Small)\n\
                    div().h(px(row_h)).max_h(px(140.)).gap_2().px_4().pl(px(4. + depth * 12.))\n\
                    div().rounded_full().radius_row()\n\
                    // Button::new( in a comment";
        assert!(violations("good.rs", good).is_empty());
    }

    #[test]
    fn each_icon_has_one_meaning() {
        let map =
            std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/icons.rs"))
                .unwrap();
        let dups = duplicate_icons(&map);
        assert!(
            dups.is_empty(),
            "one picture for two things:\n{}",
            dups.join("\n")
        );
        // The map really is read: it names a few dozen pictures.
        assert!(map.matches(": IconName = IconName::").count() > 30);
    }

    #[test]
    fn the_icon_check_catches_a_duplicate() {
        let map = "pub const OPEN_REPO: IconName = IconName::FolderOpen;\n\
                   pub const TREE_OPEN: IconName = IconName::FolderOpen;\n\
                   pub const MENU_CARET: IconName = DISCLOSURE_OPEN;";
        assert_eq!(
            duplicate_icons(map),
            vec!["FolderOpen: OPEN_REPO and TREE_OPEN"]
        );
    }

    /// `.tooltip(X)` next to `.label(X)` on one control (within a few lines): a tooltip that only
    /// repeats the visible words (maintainer, 2026-12-16: "Why do buttons with text need
    /// tooltips"). A labelled button's tooltip must add something the label does not say.
    fn repeated_tips(file: &str, text: &str) -> Vec<String> {
        let lines: Vec<&str> = text.lines().collect();
        let mut out = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let code = line.split("//").next().unwrap_or("").trim();
            let Some(arg) = code
                .strip_prefix(".tooltip(")
                .and_then(|r| r.strip_suffix(')'))
            else {
                continue;
            };
            let label = format!(".label({arg})");
            let near = lines[i.saturating_sub(4)..(i + 5).min(lines.len())].join(" ");
            if near.contains(&label) {
                out.push(format!("{file}:{}: tooltip repeats the label {arg}", i + 1));
            }
        }
        out
    }

    #[test]
    fn no_tooltip_repeats_its_buttons_label() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut all = Vec::new();
        files(&root, &mut all);
        let mut found = Vec::new();
        for f in all {
            let rel = f.strip_prefix(&root).unwrap().display().to_string();
            found.extend(repeated_tips(&rel, &std::fs::read_to_string(&f).unwrap()));
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
        let bad = "b\n    .tooltip(s::COMMIT)\n    .label(s::COMMIT)";
        assert_eq!(repeated_tips("bad.rs", bad).len(), 1, "negative control");
        let good = "b\n    .tooltip(s::COMMIT_TIP)\n    .label(s::COMMIT)";
        assert!(repeated_tips("good.rs", good).is_empty());
    }

    /// Git's own words (`rulebook/ui.md`, "Plain words"), each with the row of `GLOSSARY.md`'s
    /// "Plain words" table that gives its UI word.
    const GIT_WORDS: &[(&str, &str)] = &[
        ("head", "HEAD"),
        ("detached", "detached HEAD"),
        ("checkout", "checkout"),
        ("check out", "checkout"),
        ("checked out", "checkout"),
        ("checked-out", "checkout"),
        ("upstream", "upstream"),
        ("rebase", "rebase"),
        ("rebasing", "rebase"),
        ("stash", "stash"),
        ("stashes", "stash"),
        ("stashed", "stash"),
        ("fast-forward", "fast-forward"),
        ("cherry-pick", "cherry-pick"),
        ("reflog", "reflog"),
        ("ref", "ref"),
        ("refs", "ref"),
        ("index", "index"),
    ];

    /// Strings that may say git's word alone, with the reason.
    const PLAIN_ALLOW: &[(&str, &str)] = &[
        (
            "stashes",
            "the list of what the Stash button set aside, named as the button (D1)",
        ),
        ("stashes-count", "the same list, with how many"),
        (
            "checkout-pr",
            "the pull request view's button, worded with the provider",
        ),
        (
            "merge-method-rebase",
            "the provider's own name for its merge method",
        ),
    ];

    /// The first git word in `text` that stands alone, without git's word in brackets beside a
    /// plain one. "Stash" with a capital is the toolbar button's name (D1), so it may stay.
    fn bare_git_word(text: &str) -> Option<&'static str> {
        let low = text.to_ascii_lowercase();
        let bytes = low.as_bytes();
        let edge = |i: usize| bytes.get(i).is_none_or(|b| !b.is_ascii_alphanumeric());
        for (word, _) in GIT_WORDS {
            for (at, _) in low.match_indices(word) {
                let end = at + word.len();
                if (at > 0 && !edge(at - 1)) || !edge(end) {
                    continue;
                }
                if &text[at..end] == "Stash" || low.contains(&format!("({word})")) {
                    continue;
                }
                return Some(word);
            }
        }
        None
    }

    /// Each message of a language file, as (name, one of its texts): a plural gives one each.
    fn messages(text: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut name = "";
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let words = match line.split_once(" =") {
                Some((id, rest)) if line.starts_with(|c: char| c.is_ascii_lowercase()) => {
                    name = id;
                    rest
                }
                _ => line.trim_start().trim_start_matches('*'),
            };
            // A plural's choice: "[one] 1 file".
            let words = match words.strip_prefix('[').and_then(|w| w.split_once(']')) {
                Some((_, w)) => w,
                None => words,
            };
            out.push((name.to_string(), words.trim().to_string()));
        }
        out
    }

    fn unexplained(text: &str) -> Vec<String> {
        messages(text)
            .into_iter()
            .filter(|(name, _)| {
                !name.ends_with("-tip")
                    && !name.starts_with("setk-")
                    && !PLAIN_ALLOW.iter().any(|(n, _)| n == name)
            })
            .filter_map(|(name, value)| {
                bare_git_word(&value).map(|w| format!("{name}: \"{w}\" with no plain word"))
            })
            .collect()
    }

    /// Every write says what it is doing (`ui::tab::activity`), never only "Working…".
    #[test]
    fn every_action_says_what_it_is_doing() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/tab");
        let mut silent = Vec::new();
        let mut all = Vec::new();
        files(&root, &mut all);
        for file in all {
            let text = std::fs::read_to_string(&file).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            for (i, l) in lines.iter().enumerate() {
                let starts = ["run_write(", "run_write_with(", "run_write_full("]
                    .iter()
                    .any(|w| l.trim_end().ends_with(w) && l.contains(&format!(".{w}")));
                // The helpers that every write goes through.
                let helper = file.ends_with("branches.rs") && l.trim() != "this.run_write("
                    || lines[..i]
                        .iter()
                        .rev()
                        .take(24)
                        .any(|b| b.contains(".doing("));
                if starts && !helper {
                    silent.push(format!("{}:{}", file.display(), i + 1));
                }
            }
        }
        assert!(silent.is_empty(), "call `doing` first: {silent:?}");
    }

    #[test]
    fn git_words_come_with_a_plain_one() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let english = std::fs::read_to_string(root.join("locales/en/main.ftl")).unwrap();
        assert!(messages(&english).len() > 1500);
        let found = unexplained(&english);
        assert!(
            found.is_empty(),
            "say it in plain words, git's word in brackets beside it, or in a -tip:\n{}",
            found.join("\n")
        );
        let glossary = std::fs::read_to_string(root.join("GLOSSARY.md")).unwrap();
        for (_, row) in GIT_WORDS {
            assert!(
                glossary.contains(&format!("| {row} |")),
                "GLOSSARY.md has no plain-words row for {row}"
            );
        }
        let bad = "x = HEAD will be detached\ny =\n    { $n ->\n       *[other] { $n } refs\n    }";
        assert_eq!(unexplained(bad).len(), 2, "negative control");
        let good = "x = Edit commits (rebase)\ny-tip = git stash\nz = Set aside with Stash";
        assert!(unexplained(good).is_empty(), "{:?}", unexplained(good));
    }
}
