//! History writes from the commit menu and the left panel: reset, revert, cherry-pick, reword the
//! last commit, drop a commit, merge and rebase, export and apply patches, the in-progress
//! operation (continue / abort), and comparing a commit with the working tree. Every write runs in
//! `Mode::User`; revisions are followed by `--` where git allows it.

use std::path::Path;

use super::diff::{self, ChangedFile};
use super::ops::MessageFile;
use super::repo::Repo;
use super::{GitError, Mode};

/// How far `git reset` goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetMode {
    /// Moves the branch only; the changes stay staged.
    Soft,
    /// Moves the branch and the staging area; the changes stay in the files.
    Mixed,
    /// Moves everything: uncommitted changes and the commits left behind are thrown away.
    Hard,
}

impl ResetMode {
    pub fn flag(self) -> &'static str {
        match self {
            ResetMode::Soft => "--soft",
            ResetMode::Mixed => "--mixed",
            ResetMode::Hard => "--hard",
        }
    }
}

/// A multi-step operation git has paused (conflicts, or waiting to be continued).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InProgress {
    Merge,
    CherryPick,
    Revert,
    Rebase,
    /// `git am` (applying a patch series).
    Am,
}

impl InProgress {
    /// The git subcommand that continues or aborts it.
    fn command(self) -> &'static str {
        match self {
            InProgress::Merge => "merge",
            InProgress::CherryPick => "cherry-pick",
            InProgress::Revert => "revert",
            InProgress::Rebase => "rebase",
            InProgress::Am => "am",
        }
    }
}

/// Which operation is in progress, from which of git's marker paths exist (`rebase-apply` with
/// `applying` inside is `git am`). Pure, so the order is tested.
pub fn in_progress_from(exists: impl Fn(&str) -> bool) -> Option<InProgress> {
    if exists("rebase-merge") {
        Some(InProgress::Rebase)
    } else if exists("rebase-apply/applying") {
        Some(InProgress::Am)
    } else if exists("rebase-apply") {
        Some(InProgress::Rebase)
    } else if exists("CHERRY_PICK_HEAD") {
        Some(InProgress::CherryPick)
    } else if exists("REVERT_HEAD") {
        Some(InProgress::Revert)
    } else if exists("MERGE_HEAD") {
        Some(InProgress::Merge)
    } else {
        None
    }
}

/// Where a paused rebase is: "commit 2 of 3" on which branch, and the commit it is applying.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebaseProgress {
    /// The commit being applied, counted from 1.
    pub step: usize,
    pub total: usize,
    /// The branch being rebased (`topic`), or none on a detached HEAD.
    pub branch: Option<String>,
    /// The first line of the commit being applied.
    pub subject: Option<String>,
}

/// Reads git's own rebase state files: `msgnum`/`end` in `rebase-merge`, `next`/`last` in
/// `rebase-apply`, `head-name` (`refs/heads/topic`, or `detached HEAD`) and `message`. Pure:
/// `read` gives a file's text by name.
pub fn rebase_progress_from(read: impl Fn(&str) -> Option<String>) -> Option<RebaseProgress> {
    let num = |names: [&str; 2]| {
        names
            .iter()
            .find_map(|n| read(n))
            .and_then(|t| t.trim().parse::<usize>().ok())
    };
    let step = num(["msgnum", "next"])?;
    let total = num(["end", "last"])?;
    let branch = read("head-name")
        .map(|t| t.trim().to_string())
        .and_then(|h| h.strip_prefix("refs/heads/").map(str::to_string));
    let subject = read("message").and_then(|m| {
        m.lines()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim().to_string())
    });
    Some(RebaseProgress {
        step: step.min(total.max(1)),
        total,
        branch,
        subject,
    })
}

/// What [`Repo::state_paths`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatePaths {
    pub in_progress: Option<InProgress>,
    /// Where a paused rebase is, when one is.
    pub rebase: Option<RebaseProgress>,
    pub bisecting: bool,
    pub hooks_dir: std::path::PathBuf,
}

/// A file name for a commit's patch: `0123abcd-fix-the-thing.patch`.
pub fn patch_file_name(id: &str, subject: &str) -> String {
    let mut slug = String::new();
    for c in subject.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 40 {
            break;
        }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        format!("{}.patch", &id[..id.len().min(8)])
    } else {
        format!("{}-{slug}.patch", &id[..id.len().min(8)])
    }
}

/// The GitHub page of a commit, from `owner/repo`.
pub fn github_commit_url(repo: &str, id: &str) -> String {
    format!("https://github.com/{repo}/commit/{id}")
}

/// The GitHub page of a branch, from `owner/repo`.
pub fn github_branch_url(repo: &str, branch: &str) -> String {
    format!("https://github.com/{repo}/tree/{}", encode_path(branch))
}

/// A permanent GitHub link to a file as it is in commit `id`, optionally to one line.
pub fn github_file_url(repo: &str, id: &str, path: &str, line: Option<u32>) -> String {
    let anchor = line.map(|l| format!("#L{l}")).unwrap_or_default();
    format!(
        "https://github.com/{repo}/blob/{id}/{}{anchor}",
        encode_path(path)
    )
}

/// Percent-encodes everything in a URL path but unreserved characters and `/` (UTF-8 bytes).
pub fn encode_path(text: &str) -> String {
    let mut enc = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                enc.push(b as char)
            }
            _ => enc.push_str(&format!("%{b:02X}")),
        }
    }
    enc
}

/// A patch file in the mailbox form `git format-patch` writes (applied as commits with `git am`),
/// rather than a plain diff (applied to the files with `git apply`).
pub fn is_mailbox_patch(text: &str) -> bool {
    text.starts_with("From ") && text.lines().take(20).any(|l| l.starts_with("Subject:"))
}

/// One file a patch touches, from `git apply --numstat -z`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatchFileStat {
    pub path: String,
    /// `None` for a binary file.
    pub added: Option<u32>,
    pub removed: Option<u32>,
}

/// Parses `git apply --numstat -z`: `added\tremoved\tpath\0`, or `added\tremoved\t\0old\0new\0`
/// for a rename; binary files show `-` counts.
pub fn parse_numstat(bytes: &[u8]) -> Result<Vec<PatchFileStat>, GitError> {
    let text = String::from_utf8_lossy(bytes);
    let mut fields = text.split('\0');
    let mut out = Vec::new();
    while let Some(head) = fields.next() {
        let head = head.trim_start_matches('\n');
        if head.is_empty() {
            continue;
        }
        let mut parts = head.splitn(3, '\t');
        let (Some(a), Some(r), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            return Err(GitError::Parse {
                what: "numstat",
                detail: head.chars().take(200).collect(),
            });
        };
        let path = if path.is_empty() {
            let _old = fields.next();
            fields.next().unwrap_or_default().to_string()
        } else {
            path.to_string()
        };
        out.push(PatchFileStat {
            path,
            added: a.parse().ok(),
            removed: r.parse().ok(),
        });
    }
    Ok(out)
}

/// What applying a patch file would do, shown before it is applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatchPreview {
    pub files: Vec<PatchFileStat>,
    /// Commits from a mailbox patch (`git am`), not just file changes.
    pub as_commits: bool,
    /// `None` when it applies cleanly; otherwise git's reason.
    pub problem: Option<String>,
}

impl Repo {
    async fn user_run(&self, args: &[&str]) -> Result<(), GitError> {
        self.git
            .run_async(args.iter().copied(), Mode::User)
            .await
            .map(|_| ())
    }

    /// The same runner with `GIT_EDITOR` set to a no-op, for commands that would open an editor on
    /// the message git already prepared (continue, revert).
    fn no_editor(&self) -> super::Runner {
        let mut r = self.git.clone();
        r.env.push(("GIT_EDITOR".into(), "true".into()));
        r
    }

    /// Moves the checked-out branch (or a detached HEAD) to `target`.
    pub async fn reset(&self, target: &str, mode: ResetMode) -> Result<(), GitError> {
        self.backup_head("reset").await?;
        self.user_run(&["reset", "-q", mode.flag(), target, "--"])
            .await
    }

    /// Commits that undo `id`. A merge is reverted against its first parent (the branch it was
    /// merged into). Conflicts leave a revert in progress.
    pub async fn revert(&self, id: &str, is_merge: bool) -> Result<(), GitError> {
        let mut args = vec!["revert", "--no-edit"];
        if is_merge {
            args.extend(["-m", "1"]);
        }
        args.push(id);
        self.no_editor()
            .run_async(args, Mode::User)
            .await
            .map(|_| ())
    }

    /// Copies commits onto the current branch, oldest first. Conflicts leave a cherry-pick in
    /// progress.
    pub async fn cherry_pick(&self, ids: &[String], is_merge: bool) -> Result<(), GitError> {
        let mut args: Vec<String> = vec!["cherry-pick".into()];
        if is_merge {
            args.extend(["-m".into(), "1".into()]);
        }
        args.extend(ids.iter().cloned());
        self.no_editor()
            .run_async(args, Mode::User)
            .await
            .map(|_| ())
    }

    /// Rewrites the last commit's message only: whatever is staged stays staged (`--only`).
    /// As [`Repo::reword_head`], for a message written against commit `id`: refuses when HEAD has
    /// moved since, or another commit would get its words.
    pub async fn reword_if_head(&self, id: &str, message: &str) -> Result<(), GitError> {
        if self.resolve_commit("HEAD").await? != id {
            return Err(GitError::Other(
                "the branch has moved on since you started typing".into(),
            ));
        }
        self.reword_head(message).await
    }

    pub async fn reword_head(&self, message: &str) -> Result<(), GitError> {
        let file = MessageFile::new(message).map_err(|e| GitError::Other(e.to_string()))?;
        let path = file.path.to_string_lossy().into_owned();
        self.user_run(&["commit", "--amend", "--only", "--allow-empty", "-F", &path])
            .await
    }

    /// Why `id` cannot be dropped with a plain rebase, if it cannot: it must be on the current
    /// branch, not the first commit, not a merge, with no merges after it.
    pub async fn drop_blocker(&self, id: &str) -> Result<Option<&'static str>, GitError> {
        let on_branch = match self
            .git
            .run_async(
                ["merge-base", "--is-ancestor", id, "HEAD"],
                Mode::Background,
            )
            .await
        {
            Ok(_) => true,
            Err(GitError::Failed { code: Some(1), .. }) => false,
            Err(e) => return Err(e),
        };
        if !on_branch {
            return Ok(Some("not-on-branch"));
        }
        let parents = self
            .git
            .run_async(
                ["rev-list", "--parents", "-n", "1", id, "--"],
                Mode::Background,
            )
            .await?;
        match String::from_utf8_lossy(&parents).split_whitespace().count() {
            1 => return Ok(Some("root")),
            2 => {}
            _ => return Ok(Some("merge")),
        }
        let range = format!("{id}..HEAD");
        let merges = self
            .git
            .run_async(
                ["rev-list", "--merges", "--count", &range, "--"],
                Mode::Background,
            )
            .await?;
        if String::from_utf8_lossy(&merges).trim() != "0" {
            return Ok(Some("merges-after"));
        }
        Ok(None)
    }

    /// Removes one commit from the current branch by replaying the commits after it onto its
    /// parent (`git rebase --onto id^ id`). Uncommitted changes are set aside and put back
    /// (`--autostash`). Conflicts leave a rebase in progress.
    pub async fn drop_commit(&self, id: &str) -> Result<(), GitError> {
        self.backup_head("drop").await?;
        let parent = format!("{id}^");
        self.no_editor()
            .run_async(["rebase", "--autostash", "--onto", &parent, id], Mode::User)
            .await
            .map(|_| ())
    }

    /// Merges `branch` into the current branch (a merge commit only when needed).
    pub async fn merge(&self, branch: &str) -> Result<(), GitError> {
        self.backup_head("merge").await?;
        self.no_editor()
            .run_async(["merge", "--no-edit", branch], Mode::User)
            .await
            .map(|_| ())
    }

    /// Moves the current branch forward to `full_ref` (`refs/heads/x`), never making a merge
    /// commit: git refuses when the two have parted.
    pub async fn fast_forward(&self, full_ref: &str) -> Result<(), GitError> {
        self.backup_head("fast-forward").await?;
        self.git
            .run_async(["merge", "--ff-only", full_ref], Mode::User)
            .await
            .map(|_| ())
    }

    /// Replays the current branch's own commits on top of `onto`.
    pub async fn rebase_onto(&self, onto: &str) -> Result<(), GitError> {
        self.backup_head("rebase").await?;
        self.no_editor()
            .run_async(["rebase", "--autostash", onto], Mode::User)
            .await
            .map(|_| ())
    }

    /// The operation git has paused, if any (found through `git rev-parse --git-path`).
    pub async fn in_progress(&self) -> Result<Option<InProgress>, GitError> {
        Ok(self.state_paths().await?.in_progress)
    }

    /// The paused operation, whether a bisect runs and the hooks folder, from one `git rev-parse`
    /// (a refresh reads all three).
    pub async fn state_paths(&self) -> Result<StatePaths, GitError> {
        const OPS: [&str; 6] = [
            "rebase-merge",
            "rebase-apply/applying",
            "rebase-apply",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "MERGE_HEAD",
        ];
        let mut names = OPS.to_vec();
        names.extend(["BISECT_START", "hooks"]);
        let paths = self.git_paths(&names).await?;
        let in_progress = in_progress_from(|n| {
            OPS.iter()
                .position(|m| *m == n)
                .is_some_and(|i| paths[i].exists())
        });
        // Files in git's own rebase folder, read only, never written.
        let rebase = [&paths[0], &paths[2]]
            .into_iter()
            .filter(|d| in_progress == Some(InProgress::Rebase) && d.is_dir())
            .find_map(|d| rebase_progress_from(|n| std::fs::read_to_string(d.join(n)).ok()));
        Ok(StatePaths {
            in_progress,
            rebase,
            bisecting: paths[OPS.len()].exists(),
            hooks_dir: paths[OPS.len() + 1].clone(),
        })
    }

    /// Continues the paused operation with the message git prepared. A merge is concluded with
    /// `git commit`.
    pub async fn continue_op(&self, op: InProgress) -> Result<(), GitError> {
        let args: Vec<&str> = match op {
            // With no editor git would keep its own notes ("# Conflicts: ...") in the message.
            InProgress::Merge => vec!["commit", "--no-edit", "--cleanup=strip"],
            other => vec![other.command(), "--continue"],
        };
        self.no_editor()
            .run_async(args, Mode::User)
            .await
            .map(|_| ())
    }

    /// Abandons the paused operation, putting the branch back where it was.
    pub async fn abort_op(&self, op: InProgress) -> Result<(), GitError> {
        self.user_run(&[op.command(), "--abort"]).await
    }

    /// Skips the commit a cherry-pick, revert, rebase or `am` stopped on.
    pub async fn skip_op(&self, op: InProgress) -> Result<(), GitError> {
        self.no_editor()
            .run_async([op.command(), "--skip"], Mode::User)
            .await
            .map(|_| ())
    }

    /// Writes `id` as a mailbox patch to `file` (`git format-patch --stdout`).
    pub async fn create_patch(&self, id: &str, file: &Path) -> Result<(), GitError> {
        let out = self
            .git
            .run_async(
                ["format-patch", "-1", "--stdout", "--binary", id],
                Mode::User,
            )
            .await?;
        std::fs::write(file, out).map_err(|e| GitError::Other(e.to_string()))
    }

    /// Writes one file's uncommitted changes to `file` as a patch (`git diff --binary`), the
    /// staged changes when `staged`, else the unstaged ones.
    pub async fn create_file_patch(
        &self,
        path: &str,
        staged: bool,
        file: &Path,
    ) -> Result<(), GitError> {
        let mut args = vec!["diff", "--binary"];
        if staged {
            args.push("--cached");
        }
        args.extend(["--", path]);
        let out = self.git.run_async(args, Mode::Background).await?;
        std::fs::write(file, out).map_err(|e| GitError::Other(e.to_string()))
    }

    /// Reads a patch file and checks it against the working tree, changing nothing.
    pub async fn preview_patch(&self, file: &Path) -> Result<PatchPreview, GitError> {
        let text = std::fs::read(file).map_err(|e| GitError::Other(e.to_string()))?;
        let as_commits = is_mailbox_patch(&String::from_utf8_lossy(&text));
        let path = file.to_string_lossy().into_owned();
        let files = parse_numstat(
            &self
                .git
                .run_async(
                    ["apply", "--numstat", "-z", "--", path.as_str()],
                    Mode::Background,
                )
                .await?,
        )?;
        let problem = match self
            .git
            .run_async(["apply", "--check", "--", path.as_str()], Mode::Background)
            .await
        {
            Ok(_) => None,
            Err(GitError::Failed { stderr, .. }) => Some(stderr),
            Err(e) => return Err(e),
        };
        Ok(PatchPreview {
            files,
            as_commits,
            problem,
        })
    }

    /// Applies a patch file: a mailbox patch as commits (`git am --3way`), a plain diff to the
    /// files (`git apply --3way`, which stages what it applies and leaves conflict markers).
    pub async fn apply_patch_file(&self, file: &Path, as_commits: bool) -> Result<(), GitError> {
        let path = file.to_string_lossy().into_owned();
        if as_commits {
            self.no_editor()
                .run_async(["am", "--3way", "--", path.as_str()], Mode::User)
                .await
                .map(|_| ())
        } else {
            self.user_run(&["apply", "--3way", "--", &path]).await
        }
    }

    /// Files that differ between commit `id` and the working tree (tracked files).
    pub async fn compare_files(&self, id: &str) -> Result<Vec<ChangedFile>, GitError> {
        diff::parse_name_status(
            &self
                .git
                .run_async(
                    [
                        "-c",
                        "core.quotepath=false",
                        "diff",
                        "-z",
                        "-M",
                        "--name-status",
                        id,
                        "--",
                    ],
                    Mode::Background,
                )
                .await?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebase_progress_reads_gits_own_files() {
        let files = |n: &str| match n {
            "msgnum" => Some(
                "2
"
                .to_string(),
            ),
            "end" => Some(
                "3
"
                .to_string(),
            ),
            "head-name" => Some(
                "refs/heads/topic
"
                .to_string(),
            ),
            "message" => Some(
                "
Add line 3

body
"
                .to_string(),
            ),
            _ => None,
        };
        assert_eq!(
            rebase_progress_from(files),
            Some(RebaseProgress {
                step: 2,
                total: 3,
                branch: Some("topic".into()),
                subject: Some("Add line 3".into()),
            })
        );
        let apply = |n: &str| match n {
            "next" => Some("1".to_string()),
            "last" => Some("4".to_string()),
            "head-name" => Some("detached HEAD".to_string()),
            _ => None,
        };
        let p = rebase_progress_from(apply).unwrap();
        assert_eq!((p.step, p.total, p.branch, p.subject), (1, 4, None, None));
        assert_eq!(rebase_progress_from(|_| None), None);
    }
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    fn commit(dir: &Path, file: &str, text: &str, msg: &str) -> String {
        std::fs::write(dir.join(file), text).unwrap();
        git(dir, &["add", "--", file]);
        git(dir, &["commit", "-q", "-m", msg]);
        git(dir, &["rev-parse", "HEAD"]).trim().to_string()
    }

    fn subjects(dir: &Path) -> Vec<String> {
        git(dir, &["log", "--format=%s"])
            .lines()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn merge_writes_a_backup_of_head_first() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        let base = commit(&dir, "a", "1", "one");
        git(&dir, &["branch", "side"]);
        commit(&dir, "b", "2", "two");
        git(&dir, &["checkout", "-q", "side"]);
        commit(&dir, "c", "3", "three");
        git(&dir, &["checkout", "-q", "main"]);
        let before = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
        assert_ne!(before, base);
        repo.merge("side").wait().unwrap();
        let backups = repo.backups().wait().unwrap();
        assert_eq!(backups.len(), 1);
        assert!(backups[0].refname.ends_with("-merge/main"));
        assert_eq!(backups[0].id, before);
    }

    #[test]
    fn a_message_goes_only_to_the_commit_it_was_written_for() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        let one = commit(&dir, "a", "1", "one");
        let two = commit(&dir, "b", "2", "two");
        assert!(repo.reword_if_head(&one, "wrong").wait().is_err());
        assert_eq!(git(&dir, &["rev-parse", "HEAD"]).trim(), two);
        // One without file changes can be reworded too.
        git(&dir, &["commit", "-q", "--allow-empty", "-m", "empty"]);
        let empty = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
        repo.reword_if_head(&empty, "still empty").wait().unwrap();
        git(&dir, &["reset", "-q", "--hard", &two]);
        repo.reword_if_head(&two, "second\n\n- a\n- b")
            .wait()
            .unwrap();
        assert_eq!(
            git(&dir, &["log", "-1", "--format=%B"]).trim_end(),
            "second\n\n- a\n- b"
        );
    }

    #[test]
    fn a_fast_forward_moves_straight_ahead_or_not_at_all() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        let base = commit(&dir, "a", "1", "one");
        git(&dir, &["checkout", "-q", "-b", "side"]);
        let ahead = commit(&dir, "b", "2", "two");
        git(&dir, &["checkout", "-q", "main"]);
        repo.fast_forward("refs/heads/side").wait().unwrap();
        assert_eq!(git(&dir, &["rev-parse", "main"]).trim(), ahead);
        let backups = repo.backups().wait().unwrap();
        assert_eq!(backups[0].id, base, "Undo can go back");
        // Parted: refused, and nothing moves.
        let mine = commit(&dir, "c", "3", "mine");
        git(&dir, &["checkout", "-q", "side"]);
        commit(&dir, "d", "4", "theirs");
        git(&dir, &["checkout", "-q", "main"]);
        assert!(repo.fast_forward("refs/heads/side").wait().is_err());
        assert_eq!(git(&dir, &["rev-parse", "main"]).trim(), mine);
    }

    #[test]
    fn pure_helpers() {
        assert_eq!(
            patch_file_name("0123456789abcdef", "Fix: the thing (again)!"),
            "01234567-fix-the-thing-again.patch"
        );
        assert_eq!(patch_file_name("0123456789", "!!!"), "01234567.patch");
        assert_eq!(
            in_progress_from(|n| n == "CHERRY_PICK_HEAD" || n == "MERGE_HEAD"),
            Some(InProgress::CherryPick)
        );
        assert_eq!(
            in_progress_from(|n| n.starts_with("rebase-apply")),
            Some(InProgress::Am)
        );
        assert_eq!(
            in_progress_from(|n| n == "rebase-apply"),
            Some(InProgress::Rebase)
        );
        assert_eq!(in_progress_from(|_| false), None);
        assert_eq!(
            github_branch_url("o/r", "feat/a b#1"),
            "https://github.com/o/r/tree/feat/a%20b%231"
        );
        assert_eq!(
            github_commit_url("o/r", "abc"),
            "https://github.com/o/r/commit/abc"
        );
        assert!(is_mailbox_patch(
            "From 0123 Mon Sep 17 00:00:00 2001\nFrom: T <t@e>\nSubject: [PATCH] x\n"
        ));
        assert!(!is_mailbox_patch("diff --git a/x b/x\n"));
        // Captured from `git apply --numstat -z` (git 2.56): a change, a binary file, a rename.
        let stats = parse_numstat(
            b"1\t0\ta\x003\t2\tdir/b c.txt\x00-\t-\tlogo.png\x000\t0\t\x00old\x00new\x00",
        )
        .unwrap();
        assert_eq!(stats.len(), 4);
        assert_eq!(stats[1].path, "dir/b c.txt");
        assert_eq!(stats[2].added, None);
        assert_eq!(stats[3].path, "new");
        assert!(parse_numstat(b"garbage\x00").is_err());
    }

    #[test]
    fn resets_in_every_mode() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        let first = commit(&dir, "f", "1\n", "one");
        commit(&dir, "f", "2\n", "two");
        let third = commit(&dir, "f", "3\n", "three");

        repo.reset(&first, ResetMode::Soft).wait().unwrap();
        assert_eq!(git(&dir, &["diff", "--cached", "--name-only"]).trim(), "f");
        repo.reset(&third, ResetMode::Soft).wait().unwrap();
        repo.reset(&first, ResetMode::Mixed).wait().unwrap();
        assert_eq!(git(&dir, &["diff", "--cached", "--name-only"]).trim(), "");
        assert_eq!(git(&dir, &["diff", "--name-only"]).trim(), "f");
        repo.reset(&first, ResetMode::Hard).wait().unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("f")).unwrap(), "1\n");
        assert_eq!(subjects(&dir), ["one"]);
    }

    #[test]
    fn reverts_cherry_picks_and_reports_conflicts() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        commit(&dir, "f", "base\n", "base");
        let add_g = commit(&dir, "g", "g\n", "add g");
        repo.revert(&add_g, false).wait().unwrap();
        assert!(!dir.join("g").exists());
        assert_eq!(subjects(&dir)[0], "Revert \"add g\"");

        // Cherry-pick two commits from a side branch, oldest first.
        git(&dir, &["switch", "-q", "-c", "side"]);
        let s1 = commit(&dir, "s1", "1\n", "side one");
        let s2 = commit(&dir, "s2", "2\n", "side two");
        git(&dir, &["switch", "-q", "main"]);
        repo.cherry_pick(&[s1, s2], false).wait().unwrap();
        assert_eq!(subjects(&dir)[..2], ["side two", "side one"]);

        // A conflicting cherry-pick leaves the operation in progress, then aborts cleanly.
        git(&dir, &["switch", "-q", "side"]);
        let clash = commit(&dir, "f", "side\n", "side edits f");
        git(&dir, &["switch", "-q", "main"]);
        commit(&dir, "f", "main\n", "main edits f");
        let before = git(&dir, &["rev-parse", "HEAD"]);
        let err = repo
            .cherry_pick(std::slice::from_ref(&clash), false)
            .wait()
            .unwrap_err();
        assert!(matches!(err, GitError::Failed { .. }), "{err}");
        assert_eq!(
            repo.in_progress().wait().unwrap(),
            Some(InProgress::CherryPick)
        );
        repo.abort_op(InProgress::CherryPick).wait().unwrap();
        assert_eq!(repo.in_progress().wait().unwrap(), None);
        assert_eq!(git(&dir, &["rev-parse", "HEAD"]), before);

        // A conflicting revert: resolved, then continued with git's prepared message.
        let err = repo.revert(&clash_free_revert_target(&dir), false).wait();
        assert!(err.is_err());
        assert_eq!(repo.in_progress().wait().unwrap(), Some(InProgress::Revert));
        std::fs::write(dir.join("f"), "resolved\n").unwrap();
        git(&dir, &["add", "f"]);
        repo.continue_op(InProgress::Revert).wait().unwrap();
        assert_eq!(repo.in_progress().wait().unwrap(), None);
        assert!(subjects(&dir)[0].starts_with("Revert"));
        let said = git(&dir, &["log", "-1", "--format=%B"]);
        assert!(!said.contains('#'), "{said}");
    }

    /// A merge finished after a conflict: git's notes stay out of the message, and its files are
    /// those it brought into this branch, each once.
    #[test]
    fn a_merge_finished_after_a_conflict_is_clean() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        commit(&dir, "f", "base\n", "base");
        git(&dir, &["switch", "-q", "-c", "side"]);
        commit(&dir, "f", "side\n", "side edits f");
        commit(&dir, "theirs", "1\n", "side adds a file");
        git(&dir, &["switch", "-q", "main"]);
        commit(&dir, "f", "main\n", "main edits f");
        commit(&dir, "ours", "1\n", "main adds a file");
        let repo = user_repo(&dir);
        assert!(repo.merge("side").wait().is_err());
        std::fs::write(dir.join("f"), "both\n").unwrap();
        git(&dir, &["add", "f"]);
        repo.continue_op(InProgress::Merge).wait().unwrap();
        let said = git(&dir, &["log", "-1", "--format=%B"]);
        assert_eq!(said.trim(), "Merge branch 'side'");
        let files = repo.commit_files("HEAD").wait().unwrap();
        let names: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(names, ["f", "theirs"]);
    }

    /// The "base" commit's change to f, which the later edits of f conflict with when reverted.
    fn clash_free_revert_target(dir: &Path) -> String {
        git(dir, &["log", "--format=%H", "--grep=^base$"])
            .trim()
            .to_string()
    }

    #[test]
    fn reverts_a_merge_against_its_mainline() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        commit(&dir, "f", "1\n", "one");
        git(&dir, &["switch", "-q", "-c", "side"]);
        commit(&dir, "s", "s\n", "side");
        git(&dir, &["switch", "-q", "main"]);
        commit(&dir, "m", "m\n", "main");
        repo.merge("side").wait().unwrap();
        let merge = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
        repo.revert(&merge, true).wait().unwrap();
        assert!(!dir.join("s").exists() && dir.join("m").exists());
    }

    #[test]
    fn rewords_head_and_drops_a_commit() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        let root = commit(&dir, "a", "a\n", "root");
        let mid = commit(&dir, "b", "b\n", "middle");
        commit(&dir, "c", "c\n", "top");
        std::fs::write(dir.join("a"), "staged\n").unwrap();
        git(&dir, &["add", "a"]);
        repo.reword_head("top, reworded\n\nwith a body")
            .wait()
            .unwrap();
        assert_eq!(subjects(&dir)[0], "top, reworded");
        assert_eq!(
            git(&dir, &["diff", "--cached", "--name-only"]).trim(),
            "a",
            "staged work is not swept into the reworded commit"
        );

        assert_eq!(repo.drop_blocker(&root).wait().unwrap(), Some("root"));
        assert_eq!(repo.drop_blocker(&mid).wait().unwrap(), None);
        repo.drop_commit(&mid).wait().unwrap();
        assert_eq!(subjects(&dir), ["top, reworded", "root"]);
        assert!(!dir.join("b").exists());
        // Git's autostash puts the work back in the files (unstaged).
        assert_eq!(
            git(&dir, &["diff", "HEAD", "--name-only"]).trim(),
            "a",
            "uncommitted work is put back after the drop"
        );
    }

    #[test]
    fn patch_round_trip_and_compare() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        let base = commit(&dir, "f", "1\n", "one");
        let two = commit(&dir, "f", "1\n2\n", "two");
        let file = tmp.path().join("two.patch");
        repo.create_patch(&two, &file).wait().unwrap();
        repo.reset(&base, ResetMode::Hard).wait().unwrap();

        let preview = repo.preview_patch(&file).wait().unwrap();
        assert!(preview.as_commits);
        assert_eq!(preview.problem, None);
        assert_eq!(preview.files[0].path, "f");
        assert_eq!(preview.files[0].added, Some(1));
        repo.apply_patch_file(&file, true).wait().unwrap();
        assert_eq!(subjects(&dir), ["two", "one"]);

        // A plain diff applies to the files; one that no longer fits says why first.
        let plain = tmp.path().join("plain.diff");
        std::fs::write(&plain, git(&dir, &["diff", &base, "HEAD"])).unwrap();
        let preview = repo.preview_patch(&plain).wait().unwrap();
        assert!(!preview.as_commits);
        assert!(preview.problem.is_some(), "already applied");
        repo.reset(&base, ResetMode::Hard).wait().unwrap();
        repo.apply_patch_file(&plain, false).wait().unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("f")).unwrap(), "1\n2\n");

        let files = repo.compare_files(&base).wait().unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "f");
        let patch = repo
            .patch(&crate::git::diff::PatchSource::Compare {
                id: base,
                file: files[0].clone(),
            })
            .wait()
            .unwrap();
        assert!(patch.contains("+2"), "{patch}");
    }
}

#[cfg(test)]
mod file_patch_tests {
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn one_files_staged_or_unstaged_change_becomes_a_patch() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        std::fs::write(dir.join("a"), "1\n").unwrap();
        std::fs::write(dir.join("b"), "1\n").unwrap();
        git(&dir, &["add", "a", "b"]);
        git(&dir, &["commit", "-q", "-m", "one"]);
        std::fs::write(dir.join("a"), "2\n").unwrap();
        std::fs::write(dir.join("b"), "2\n").unwrap();
        let out = tmp.path().join("a.patch");
        repo.create_file_patch("a", false, &out).wait().unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.contains("+2") && text.contains("a/a") && !text.contains("b/b"));
        repo.create_file_patch("a", true, &out).wait().unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "", "nothing staged");
    }
}
