//! Commit message help (N2g): the conventional-commit types, the issue key a branch name
//! carries, and git's `commit.template`. Pure, so the commit box, `git-eze-cli commit-help`
//! and the tests agree.

/// The conventional-commit types offered, with what each is for.
pub const TYPES: &[(&str, &str)] = &[
    ("feat", "A new feature"),
    ("fix", "A bug fix"),
    ("docs", "Documentation only"),
    (
        "refactor",
        "A change that neither fixes a bug nor adds a feature",
    ),
    ("test", "Adding or fixing tests"),
    ("chore", "Build, tooling or upkeep"),
    ("perf", "A faster way, same behaviour"),
    ("style", "Formatting, no code change"),
    ("ci", "Continuous integration"),
    ("build", "The build system or dependencies"),
    ("revert", "Takes back an earlier commit"),
];

/// The issue key in a branch name: `feature/ABC-123-thing` gives `ABC-123` (letters, a dash,
/// digits; the letters upper-cased). None when the name has none.
pub fn issue_key(branch: &str) -> Option<String> {
    for part in branch.split(['/', '_', '.']) {
        let pieces: Vec<&str> = part.split('-').collect();
        for w in pieces.windows(2) {
            let (letters, digits) = (w[0], w[1]);
            let ok_letters = !letters.is_empty()
                && letters
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic())
                && letters.chars().all(|c| c.is_ascii_alphanumeric())
                && letters.len() <= 10;
            let ok_digits = !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit());
            if ok_letters && ok_digits {
                return Some(format!("{}-{digits}", letters.to_ascii_uppercase()));
            }
        }
    }
    None
}

/// The summary with its conventional type set to `ty`: an existing `type:` or `type(scope):`
/// prefix is replaced (its scope and `!` kept), else the type goes first. An issue key prefix
/// stays in front.
pub fn with_type(summary: &str, ty: &str) -> String {
    let (key, rest) = split_key(summary);
    let rest = rest.trim_start();
    let body = match conventional_prefix(rest) {
        Some((_, tail, end)) => format!("{ty}{tail}: {}", rest[end..].trim_start()),
        None => format!("{ty}: {rest}"),
    };
    match key {
        Some(k) => format!("{k} {body}"),
        None => body,
    }
}

/// `ABC-123: ` at the start of a summary, and the rest.
fn split_key(summary: &str) -> (Option<&str>, &str) {
    if let Some((head, rest)) = summary.split_once(": ")
        && issue_key(head).as_deref() == Some(head)
    {
        return (Some(&summary[..head.len() + 1]), rest);
    }
    (None, summary)
}

/// A `type(scope)!:` prefix: (type, the part after the type up to the colon, the index after
/// the colon).
fn conventional_prefix(s: &str) -> Option<(&str, &str, usize)> {
    let colon = s.find(':')?;
    let head = &s[..colon];
    let ty_end = head.find(['(', '!']).unwrap_or(head.len());
    let ty = &head[..ty_end];
    if ty.is_empty() || !ty.chars().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    if !TYPES.iter().any(|(t, _)| *t == ty) {
        return None;
    }
    Some((ty, &head[ty_end..], colon + 1))
}

/// The summary a new commit starts with on `branch`: `ABC-123: ` when the name has a key.
pub fn prefill(branch: Option<&str>) -> Option<String> {
    branch.and_then(issue_key).map(|k| format!("{k}: "))
}

/// A `commit.template` file's text without git's comment lines, trimmed; None when that leaves
/// nothing.
pub fn template_text(raw: &str) -> Option<String> {
    let kept: Vec<&str> = raw.lines().filter(|l| !l.starts_with('#')).collect();
    let t = kept.join("\n").trim().to_string();
    (!t.is_empty()).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_keys_come_from_branch_names() {
        assert_eq!(issue_key("feature/ABC-123-x").as_deref(), Some("ABC-123"));
        assert_eq!(issue_key("abc-42").as_deref(), Some("ABC-42"));
        assert_eq!(issue_key("fix/proj2-7_thing").as_deref(), Some("PROJ2-7"));
        assert_eq!(issue_key("main"), None);
        assert_eq!(issue_key("release/1.2"), None);
        assert_eq!(issue_key("feature/new-thing"), None);
    }

    #[test]
    fn the_type_replaces_any_prefix_and_keeps_scope_and_key() {
        assert_eq!(with_type("add login", "feat"), "feat: add login");
        assert_eq!(with_type("fix: add login", "feat"), "feat: add login");
        assert_eq!(
            with_type("fix(ui)!: add login", "docs"),
            "docs(ui)!: add login"
        );
        assert_eq!(
            with_type("ABC-1: add login", "fix"),
            "ABC-1: fix: add login"
        );
        assert_eq!(with_type("ABC-1: feat: x", "fix"), "ABC-1: fix: x");
        // Not a known type: left as text.
        assert_eq!(with_type("Note: x", "fix"), "fix: Note: x");
        assert_eq!(with_type("", "feat"), "feat: ");
    }

    #[test]
    fn prefill_and_template() {
        assert_eq!(prefill(Some("feature/ABC-9-x")).as_deref(), Some("ABC-9: "));
        assert_eq!(prefill(None), None);
        assert_eq!(
            template_text("Why:\n# a comment\n\nHow:\n").as_deref(),
            Some("Why:\n\nHow:")
        );
        assert_eq!(template_text("# only\n\n"), None);
    }
}
