//! What a risky action would do, worked out before it runs and without touching the working
//! tree: which commits it moves, brings in or leaves unreachable, and which files would conflict
//! (`git merge-tree --write-tree`, which writes only objects). Shown before a reset, merge, rebase
//! or force-push, in the app and by `git-eze-cli preview`.

use super::repo::Repo;
use super::timeline::{Commit, parse_commits};
use super::{GitError, Mode};

/// The most commits listed in one part of a preview.
pub const MAX_LISTED: usize = 200;

/// `git log --format` read by `timeline::parse_commits`.
const COMMIT_FORMAT: &str = "--format=%H%x1f%ct%x1f%P%x1f%s";

/// A risky action, before it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Risky {
    /// Move the current branch to this revision.
    Reset(String),
    /// Merge this revision into the current branch.
    Merge(String),
    /// Merge into another local branch, after explicitly checking it out.
    MergeInto { branch: String, from: String },
    /// Replay the current branch's own commits onto this revision.
    Rebase(String),
    /// Replay another local branch, after explicitly checking it out.
    RebaseBranch { branch: String, onto: String },
    /// Copy this commit onto the current branch.
    CherryPick(String),
    /// Push the current branch over its upstream.
    ForcePush,
}

/// What it would do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preview {
    /// Commits no branch, remote branch or tag would reach afterwards (only the reflog and the
    /// backup would keep them).
    pub lost: Vec<Commit>,
    /// Commits rewritten (rebase) or brought in (merge).
    pub moved: Vec<Commit>,
    /// Files git would stop on.
    pub conflicts: Vec<String>,
    /// Force-push only: the remote branch is not where the last fetch saw it.
    pub remote_moved: bool,
    /// Rebase only: the first commit whose replay stops on `conflicts`, when the replay was
    /// worked out commit by commit (git 2.40 and later). None when nothing conflicts or an
    /// older git could only check the whole branch in one merge.
    pub stops_at: Option<Commit>,
}

impl Preview {
    /// Nothing is lost, nothing conflicts and the remote has not moved.
    pub fn is_safe(&self) -> bool {
        self.lost.is_empty() && self.conflicts.is_empty() && !self.remote_moved
    }
}

/// The tree id `git merge-tree --write-tree -z` writes first, before any conflicted file. Pure.
pub fn merge_tree_id(bytes: &[u8]) -> Option<String> {
    let first = bytes.split(|b| *b == 0).next()?;
    let id = String::from_utf8_lossy(first).trim().to_string();
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some(id)
}

/// Files `git merge-tree --write-tree --name-only -z` lists as conflicted: the tree id, then
/// each file, NUL-separated; a file conflicted in several stages appears once. Pure.
pub fn parse_merge_tree(bytes: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in bytes
        .split(|b| *b == 0)
        .skip(1)
        .map(|f| String::from_utf8_lossy(f).into_owned())
    {
        if f.is_empty() {
            // An empty field ends the file list; informational messages follow.
            break;
        }
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

impl Repo {
    /// The commits `revs` reach (a `git log` revision list), newest first, at most [`MAX_LISTED`].
    fn commits(&self, revs: &[String]) -> Result<Vec<Commit>, GitError> {
        let mut args: Vec<String> = vec![
            "log".into(),
            format!("-n{MAX_LISTED}"),
            COMMIT_FORMAT.into(),
        ];
        args.extend(revs.iter().cloned());
        args.push("--".into());
        Ok(parse_commits(&self.git.run(args, Mode::Background)?))
    }

    /// The checked-out branch's name, or None on a detached HEAD.
    fn head_branch(&self) -> Option<String> {
        self.git
            .run(
                ["symbolic-ref", "--quiet", "--short", "HEAD"],
                Mode::Background,
            )
            .ok()
            .map(|o| String::from_utf8_lossy(&o).trim().to_string())
            .filter(|b| !b.is_empty())
    }

    /// Commits reachable from `from` but not from `target` that nothing else reaches: no other
    /// branch, remote branch or tag (the current branch excluded, since it is the one moving).
    fn unreachable_after(&self, from: &str, target: &str) -> Result<Vec<Commit>, GitError> {
        let mut revs = vec![from.to_string(), format!("^{target}"), "--not".into()];
        if let Some(b) = self.head_branch() {
            // Applies to the next `--branches` only, without its `refs/heads/` prefix.
            revs.push(format!("--exclude={b}"));
        }
        revs.extend(["--branches".into(), "--remotes".into(), "--tags".into()]);
        self.commits(&revs)
    }

    /// Files a merge of `ours` and `theirs` would conflict on, worked out in the object store
    /// only (git 2.38 and later; an older git gives none).
    pub fn merge_conflicts(&self, ours: &str, theirs: &str) -> Result<Vec<String>, GitError> {
        self.merge_conflicts_from(None, ours, theirs)
    }

    /// As [`Repo::merge_conflicts`], with an explicit merge base (a cherry-pick's is the
    /// commit's parent). `--merge-base` needs git 2.40; an older git gives none.
    fn merge_conflicts_from(
        &self,
        base: Option<&str>,
        ours: &str,
        theirs: &str,
    ) -> Result<Vec<String>, GitError> {
        let mut args: Vec<String> = vec![
            "merge-tree".into(),
            "--write-tree".into(),
            "--name-only".into(),
            "--no-messages".into(),
            "-z".into(),
        ];
        if let Some(b) = base {
            args.push(format!("--merge-base={b}"));
        }
        args.push(ours.into());
        args.push(theirs.into());
        match self
            .git
            .run_accepting(args, Mode::Background, None, &[0, 1])
        {
            Ok(out) => Ok(parse_merge_tree(&out)),
            // An old git without `--write-tree`: no conflict preview, the action still asks.
            Err(GitError::Failed {
                code: Some(129), ..
            }) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// The files replaying `onto..branch` onto `onto` would stop on, and the commit it stops at:
    /// each commit (oldest first, merges skipped as `git rebase` does) is merged with
    /// `git merge-tree --write-tree --merge-base=<commit>^` into the tree the previous ones
    /// left, stopping at the first conflict. Objects only; nothing else changes. Falls back to
    /// one whole-branch merge (no commit named) when git is older than 2.40, a commit has no
    /// parent, or there are more than [`MAX_LISTED`] commits.
    fn replay_conflicts(
        &self,
        onto: &str,
        branch: &str,
    ) -> Result<(Vec<String>, Option<Commit>), GitError> {
        let whole = |this: &Self| Ok((this.merge_conflicts(onto, branch)?, None));
        let out = self.git.run(
            [
                "log".to_string(),
                "--reverse".into(),
                "--no-merges".into(),
                format!("-n{}", MAX_LISTED + 1),
                COMMIT_FORMAT.into(),
                format!("{onto}..{branch}"),
                "--".into(),
            ],
            Mode::Background,
        )?;
        let commits = parse_commits(&out);
        if commits.len() > MAX_LISTED || commits.iter().any(|c| c.parents == 0) {
            return whole(self);
        }
        let mut tree = format!("{onto}^{{tree}}");
        for c in commits {
            let args: Vec<String> = vec![
                "merge-tree".into(),
                "--write-tree".into(),
                "--name-only".into(),
                "--no-messages".into(),
                "-z".into(),
                format!("--merge-base={}^", c.id),
                tree.clone(),
                c.id.clone(),
            ];
            match self
                .git
                .run_accepting(args, Mode::Background, None, &[0, 1])
            {
                Ok(out) => {
                    let files = parse_merge_tree(&out);
                    if !files.is_empty() {
                        return Ok((files, Some(c)));
                    }
                    match merge_tree_id(&out) {
                        Some(id) => tree = id,
                        None => return whole(self),
                    }
                }
                // git before 2.40 (no `--merge-base`, or no `--write-tree`).
                Err(GitError::Failed {
                    code: Some(129), ..
                }) => return whole(self),
                Err(e) => return Err(e),
            }
        }
        Ok((Vec::new(), None))
    }

    /// What `action` would do now.
    pub fn preview(&self, action: &Risky) -> Result<Preview, GitError> {
        match action {
            Risky::Reset(target) => Ok(Preview {
                lost: self.unreachable_after("HEAD", target)?,
                ..Default::default()
            }),
            Risky::Merge(rev) => Ok(Preview {
                moved: self.commits(&[format!("HEAD..{rev}")])?,
                conflicts: self.merge_conflicts("HEAD", rev)?,
                ..Default::default()
            }),
            Risky::MergeInto { branch, from } => Ok(Preview {
                moved: self.commits(&[format!("{branch}..{from}")])?,
                conflicts: self.merge_conflicts(branch, from)?,
                ..Default::default()
            }),
            Risky::RebaseBranch { branch, onto } => {
                let (conflicts, stops_at) = self.replay_conflicts(onto, branch)?;
                Ok(Preview {
                    moved: self.commits(&[format!("{onto}..{branch}")])?,
                    conflicts,
                    stops_at,
                    ..Default::default()
                })
            }
            Risky::Rebase(onto) => {
                let (conflicts, stops_at) = self.replay_conflicts(onto, "HEAD")?;
                Ok(Preview {
                    moved: self.commits(&[format!("{onto}..HEAD")])?,
                    conflicts,
                    stops_at,
                    ..Default::default()
                })
            }
            Risky::CherryPick(rev) => Ok(Preview {
                moved: self.commits(&["-n1".to_string(), rev.clone()])?,
                conflicts: self.merge_conflicts_from(Some(&format!("{rev}^")), "HEAD", rev)?,
                ..Default::default()
            }),
            Risky::ForcePush => Ok(Preview {
                lost: self.commits(&["HEAD..@{upstream}".to_string()])?,
                remote_moved: self.remote_moved()?,
                ..Default::default()
            }),
        }
    }

    /// Whether the current branch's upstream on its remote is not where the last fetch saw it
    /// (`git ls-remote`, a read through the user's git and its credentials, never prompting).
    /// False when there is no upstream or the remote cannot be reached.
    pub fn remote_moved(&self) -> Result<bool, GitError> {
        let Ok(up) = self.git.run(
            [
                "rev-parse",
                "--abbrev-ref",
                "--symbolic-full-name",
                "@{upstream}",
            ],
            Mode::Background,
        ) else {
            return Ok(false);
        };
        let up = String::from_utf8_lossy(&up).trim().to_string();
        let seen = self
            .git
            .run(["rev-parse", "@{upstream}"], Mode::Background)?;
        let seen = String::from_utf8_lossy(&seen).trim().to_string();
        let Some(b) = self.head_branch() else {
            return Ok(false);
        };
        let remote = self
            .git
            .run(
                ["config", "--get", &format!("branch.{b}.remote")],
                Mode::Background,
            )
            .map(|o| String::from_utf8_lossy(&o).trim().to_string())
            .unwrap_or_default();
        let merge = self
            .git
            .run(
                ["config", "--get", &format!("branch.{b}.merge")],
                Mode::Background,
            )
            .map(|o| String::from_utf8_lossy(&o).trim().to_string())
            .unwrap_or_default();
        if remote.is_empty() || merge.is_empty() || up.is_empty() {
            return Ok(false);
        }
        let Ok(out) = self
            .git
            .run(["ls-remote", "--", &remote, &merge], Mode::Background)
        else {
            return Ok(false);
        };
        let now = String::from_utf8_lossy(&out)
            .lines()
            .find_map(|l| {
                l.split_once('\t')
                    .filter(|(_, r)| *r == merge)
                    .map(|(id, _)| id.to_string())
            })
            .unwrap_or_default();
        Ok(now != seen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::ops::CommitOptions;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn reads_merge_tree_output() {
        assert!(parse_merge_tree(b"abc\0").is_empty());
        assert_eq!(
            parse_merge_tree(b"abc\0a.txt\0a.txt\0b/c.rs\0\0Auto-merging a.txt\0"),
            ["a.txt", "b/c.rs"]
        );
    }

    fn commit(repo: &Repo, dir: &std::path::Path, file: &str, text: &str, msg: &str) {
        std::fs::write(dir.join(file), text).unwrap();
        repo.stage_all().unwrap();
        repo.commit(msg, CommitOptions::default()).unwrap();
    }

    /// `merge-tree --merge-base` needs git 2.40 (Debian bookworm's 2.39 in CI has none).
    fn merge_base_supported(dir: &std::path::Path) -> bool {
        std::process::Command::new("git")
            .current_dir(dir)
            .args([
                "merge-tree",
                "--write-tree",
                "--merge-base=HEAD",
                "HEAD",
                "HEAD",
            ])
            .output()
            .unwrap()
            .status
            .code()
            != Some(129)
    }

    #[test]
    fn a_rebase_preview_replays_commit_by_commit() {
        // Side changes f, then changes it back. One whole-branch merge sees no change to f at
        // all; replaying commit by commit stops at the first commit, which conflicts.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        commit(&repo, &dir, "f", "base\n", "base");
        git(&dir, &["branch", "side"]);
        commit(&repo, &dir, "f", "main\n", "on main");
        git(&dir, &["switch", "-q", "side"]);
        commit(&repo, &dir, "g", "g\n", "clean first");
        commit(&repo, &dir, "f", "side\n", "side edits f");
        commit(&repo, &dir, "f", "base\n", "side puts f back");
        let before = git(&dir, &["status", "--porcelain"]);
        let p = repo.preview(&Risky::Rebase("main".into())).unwrap();
        assert_eq!(p.moved.len(), 3);
        if merge_base_supported(&dir) {
            assert_eq!(p.conflicts, ["f"]);
            assert_eq!(
                p.stops_at.map(|c| c.subject).as_deref(),
                Some("side edits f")
            );
        } else {
            assert!(p.conflicts.is_empty() && p.stops_at.is_none());
        }
        assert_eq!(git(&dir, &["status", "--porcelain"]), before);
        // A clean replay names nothing.
        git(&dir, &["switch", "-q", "main"]);
        let p = repo
            .preview(&Risky::RebaseBranch {
                branch: "main".into(),
                onto: "main~1".into(),
            })
            .unwrap();
        assert!(p.conflicts.is_empty() && p.stops_at.is_none());
    }

    #[test]
    fn reads_the_merge_tree_id() {
        assert_eq!(merge_tree_id(b"abc123\0f\0\0"), Some("abc123".into()));
        assert_eq!(merge_tree_id(b""), None);
        assert_eq!(merge_tree_id(b"not hex\0"), None);
    }

    #[test]
    fn previews_a_reset_a_merge_and_a_rebase_without_touching_the_work_tree() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        commit(&repo, &dir, "f", "base\n", "base");
        git(&dir, &["branch", "side"]);
        commit(&repo, &dir, "f", "main\n", "on main");
        commit(&repo, &dir, "g", "g\n", "also main");
        git(&dir, &["switch", "-q", "side"]);
        commit(&repo, &dir, "f", "side\n", "on side");
        git(&dir, &["switch", "-q", "main"]);

        // A reset two back loses both main commits; one kept by a tag is not lost.
        git(&dir, &["tag", "keep", "HEAD~1"]);
        let p = repo.preview(&Risky::Reset("HEAD~2".into())).unwrap();
        let lost: Vec<&str> = p.lost.iter().map(|c| c.subject.as_str()).collect();
        assert_eq!(lost, ["also main"]);

        // Merging side conflicts on f; nothing in the working tree changes.
        let before = git(&dir, &["status", "--porcelain"]);
        let p = repo.preview(&Risky::Merge("side".into())).unwrap();
        assert_eq!(p.moved.len(), 1);
        assert_eq!(p.conflicts, ["f"]);
        assert!(!p.is_safe());
        assert_eq!(git(&dir, &["status", "--porcelain"]), before);

        // Rebasing main onto side replays two commits and stops on f at the first one.
        let p = repo.preview(&Risky::Rebase("side".into())).unwrap();
        assert_eq!(p.moved.len(), 2);
        assert_eq!(p.conflicts, ["f"]);
        assert!(p.lost.is_empty());
        if merge_base_supported(&dir) {
            assert_eq!(p.stops_at.map(|c| c.subject).as_deref(), Some("on main"));
        } else {
            assert!(p.stops_at.is_none());
        }

        // Cherry-picking side's tip conflicts on f; one with an unrelated file does not.
        // `merge-tree --merge-base` needs git 2.40; an older git (Debian bookworm's 2.39 in CI)
        // gives no cherry-pick conflict preview, by design.
        let p = repo.preview(&Risky::CherryPick("side".into())).unwrap();
        assert_eq!(p.moved.len(), 1);
        if merge_base_supported(&dir) {
            assert_eq!(p.conflicts, ["f"]);
        } else {
            assert!(p.conflicts.is_empty());
        }
        git(&dir, &["switch", "-q", "side"]);
        commit(&repo, &dir, "h", "h\n", "new file on side");
        git(&dir, &["switch", "-q", "main"]);
        let p = repo.preview(&Risky::CherryPick("side".into())).unwrap();
        assert!(p.conflicts.is_empty(), "{:?}", p.conflicts);
        assert_eq!(git(&dir, &["status", "--porcelain"]), before);
    }

    #[test]
    fn a_force_push_preview_lists_remote_commits_and_sees_the_remote_move() {
        let tmp = tempfile::tempdir().unwrap();
        let remote = tmp.path().join("r.git");
        git(tmp.path(), &["init", "-q", "--bare", "-b", "main", "r.git"]);
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        commit(&repo, &dir, "f", "1\n", "one");
        git(
            &dir,
            &["remote", "add", "origin", &remote.to_string_lossy()],
        );
        git(&dir, &["push", "-q", "-u", "origin", "main"]);
        commit(&repo, &dir, "f", "2\n", "two");
        git(&dir, &["push", "-q"]);
        git(&dir, &["reset", "-q", "--hard", "HEAD~1"]);
        let p = repo.preview(&Risky::ForcePush).unwrap();
        assert_eq!(p.lost.len(), 1, "two would leave the remote");
        assert!(!p.remote_moved);

        // Someone else pushes: the remote moved since the last fetch.
        let other = tmp.path().join("o");
        git(tmp.path(), &["clone", "-q", &remote.to_string_lossy(), "o"]);
        let orepo = user_repo(&other);
        commit(&orepo, &other, "h", "x\n", "theirs");
        git(&other, &["push", "-q"]);
        assert!(repo.preview(&Risky::ForcePush).unwrap().remote_moved);
    }
}
