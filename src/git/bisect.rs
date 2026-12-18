//! A guided bisect (N2h): start from a bad and a good commit, mark each step good, bad or skip,
//! see how many commits and steps are left, or hand git a test command (`git bisect run`).
//! Every step runs the user's git; the state is read from git's own refs (`refs/bisect/*`).

use super::repo::Repo;
use super::{GitError, Mode};

/// A step's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Good,
    Bad,
    Skip,
}

impl Mark {
    pub fn word(self) -> &'static str {
        match self {
            Mark::Good => "good",
            Mark::Bad => "bad",
            Mark::Skip => "skip",
        }
    }
}

/// Where a bisect stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bisect {
    /// The commit git checked out to test next (None once found).
    pub current: Option<String>,
    /// Commits still in the range.
    pub remaining: usize,
    /// About how many more steps.
    pub steps: usize,
    /// The newest commit marked bad.
    pub bad: Option<String>,
    /// Commits marked good.
    pub good: Vec<String>,
    /// The first bad commit, once git has found it.
    pub found: Option<String>,
    /// Every commit still possible: reachable from the bad commit and from no good one, the
    /// bad end included (`git rev-list <bad> --not <good>...`), at most [`MAX_RANGE`].
    pub range: std::collections::HashSet<String>,
}

/// The most commits kept in [`Bisect::range`] for shading; a larger range is shaded in part.
pub const MAX_RANGE: usize = 50_000;

/// Object ids from `git rev-list` output, one per line. Pure.
pub fn parse_ids(text: &str) -> std::collections::HashSet<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_string)
        .collect()
}

/// `git rev-list --bisect-vars` output: `bisect_rev=...`, `bisect_nr=N` (left after this step),
/// `bisect_all=N`, `bisect_steps=N`. Gives (next commit, commits in range, steps). Pure.
pub fn parse_vars(text: &str) -> (Option<String>, usize, usize) {
    let mut rev = None;
    let (mut all, mut steps) = (0, 0);
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim().trim_matches('\'');
        match k.trim() {
            "bisect_rev" => rev = (!v.is_empty()).then(|| v.to_string()),
            "bisect_all" => all = v.parse().unwrap_or(0),
            "bisect_steps" => steps = v.parse().unwrap_or(0),
            _ => {}
        }
    }
    (rev, all, steps)
}

/// The first bad commit git names in a bisect step's output (`<id> is the first bad commit`).
/// Pure.
pub fn parse_found(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        l.strip_suffix(" is the first bad commit")
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit()))
    })
}

impl Repo {
    /// Whether a bisect is in progress (git's `BISECT_START` file exists).
    pub async fn bisecting(&self) -> bool {
        self.git_path("BISECT_START")
            .await
            .is_ok_and(|p| p.exists())
    }

    /// The bisect's state, or None when none is in progress.
    pub async fn bisect_state(&self) -> Result<Option<Bisect>, GitError> {
        self.bisect_state_if(self.bisecting().await).await
    }

    /// [`Repo::bisect_state`] when whether a bisect runs is already known.
    pub async fn bisect_state_if(&self, bisecting: bool) -> Result<Option<Bisect>, GitError> {
        if !bisecting {
            return Ok(None);
        }
        let refs = self
            .git
            .run_async(
                [
                    "for-each-ref",
                    "--format=%(refname)%00%(objectname)",
                    "refs/bisect/",
                ],
                Mode::Background,
            )
            .await?;
        let mut st = Bisect::default();
        for line in String::from_utf8_lossy(&refs).lines() {
            let Some((name, id)) = line.split_once('\0') else {
                continue;
            };
            if name == "refs/bisect/bad" {
                st.bad = Some(id.to_string());
            } else if name.starts_with("refs/bisect/good-") {
                st.good.push(id.to_string());
            }
        }
        if let (Some(bad), false) = (&st.bad, st.good.is_empty()) {
            let mut args = vec![
                "rev-list".to_string(),
                "--bisect-vars".into(),
                bad.clone(),
                "--not".into(),
            ];
            args.extend(st.good.iter().cloned());
            let vars = self.git.run_async(args.clone(), Mode::Background).await?;
            args.remove(1);
            args.insert(1, format!("--max-count={MAX_RANGE}"));
            st.range = parse_ids(&String::from_utf8_lossy(
                &self.git.run_async(args, Mode::Background).await?,
            ));
            let (rev, all, steps) = parse_vars(&String::from_utf8_lossy(&vars));
            st.remaining = all;
            st.steps = steps;
            if all <= 1 {
                st.found = Some(bad.clone());
            } else {
                st.current = rev;
            }
        }
        Ok(Some(st))
    }

    /// Starts a bisect between `bad` (has the problem) and `good` (does not); git checks out the
    /// first commit to test. Returns what git said.
    pub async fn bisect_start(&self, bad: &str, good: &str) -> Result<String, GitError> {
        let out = self
            .git
            .run_async(["bisect", "start", bad, good, "--"], Mode::User)
            .await?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// Marks the commit being tested (or `rev`); returns what git said (the next commit, or the
    /// first bad one).
    pub async fn bisect_mark(&self, mark: Mark, rev: Option<&str>) -> Result<String, GitError> {
        let mut args = vec!["bisect".to_string(), mark.word().into()];
        args.extend(rev.map(str::to_string));
        let out = self.git.run_async(args, Mode::User).await?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// Ends the bisect and goes back to where it started.
    pub async fn bisect_reset(&self) -> Result<(), GitError> {
        self.git.run_async(["bisect", "reset"], Mode::User).await?;
        Ok(())
    }

    /// Lets git test each step with `command` (exit 0 good, 125 skip, other bad): `git bisect
    /// run` with the command as an argument vector, never a shell. Returns git's output.
    pub async fn bisect_run(&self, command: &[String]) -> Result<String, GitError> {
        let mut args = vec!["bisect".to_string(), "run".into()];
        args.extend(command.iter().cloned());
        let out = self.git.run_async(args, Mode::User).await?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn bisect_vars_and_the_found_line_parse() {
        let (rev, all, steps) = parse_vars(
            "bisect_rev='abc'\nbisect_nr=3\nbisect_good=1\nbisect_bad=2\nbisect_all=8\nbisect_steps=2\n",
        );
        assert_eq!((rev.as_deref(), all, steps), (Some("abc"), 8, 2));
        assert_eq!(
            parse_found("Bisecting...\n0123abcd is the first bad commit\ncommit 0123abcd\n")
                .as_deref(),
            Some("0123abcd")
        );
        assert_eq!(parse_found("Bisecting: 3 revisions left"), None);
        let ids = parse_ids("abc1\n\nnot an id\ndef2\n");
        assert_eq!(ids.len(), 2);
        assert!(ids.contains("abc1") && ids.contains("def2"));
    }

    /// Ten commits; commit 6 writes "bad" into f.
    fn history(dir: &std::path::Path) -> Vec<String> {
        init(dir);
        let mut ids = Vec::new();
        for i in 0..10 {
            let text = if i >= 6 { "bad\n" } else { "good\n" };
            std::fs::write(dir.join("f"), format!("{text}{i}\n")).unwrap();
            git(dir, &["add", "f"]);
            git(dir, &["commit", "-q", "-m", &format!("c{i}")]);
            ids.push(git(dir, &["rev-parse", "HEAD"]).trim().to_string());
        }
        ids
    }

    #[test]
    fn a_guided_bisect_finds_the_first_bad_commit() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let ids = history(dir);
        let repo = user_repo(dir);
        assert_eq!(repo.bisect_state().wait().unwrap(), None);
        repo.bisect_start(&ids[9], &ids[0]).wait().unwrap();
        let mut found = None;
        for _ in 0..10 {
            let st = repo.bisect_state().wait().unwrap().unwrap();
            if let Some(f) = st.found {
                found = Some(f);
                break;
            }
            assert!(st.remaining > 1);
            // The range holds the bad end and never a good one.
            assert!(st.range.contains(st.bad.as_ref().unwrap()));
            assert!(st.good.iter().all(|g| !st.range.contains(g)));
            assert!(st.range.len() >= st.remaining);
            let text = std::fs::read_to_string(dir.join("f")).unwrap();
            let mark = if text.starts_with("bad") {
                Mark::Bad
            } else {
                Mark::Good
            };
            repo.bisect_mark(mark, None).wait().unwrap();
        }
        assert_eq!(found.as_deref(), Some(ids[6].as_str()));
        repo.bisect_reset().wait().unwrap();
        assert!(!repo.bisecting().wait());
    }

    #[test]
    fn a_bisect_run_uses_the_test_command() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let ids = history(dir);
        let repo = user_repo(dir);
        repo.bisect_start(&ids[9], &ids[0]).wait().unwrap();
        // Exits 0 (good) while the file still says good, 1 (bad) after.
        let cmd = crate::git::ops::command_words("git grep --quiet good -- f").unwrap();
        repo.bisect_run(&cmd).wait().unwrap();
        let st = repo.bisect_state().wait().unwrap().unwrap();
        assert_eq!(st.found.as_deref(), Some(ids[6].as_str()));
        repo.bisect_reset().wait().unwrap();
    }
}
