//! Pure text helpers for pull requests: the title and body a new pull request starts with, and
//! issue links in a body. Descriptions are drawn by `ui::markdown`.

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
