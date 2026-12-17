//! Text that reads better rendered (goal 6): Markdown as light formatting, CSV and TSV as a
//! table, JSON re-indented. Pure. Markdown is kept as its source and drawn by the UI kit's
//! Markdown view, with every image refused (`ui::tab::file_preview::render_rendered`), so a
//! rendered file fetches nothing.

/// The kinds of text that have a rendered view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextKind {
    Markdown,
    Csv,
    Tsv,
    Json,
}

/// The rendered kind a file name suggests.
pub fn text_kind(path: &str) -> Option<TextKind> {
    let lower = path.to_ascii_lowercase();
    let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
    Some(match ext {
        "md" | "markdown" | "mdown" => TextKind::Markdown,
        "csv" => TextKind::Csv,
        "tsv" | "tab" => TextKind::Tsv,
        "json" | "jsonc" | "geojson" | "ipynb" => TextKind::Json,
        _ => return None,
    })
}

/// The most table rows and columns drawn.
pub const MAX_ROWS: usize = 1000;
pub const MAX_COLS: usize = 64;

/// A CSV or TSV file as rows of cells.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub rows: Vec<Vec<String>>,
    /// Rows or columns past the limits were left out.
    pub cut_short: bool,
}

/// Splits delimited text into rows, honouring double quotes (RFC 4180: a quoted cell may hold
/// the delimiter, line breaks and `""` for a quote).
pub fn table(text: &str, delim: char) -> Table {
    let mut out = Table::default();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let push_row = |row: &mut Vec<String>, out: &mut Table| {
        if out.rows.len() >= MAX_ROWS {
            out.cut_short = true;
            row.clear();
            return;
        }
        if row.len() > MAX_COLS {
            row.truncate(MAX_COLS);
            out.cut_short = true;
        }
        out.rows.push(std::mem::take(row));
    };
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
            continue;
        }
        match c {
            '"' if cell.is_empty() => quoted = true,
            c if c == delim => row.push(std::mem::take(&mut cell)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                push_row(&mut row, &mut out);
                if out.cut_short && out.rows.len() >= MAX_ROWS {
                    return out;
                }
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        push_row(&mut row, &mut out);
    }
    out
}

/// JSON re-indented two spaces per level, keys left in their order. `None` when the text is not
/// valid JSON (checked by `serde_json` first, so the indenter only ever sees well-formed input).
pub fn pretty_json(text: &str) -> Option<String> {
    serde_json::from_str::<serde::de::IgnoredAny>(text).ok()?;
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let newline = |out: &mut String, depth: usize| {
        out.push('\n');
        out.extend(std::iter::repeat_n("  ", depth));
    };
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '{' | '[' => {
                out.push(c);
                // An empty object or array stays on one line.
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
                if matches!(chars.peek(), Some('}' | ']')) {
                    out.push(chars.next().unwrap_or(' '));
                } else {
                    depth += 1;
                    newline(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                newline(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(c);
                newline(&mut out, depth);
            }
            ':' => out.push_str(": "),
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    Some(out)
}

/// A rendered text file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rendered {
    /// The Markdown source, drawn by the UI kit's Markdown view.
    Markdown(String),
    Table(Table),
    Json(String),
    /// Not valid for its kind (JSON that does not parse): the diff is shown instead.
    Invalid,
}

/// Renders `text` as `kind`.
pub fn render(kind: TextKind, text: &str) -> Rendered {
    match kind {
        TextKind::Markdown => Rendered::Markdown(text.to_string()),
        TextKind::Csv => Rendered::Table(table(text, ',')),
        TextKind::Tsv => Rendered::Table(table(text, '\t')),
        TextKind::Json => pretty_json(text).map_or(Rendered::Invalid, Rendered::Json),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_by_name() {
        assert_eq!(text_kind("docs/README.md"), Some(TextKind::Markdown));
        assert_eq!(text_kind("a.CSV"), Some(TextKind::Csv));
        assert_eq!(text_kind("x.tsv"), Some(TextKind::Tsv));
        assert_eq!(text_kind("package.json"), Some(TextKind::Json));
        assert_eq!(text_kind("main.rs"), None);
    }

    #[test]
    fn csv_with_quotes_and_line_breaks() {
        let t = table(
            "name,note\r\n\"Smith, J\",\"said \"\"hi\"\"\nthen left\"\nx,\n",
            ',',
        );
        assert_eq!(
            t.rows,
            [
                vec!["name", "note"],
                vec!["Smith, J", "said \"hi\"\nthen left"],
                vec!["x", ""],
            ]
        );
        assert!(!t.cut_short);
        let tsv = table("a\tb\n1\t2", '\t');
        assert_eq!(tsv.rows, [vec!["a", "b"], vec!["1", "2"]]);
        let many = "1\n".repeat(MAX_ROWS + 5);
        let t = table(&many, ',');
        assert_eq!(t.rows.len(), MAX_ROWS);
        assert!(t.cut_short);
    }

    #[test]
    fn json_keeps_key_order_and_strings() {
        let p = pretty_json(r#"{"z":1,"a":[1,2,{}],"s":"a, {b}: \"c\"","e":[]}"#).unwrap();
        assert_eq!(
            p,
            "{\n  \"z\": 1,\n  \"a\": [\n    1,\n    2,\n    {}\n  ],\n  \"s\": \"a, {b}: \\\"c\\\"\",\n  \"e\": []\n}"
        );
        assert_eq!(pretty_json("{not json"), None);
        assert_eq!(render(TextKind::Json, "[1,"), Rendered::Invalid);
        assert!(
            matches!(render(TextKind::Markdown, "# Title\n- a"), Rendered::Markdown(t) if t == "# Title\n- a")
        );
    }
}
