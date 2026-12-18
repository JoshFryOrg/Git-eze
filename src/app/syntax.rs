//! Syntax colours for file text (decisions/syntax-colours.md): the language from the file's name, the
//! text read by syntect with the two-face grammar pack (the highlighter the file editor uses, D1),
//! and each stretch named by one of the theme's syntax colour names (`highlight.syntax` in
//! `assets/themes`). Pure and CPU-only: callers run it off the UI thread.

use std::ops::Range;
use std::sync::LazyLock;

use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

/// Larger texts are left plain: colouring is a nicety, never a wait (D2's fallback).
pub const MAX_BYTES: usize = 2 * 1024 * 1024;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

/// One line's coloured stretches: byte ranges in the line (without its line ending) and the
/// theme's name for the colour.
pub type LineSpans = Vec<(Range<usize>, &'static str)>;

/// The grammar for a file, by its name: the extension, then the whole name (`Makefile`,
/// `Dockerfile`). `None` for plain text or an unknown kind.
fn syntax_for(path: &str) -> Option<&'static SyntaxReference> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let set = &*SYNTAXES;
    let lower = name.to_ascii_lowercase();
    let by_ext = lower
        .rsplit_once('.')
        .and_then(|(_, ext)| set.find_syntax_by_extension(ext));
    by_ext
        .or_else(|| set.find_syntax_by_extension(name))
        .or_else(|| set.find_syntax_by_extension(&lower))
        .or_else(|| set.find_syntax_by_token(&lower))
        .filter(|s| s.name != "Plain Text")
}

/// Whether `path` has a grammar, so a caller can skip reading the file at all.
pub fn known(path: &str) -> bool {
    syntax_for(path).is_some()
}

/// The coloured stretches of every line of `text`, line by line (index 0 is line 1). `None`
/// when the file's kind is unknown or the text is too large.
pub fn lines(path: &str, text: &str) -> Option<Vec<LineSpans>> {
    if text.len() > MAX_BYTES {
        return None;
    }
    let syntax = syntax_for(path)?;
    let set = &*SYNTAXES;
    let mut parser = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    let mut out = Vec::new();
    for line in LinesWithEndings::from(text) {
        let shown = line.trim_end_matches(['\n', '\r']).len();
        let mut spans: LineSpans = Vec::new();
        // A line syntect cannot read keeps the state it started with; the rest still colours.
        let ops = parser.parse_line(line, set).unwrap_or_default();
        let mut at = 0;
        let push = |range: Range<usize>, stack: &ScopeStack, spans: &mut LineSpans| {
            let range = range.start.min(shown)..range.end.min(shown);
            if range.is_empty() {
                return;
            }
            let word = &line[range.clone()];
            let Some(name) = stack.scopes.iter().rev().find_map(|s| name_of(*s, word)) else {
                return;
            };
            match spans.last_mut() {
                Some((last, n)) if last.end == range.start && *n == name => last.end = range.end,
                _ => spans.push((range, name)),
            }
        };
        for (i, op) in ops {
            push(at..i, &stack, &mut spans);
            let _ = stack.apply(&op);
            at = i;
        }
        push(at..line.len(), &stack, &mut spans);
        out.push(spans);
    }
    Some(out)
}

/// The theme's colour name for a TextMate scope, or `None` for a scope with no colour of its own
/// (a container such as `meta.*`, or a delimiter that takes its parent's colour). `word` is the
/// text the scope covers, for the one scope that needs it.
fn name_of(scope: Scope, word: &str) -> Option<&'static str> {
    let s = scope.build_string();
    let is = |p: &str| s == p || s.strip_prefix(p).is_some_and(|r| r.starts_with('.'));
    if [
        "meta",
        "source",
        "text",
        "invalid",
        "punctuation.definition.string",
    ]
    .iter()
    .any(|p| is(p))
    {
        return None;
    }
    // `fn`, `let` and `class` are declarations (keywords); `int` and `bool` are types.
    if is("storage.type") {
        // The last part names the language (`storage.type.ts`), so a scope with one part after
        // `storage.type` is a bare declaration word; otherwise a declaring part decides.
        let rest: Vec<&str> = s
            .strip_prefix("storage.type")
            .unwrap_or_default()
            .split('.')
            .filter(|p| !p.is_empty())
            .collect();
        const DECLARES: [&str; 14] = [
            "class",
            "enum",
            "function",
            "impl",
            "interface",
            "module",
            "namespace",
            "struct",
            "trait",
            "union",
            "var",
            "let",
            "const",
            "type",
        ];
        // A bare `storage.type.<language>` holds both `let` and `i32` in some grammars: the
        // word decides.
        const WORDS: [&str; 22] = [
            "let",
            "var",
            "const",
            "fn",
            "def",
            "func",
            "function",
            "class",
            "struct",
            "enum",
            "trait",
            "impl",
            "type",
            "interface",
            "mod",
            "module",
            "namespace",
            "union",
            "static",
            "val",
            "macro_rules",
            "where",
        ];
        let declares = if rest.len() <= 1 {
            WORDS.contains(&word.trim())
        } else {
            rest.iter().any(|p| DECLARES.contains(p))
        };
        return Some(if declares { "keyword" } else { "type" });
    }
    // Every name is one `highlight.syntax` in the themes defines (a test checks).
    const TABLE: [(&str, &str); 20] = [
        ("comment.block.documentation", "comment.doc"),
        ("comment", "comment"),
        ("punctuation.definition.comment", "comment"),
        ("constant.character.escape", "string.escape"),
        ("string.regexp", "string.regex"),
        ("string", "string"),
        ("constant.numeric", "number"),
        ("constant.language.boolean", "boolean"),
        ("constant", "constant"),
        ("support.constant", "constant"),
        ("keyword.operator", ""),
        ("keyword", "keyword"),
        ("storage.modifier", "keyword"),
        ("entity.name.function", "function"),
        ("support.function", "function"),
        ("variable.function", "function"),
        ("entity.name.tag", "tag"),
        ("entity.other.attribute-name", "attribute"),
        ("markup.heading", "title"),
        ("variable.other.member", "property"),
    ];
    const TYPES: [&str; 4] = [
        "entity.name",
        "support.type",
        "support.class",
        "storage.type",
    ];
    if let Some((_, n)) = TABLE.iter().find(|(p, _)| is(p)) {
        return (!n.is_empty()).then_some(*n);
    }
    TYPES.iter().any(|p| is(p)).then_some("type")
}
/// Moves a line's stretches onto the line as the diff shows it, where each tab is `tab` spaces.
pub fn expand_tabs(raw: &str, spans: &LineSpans, tab: usize) -> LineSpans {
    if !raw.contains('\t') {
        return spans.clone();
    }
    let shift = |at: usize| at + raw[..at.min(raw.len())].matches('\t').count() * (tab - 1);
    spans
        .iter()
        .map(|(r, n)| (shift(r.start)..shift(r.end), *n))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(line: &str, spans: &LineSpans) -> Vec<(String, &'static str)> {
        spans
            .iter()
            .map(|(r, n)| (line[r.clone()].to_string(), *n))
            .collect()
    }

    #[test]
    fn rust_keywords_strings_and_comments() {
        let text = "// note\nfn main() {\n    let s = \"hi\";\n}\n";
        let l = lines("src/main.rs", text).unwrap();
        assert_eq!(l.len(), 4);
        assert_eq!(
            names("// note", &l[0]),
            [("// note".to_string(), "comment")]
        );
        let second = names("fn main() {", &l[1]);
        assert!(
            second.contains(&("fn".to_string(), "keyword")),
            "{second:?}"
        );
        assert!(
            second.contains(&("main".to_string(), "function")),
            "{second:?}"
        );
        let third = names("    let s = \"hi\";", &l[2]);
        assert!(
            third.contains(&("\"hi\"".to_string(), "string")),
            "{third:?}"
        );
    }

    #[test]
    fn declarations_are_keywords_and_primitives_are_types() {
        let l = lines("a.rs", "let x: i32 = 1;\nstruct S;\n").unwrap();
        let first = names("let x: i32 = 1;", &l[0]);
        assert!(first.contains(&("let".to_string(), "keyword")), "{first:?}");
        assert!(first.contains(&("i32".to_string(), "type")), "{first:?}");
        let second = names("struct S;", &l[1]);
        assert!(
            second.contains(&("struct".to_string(), "keyword")),
            "{second:?}"
        );
        let py = lines("a.py", "def f(x: int):\n").unwrap();
        let p = names("def f(x: int):", &py[0]);
        assert!(p.contains(&("def".to_string(), "keyword")), "{p:?}");
    }

    #[test]
    fn a_line_inside_a_block_comment_is_a_comment() {
        let text = "/*\nlet x = 1;\n*/\nlet y = 2;\n";
        let l = lines("a.ts", text).unwrap();
        assert_eq!(
            names("let x = 1;", &l[1]),
            [("let x = 1;".to_string(), "comment")]
        );
        let last = names("let y = 2;", &l[3]);
        assert!(last.contains(&("let".to_string(), "keyword")), "{last:?}");
    }

    #[test]
    fn languages_by_extension_and_by_name() {
        assert!(known("x.py") && known("x.tsx") && known("README.md") && known("Makefile"));
        assert!(known("dir/Dockerfile") && known("x.vue") && known("x.toml"));
        assert!(!known("notes.txt") && !known("data.unknownext"));
        assert!(lines("notes.txt", "hello").is_none());
        assert_eq!(lines("x.rs", "").unwrap().len(), 0);
        assert!(lines("x.rs", &"a".repeat(MAX_BYTES + 1)).is_none());
    }

    #[test]
    fn tabs_move_the_stretches_as_the_diff_shows_them() {
        let spans = vec![(1..3, "keyword"), (4..6, "string")];
        assert_eq!(
            expand_tabs("\tfn\t\"\"", &spans, 4),
            [(4..6, "keyword"), (10..12, "string")]
        );
        assert_eq!(expand_tabs("fn x", &spans, 4), spans);
    }

    #[test]
    fn every_name_is_one_the_themes_colour() {
        let theme = include_str!("../../assets/themes/git-eze.json");
        let names = [
            "comment",
            "comment.doc",
            "string",
            "string.escape",
            "string.regex",
            "number",
            "boolean",
            "constant",
            "keyword",
            "type",
            "function",
            "tag",
            "attribute",
            "property",
            "title",
        ];
        for n in names {
            assert!(
                theme.contains(&format!("\"{n}\"")),
                "{n} has no colour in the theme"
            );
        }
    }
}
