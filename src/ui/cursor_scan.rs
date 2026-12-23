//! A scan test: every clickable element we build from a plain `div` shows the pointer cursor
//! (maintainer, 2026-12-15). gpui-kit's own controls set their cursor themselves.

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// Clickable chains that may keep the default cursor, with the reason.
    const ALLOWED: &[(&str, &str)] = &[];

    fn files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    #[test]
    fn every_clickable_div_shows_the_pointer() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut all = Vec::new();
        files(&root, &mut all);
        let mut missing = Vec::new();
        for f in all {
            let text = std::fs::read_to_string(&f).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                if !line.contains(".on_click(") || line.contains("contains(\".on_click") {
                    continue;
                }
                // The element this handler belongs to: the nearest line above that is indented
                // less than `.on_click` (the start of the builder chain).
                let indent = |l: &str| l.len() - l.trim_start().len();
                let own = indent(line);
                let mut j = i;
                while j > 0 && indent(lines[j]) >= own {
                    j -= 1;
                }
                let head = lines[j];
                let control = [
                    "Button::new",
                    "button::",
                    "PopupMenuItem::new",
                    "menus::item(",
                    "menus::submenu(",
                    ".tool(",
                    "Checkbox::new",
                    "Switch::new",
                    "InteractiveText::new",
                    "ToolbarButton",
                    "fn ",
                    // Helpers that return a Button or set the pointer themselves.
                    "choice(",
                    "ghost((",
                    "icon((",
                    "toggle(",
                    "commit_line(",
                    "regular_button(",
                    // Settings' small-button helper (`ui::tab::settings`).
                    "small(\"set-",
                    "RadioGroup::",
                ];
                let span = lines[j..=i].join("\n");
                let _ = head;
                if control.iter().any(|c| span.contains(c))
                    || line.trim_start().starts_with("d.on_click")
                    || line.contains("\".on_click(\"")
                    || line.contains("line.contains")
                {
                    continue;
                }
                let chain = lines[j..=i].join("\n");
                let name = format!("{}:{}", f.strip_prefix(&root).unwrap().display(), i + 1);
                if !chain.contains("cursor_pointer")
                    && !chain.contains("row_base(")
                    && !ALLOWED.iter().any(|(n, _)| name.ends_with(n))
                {
                    missing.push(name);
                }
            }
        }
        assert!(
            missing.is_empty(),
            "clickable divs without .cursor_pointer():\n{}",
            missing.join("\n")
        );
    }
}
