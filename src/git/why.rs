//! "What happened here?" (N2d): for a line (or lines) of a file, who last changed it (blame),
//! every commit that changed it (`git log -L`), and the change request that brought the change
//! in, read from the merge or squash commit's subject and then asked of the `Forge`.

use super::repo::Repo;
use super::{GitError, Mode};

/// One commit of a line's history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineCommit {
    pub id: String,
    pub author: String,
    pub time: i64,
    pub subject: String,
}

const SEP: char = '\u{1f}';
const REC: char = '\u{1e}';

/// `git log -L` with a format whose records start with `\x1e`: the header fields then the patch,
/// which is ignored. Pure.
pub fn parse_line_log(text: &str) -> Vec<LineCommit> {
    text.split(REC)
        .filter_map(|rec| {
            let head = rec.lines().next()?;
            let mut f = head.split(SEP);
            let id = f.next()?.trim().to_string();
            if id.is_empty() {
                return None;
            }
            Some(LineCommit {
                id,
                author: f.next()?.to_string(),
                time: f.next()?.parse().unwrap_or(0),
                subject: f.next().unwrap_or_default().to_string(),
            })
        })
        .collect()
}

/// The change request number a merge or squash subject names: `Merge pull request #12 from
/// ...`, `Merged PR 12: ...` (Azure), `Merge branch 'x' into 'main'` with `See merge request
/// !12` is not in a subject, and `Title (#12)` (a squash). Pure.
pub fn change_request_number(subject: &str) -> Option<u64> {
    let digits = |s: &str| -> Option<u64> {
        let d: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
        d.parse().ok()
    };
    if let Some(rest) = subject.strip_prefix("Merge pull request #") {
        return digits(rest);
    }
    if let Some(rest) = subject.strip_prefix("Merged PR ") {
        return digits(rest);
    }
    let t = subject.trim_end();
    if t.ends_with(')')
        && let Some(open) = t.rfind("(#")
    {
        let inner = &t[open + 2..t.len() - 1];
        if !inner.is_empty() && inner.chars().all(|c| c.is_ascii_digit()) {
            return inner.parse().ok();
        }
    }
    None
}

impl Repo {
    /// Every commit that changed lines `from..=to` of `path` (as they are at HEAD), newest first
    /// (`git log -L`). At most `limit`.
    pub async fn line_history(
        &self,
        path: &str,
        from: u32,
        to: u32,
        limit: usize,
    ) -> Result<Vec<LineCommit>, GitError> {
        let out = self
            .git
            .run_async(
                [
                    "log".to_string(),
                    format!("-n{limit}"),
                    format!("--format={REC}%H{SEP}%an{SEP}%at{SEP}%s"),
                    format!("-L{from},{to}:{path}"),
                ],
                Mode::Background,
            )
            .await?;
        Ok(parse_line_log(&String::from_utf8_lossy(&out)))
    }

    /// The change request number that brought `id` into the current branch: the first merge on
    /// the way from `id` to HEAD that brought it in (`id` reachable from the merge but not from
    /// its first parent) whose subject names one, else `id`'s own subject (a squash).
    pub async fn change_request_of(&self, id: &str) -> Result<Option<u64>, GitError> {
        let own = self
            .git
            .run_async(["log", "-n1", "--format=%s", id, "--"], Mode::Background)
            .await?;
        let merges = self
            .git
            .run_async(
                [
                    "log".to_string(),
                    "--merges".into(),
                    "--ancestry-path".into(),
                    "--reverse".into(),
                    format!("--format=%P{SEP}%s"),
                    format!("{id}..HEAD"),
                    "--".into(),
                ],
                Mode::Background,
            )
            .await
            .unwrap_or_default();
        for line in String::from_utf8_lossy(&merges).lines() {
            let Some((parents, subject)) = line.split_once(SEP) else {
                continue;
            };
            let Some(first) = parents.split_whitespace().next() else {
                continue;
            };
            let on_mainline = self.is_ancestor(id, first).await.unwrap_or(false);
            if on_mainline {
                continue; // Already there before this merge.
            }
            // The merge that brought it in: its number, or none to find.
            return Ok(change_request_number(subject)
                .or_else(|| change_request_number(String::from_utf8_lossy(&own).trim())));
        }
        Ok(change_request_number(String::from_utf8_lossy(&own).trim()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn change_request_numbers_come_from_merge_and_squash_subjects() {
        assert_eq!(
            change_request_number("Merge pull request #42 from me/branch"),
            Some(42)
        );
        assert_eq!(change_request_number("Merged PR 7: thing"), Some(7));
        assert_eq!(change_request_number("Add login (#123)"), Some(123));
        assert_eq!(change_request_number("Add login (#abc)"), None);
        assert_eq!(change_request_number("Fix #12 in parser"), None);
    }

    #[test]
    fn a_line_log_keeps_the_headers_and_skips_the_patches() {
        let text = format!(
            "{REC}aaa{SEP}Ann{SEP}100{SEP}second\n\ndiff --git a/f b/f\n@@ -1 +1 @@\n-x\n+y\n\
             {REC}bbb{SEP}Bob{SEP}50{SEP}first\n\ndiff --git a/f b/f\n"
        );
        let got = parse_line_log(&text);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].id, "aaa");
        assert_eq!(got[1].author, "Bob");
        assert_eq!(got[1].time, 50);
    }

    #[test]
    fn finds_a_lines_history_and_the_change_request_that_merged_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        std::fs::write(dir.join("f"), "a\nb\nc\n").unwrap();
        git(dir, &["add", "f"]);
        git(dir, &["commit", "-q", "-m", "first"]);
        git(dir, &["switch", "-q", "-c", "topic"]);
        std::fs::write(dir.join("f"), "a\nB\nc\n").unwrap();
        git(dir, &["commit", "-q", "-am", "change b"]);
        git(dir, &["switch", "-q", "main"]);
        git(
            dir,
            &[
                "merge",
                "-q",
                "--no-ff",
                "-m",
                "Merge pull request #9 from me/topic",
                "topic",
            ],
        );
        let repo = user_repo(dir);
        let h = repo.line_history("f", 2, 2, 10).wait().unwrap();
        let subjects: Vec<&str> = h.iter().map(|c| c.subject.as_str()).collect();
        assert_eq!(subjects, ["change b", "first"]);
        assert_eq!(repo.change_request_of(&h[0].id).wait().unwrap(), Some(9));
        assert_eq!(repo.change_request_of(&h[1].id).wait().unwrap(), None);
    }
}
