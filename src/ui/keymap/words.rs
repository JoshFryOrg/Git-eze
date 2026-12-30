//! Keys as they are written on screen: in the palette, the shortcut sheet and tooltips.

use super::{Command, commands};

/// A key as the user reads it: `ctrl-shift-p` becomes `Ctrl+Shift+P`.
pub fn pretty(keys: &str) -> String {
    // A trailing `-` is the minus key itself (`ctrl--`).
    let (body, minus) = match keys.strip_suffix("--") {
        Some(b) => (b, true),
        None => (keys, false),
    };
    let mut parts: Vec<String> = body
        .split('-')
        .filter(|p| !p.is_empty())
        .map(|p| match p {
            "ctrl" => "Ctrl".into(),
            "cmd" => "Cmd".into(),
            "shift" => "Shift".into(),
            "alt" => "Alt".into(),
            "enter" => "Enter".into(),
            "escape" => "Esc".into(),
            "tab" => "Tab".into(),
            "left" => "←".into(),
            "right" => "→".into(),
            "up" => "↑".into(),
            "down" => "↓".into(),
            "pagedown" => "PgDn".into(),
            "pageup" => "PgUp".into(),
            other => other.to_uppercase(),
        })
        .collect();
    if minus {
        parts.push("-".into());
    }
    parts.join("+")
}

/// The keys of a command as shown beside it, e.g. `F1 / Ctrl+/`.
pub fn shown_keys(c: &Command) -> String {
    c.keys
        .iter()
        .map(|k| pretty(k))
        .collect::<Vec<_>>()
        .join(" / ")
}

/// A button's own tooltip followed by the keys of the command it runs.
pub fn with_keys(tip: &str, id: &str) -> String {
    match commands().into_iter().find(|c| c.id == id) {
        Some(c) if !c.keys.is_empty() => format!("{tip} ({})", shown_keys(&c)),
        _ => tip.to_string(),
    }
}

/// A tooltip naming a command and its keys, `Switch repository… (Ctrl+Shift+O)`, for the
/// visible button that does the same (every panel has a visible way in, 2026-12-16).
pub fn tip_with_keys(id: &str) -> String {
    match commands().into_iter().find(|c| c.id == id) {
        Some(c) if !c.keys.is_empty() => format!("{} ({})", c.label, shown_keys(&c)),
        Some(c) => c.label.to_string(),
        None => String::new(),
    }
}
