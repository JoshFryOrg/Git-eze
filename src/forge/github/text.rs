//! Pure text helpers for pull requests: the description shown as light Markdown, the title and body
//! a new pull request starts with, and issue links in a body.

/// One line of a pull request description, as the detail view draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Heading(String),
    Bullet(String),
    /// A line inside a fenced code block, shown in a monospace font.
    Code(String),
    Text(String),
    /// A paragraph break.
    Blank,
}

/// Light Markdown: headings, bullets, fenced code and paragraphs. HTML comments and tags are
/// dropped (bots put whole sections in `<details>`), emphasis markers and image links are
/// simplified; anything else is shown as written. Several blank lines become one.
pub fn markdown_lite(body: &str) -> Vec<Line> {
    let body = strip_html_comments(&body.replace("\r\n", "\n"));
    let mut out = Vec::new();
    let mut in_code = false;
    for raw in body.lines() {
        let t = raw.trim_end();
        if t.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            out.push(Line::Code(t.to_string()));
            continue;
        }
        let line = strip_tags(t);
        let trimmed = line.trim();
        let line = if trimmed.is_empty() {
            Line::Blank
        } else if let Some(h) = trimmed.strip_prefix('#') {
            Line::Heading(inline(h.trim_start_matches('#').trim()))
        } else if let Some(b) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            Line::Bullet(inline(b))
        } else {
            Line::Text(inline(trimmed))
        };
        if line == Line::Blank && matches!(out.last(), None | Some(Line::Blank)) {
            continue;
        }
        out.push(line);
    }
    while out.last() == Some(&Line::Blank) {
        out.pop();
    }
    out
}

fn strip_html_comments(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        match rest[start..].find("-->") {
            Some(end) => rest = &rest[start + end + 3..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// Drops `<tag ...>` and `</tag>`, keeping the text between. A `<` not followed by a letter or `/`
/// is text (`a < b`).
fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '<'
            && s[i + 1..]
                .chars()
                .next()
                .is_some_and(|n| n.is_ascii_alphabetic() || n == '/')
            && let Some(end) = s[i..].find('>')
        {
            while let Some(&(j, _)) = chars.peek() {
                if j > i + end {
                    break;
                }
                chars.next();
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// `**bold**` and `` `code` `` lose their markers; `![alt](url)` becomes `alt`; `[text](url)`
/// becomes `text`.
fn inline(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let (before, after) = rest.split_at(open);
        let image = before.ends_with('!');
        out.push_str(before.strip_suffix('!').unwrap_or(before));
        match (after.find("]("), after.find(')')) {
            (Some(mid), Some(close)) if mid < close => {
                if !image || mid > 1 {
                    out.push_str(&after[1..mid]);
                }
                rest = &after[close + 1..];
            }
            _ => {
                out.push('[');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "")
}

/// The title and body a new pull request starts with: one commit gives its subject and body;
/// several give the branch name as a sentence and a list of their subjects (oldest first, as
/// `subjects` is given).
pub fn prefill(branch: &str, subjects: &[String], single_body: &str) -> (String, String) {
    match subjects {
        [one] => (one.clone(), single_body.trim().to_string()),
        _ => {
            let title = humanize_branch(branch);
            let body = subjects
                .iter()
                .map(|s| format!("- {s}"))
                .collect::<Vec<_>>()
                .join("\n");
            (title, body)
        }
    }
}

/// `feat/add-login_page` -> `Add login page`.
pub fn humanize_branch(branch: &str) -> String {
    let last = branch.rsplit('/').next().unwrap_or(branch);
    let words: String = last
        .chars()
        .map(|c| if c == '-' || c == '_' { ' ' } else { c })
        .collect();
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut c = words.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => branch.to_string(),
    }
}

/// Issue numbers typed as `12, #15 7`; anything that is not a number is left out.
pub fn issue_numbers(s: &str) -> Vec<u64> {
    s.split(|c: char| c == ',' || c.is_whitespace())
        .filter_map(|t| t.trim().trim_start_matches('#').parse().ok())
        .filter(|n| *n > 0)
        .collect()
}

/// Adds a `Closes #n` line per issue not already linked, so GitHub links them and closes them
/// when the pull request is merged.
pub fn body_with_issues(body: &str, issues: &[u64]) -> String {
    let body = body.trim_end();
    let new: Vec<String> = issues
        .iter()
        .map(|n| format!("Closes #{n}"))
        .filter(|line| !body.lines().any(|l| l.trim().eq_ignore_ascii_case(line)))
        .collect();
    match (body.is_empty(), new.is_empty()) {
        (_, true) => body.to_string(),
        (true, false) => new.join("\n"),
        (false, false) => format!("{body}\n\n{}", new.join("\n")),
    }
}

/// Comma- or space-separated names (`alice, org/team`), empty ones dropped.
pub fn names(s: &str) -> Vec<String> {
    s.split(|c: char| c == ',' || c.is_whitespace())
        .map(|t| t.trim().trim_start_matches('@').to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_lite_reads_the_common_shapes() {
        let body = include_str!("fixtures/pr_view.json");
        let pr = crate::forge::github::model::parse_pr_view(body.as_bytes()).unwrap();
        assert_eq!(
            markdown_lite(&pr.body),
            [
                Line::Heading("Summary".into()),
                Line::Blank,
                Line::Text("Adds a thing.".into()),
                Line::Blank,
                Line::Bullet("one".into()),
                Line::Bullet("two".into()),
                Line::Blank,
                Line::Code("gh pr view".into()),
                Line::Blank,
                Line::Text("Closes #12".into()),
            ]
        );
    }

    #[test]
    fn markdown_lite_drops_html_and_simplifies_links() {
        let body = "<!-- hidden\nstill hidden -->\n<details>\n<summary>Commits</summary>\n\n\n\
                    Bumps [x](https://e/x) **now** ![badge](https://b) `a < b`\n</details>\n";
        assert_eq!(
            markdown_lite(body),
            [
                Line::Text("Commits".into()),
                Line::Blank,
                Line::Text("Bumps x now badge a < b".into()),
            ]
        );
        assert!(markdown_lite("").is_empty());
        assert_eq!(
            markdown_lite("[not a link"),
            [Line::Text("[not a link".into())]
        );
    }

    #[test]
    fn prefill_from_commits() {
        let one = vec!["Fix the parser".to_string()];
        assert_eq!(
            prefill("fix/parser", &one, "Because.\n"),
            ("Fix the parser".into(), "Because.".into())
        );
        let two = vec!["a".to_string(), "b".to_string()];
        assert_eq!(
            prefill("feat/add-login_page", &two, ""),
            ("Add login page".into(), "- a\n- b".into())
        );
        assert_eq!(prefill("main", &[], ""), ("Main".into(), String::new()));
        assert_eq!(humanize_branch("---"), "---");
    }

    #[test]
    fn issues_are_linked_once() {
        assert_eq!(issue_numbers("12, #15 x 0 #"), [12, 15]);
        assert_eq!(body_with_issues("", &[3]), "Closes #3");
        assert_eq!(
            body_with_issues("Body.\n", &[3, 4]),
            "Body.\n\nCloses #3\nCloses #4"
        );
        assert_eq!(
            body_with_issues("Body.\n\nCloses #3", &[3]),
            "Body.\n\nCloses #3"
        );
        assert_eq!(body_with_issues("Body.", &[]), "Body.");
    }

    #[test]
    fn names_split_on_commas_and_spaces() {
        assert_eq!(
            names(" @alice, org/team  bob,"),
            ["alice", "org/team", "bob"]
        );
        assert!(names(" , ").is_empty());
    }
}
