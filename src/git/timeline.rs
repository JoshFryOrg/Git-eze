//! The undo timeline: what happened in a repository, newest first, each moment with a way to put
//! it back. Read from HEAD's reflog (with times), unreachable stash commits (`git fsck`), backup
//! refs (`git::backup`), and the app's own command log. Building the list is pure (tested on captured input); putting a moment
//! back runs the user's git like any other write.

use std::collections::HashSet;

use super::repo::Repo;
use super::runner::LogEntry;
use super::{GitError, Mode};

/// Reflog subject prefix of a "Put it back", so it reads as the app's own action.
pub const PUT_BACK_ACTION: &str = "git-eze put back";

/// `git reflog` format read by [`parse_reflog`]: id, `HEAD@{<unix time>}`, subject.
const REFLOG_FORMAT: &str = "--format=%H%x1f%gd%x1f%gs";

/// One reflog entry with its time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timed {
    pub id: String,
    pub time: i64,
    pub subject: String,
}

/// How a moment is put back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PutBack {
    /// Move the current branch (or a detached HEAD) back to this commit, keeping uncommitted
    /// work (`git reset --keep`; git refuses rather than overwrite it).
    Reset(String),
    /// Make a deleted branch again at this commit (`git branch <name> <id>`).
    Branch { name: String, id: String },
    /// Put a dropped stash back on the list (`git stash store`).
    Stash { id: String, message: String },
    /// Put a discarded file back as it was (`git restore` from what Discard saved).
    File { id: String, path: String },
}

impl PutBack {
    /// The commit it puts back.
    pub fn id(&self) -> &str {
        match self {
            PutBack::Reset(id)
            | PutBack::Branch { id, .. }
            | PutBack::Stash { id, .. }
            | PutBack::File { id, .. } => id,
        }
    }
}

/// Where a moment was read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// HEAD's reflog.
    Reflog,
    /// A stash that was dropped and is not yet collected by git.
    DroppedStash,
    /// A backup ref written before a destructive action (`git::backup`).
    Backup,
    /// A command the app ran for the user (this session only).
    App,
}

/// One row of the timeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moment {
    /// Unix seconds.
    pub time: i64,
    pub source: Source,
    /// What happened, in git's words (`commit: fix typo`, `git reset --hard HEAD~1`).
    pub what: String,
    /// None: shown for the record only.
    pub put_back: Option<PutBack>,
}

/// Reads `git reflog --date=unix` lines in [`REFLOG_FORMAT`]. Pure.
pub fn parse_reflog(bytes: &[u8]) -> Result<Vec<Timed>, GitError> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let mut f = line.splitn(3, '\u{1f}');
        let (Some(id), Some(gd), Some(subject)) = (f.next(), f.next(), f.next()) else {
            return Err(GitError::Parse {
                what: "reflog",
                detail: line.chars().take(200).collect(),
            });
        };
        let time = gd
            .rsplit_once("@{")
            .and_then(|(_, t)| t.strip_suffix('}'))
            .and_then(|t| t.parse().ok())
            .unwrap_or(0);
        out.push(Timed {
            id: id.into(),
            time,
            subject: subject.into(),
        });
    }
    Ok(out)
}

/// `checkout: moving from <from> to <to>` gives `<from>`.
fn checkout_from(subject: &str) -> Option<&str> {
    let rest = subject.strip_prefix("checkout: moving from ")?;
    rest.rsplit_once(" to ").map(|(from, _)| from)
}

/// Whether `s` looks like a commit id (a detached HEAD's "branch").
fn looks_like_id(s: &str) -> bool {
    s.len() >= 7 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// The reflog's moments, newest first. Each puts HEAD back where it was before that action,
/// except a checkout, whose branch is offered again only when it has since been deleted
/// (`branches` holds the local branch names). Pure.
pub fn from_reflog(entries: &[Timed], branches: &HashSet<String>) -> Vec<Moment> {
    let mut out = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        let before = entries.get(i + 1);
        // `git stash` and similar write "reset: moving to HEAD" without moving: not an action.
        if before.is_some_and(|b| b.id == e.id) && e.subject.starts_with("reset: moving to HEAD") {
            continue;
        }
        let put_back = match (checkout_from(&e.subject), before) {
            (Some(from), Some(b)) => {
                (!branches.contains(from) && !looks_like_id(from)).then(|| PutBack::Branch {
                    name: from.to_string(),
                    id: b.id.clone(),
                })
            }
            (None, Some(b)) if b.id != e.id => Some(PutBack::Reset(b.id.clone())),
            _ => None,
        };
        out.push(Moment {
            time: e.time,
            source: Source::Reflog,
            what: e.subject.clone(),
            put_back,
        });
    }
    out
}

/// A commit read by [`parse_commits`]: id, committer time, parents, subject.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub time: i64,
    pub parents: usize,
    pub subject: String,
}

/// `git log --format` read by [`parse_commits`].
const COMMIT_FORMAT: &str = "--format=%H%x1f%ct%x1f%P%x1f%s";

pub fn parse_commits(bytes: &[u8]) -> Vec<Commit> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter_map(|l| {
            let mut f = l.splitn(4, '\u{1f}');
            Some(Commit {
                id: f.next()?.to_string(),
                time: f.next()?.parse().ok()?,
                parents: f.next()?.split_whitespace().count(),
                subject: f.next()?.to_string(),
            })
        })
        .collect()
}

/// The ids `git fsck --unreachable` printed as commits. Pure.
pub fn parse_fsck(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter_map(|l| l.strip_prefix("unreachable commit "))
        .map(|id| id.trim().to_string())
        .collect()
}

/// Dropped stashes among unreachable commits: a stash's own commit has the stashed-on commit and
/// its index as parents and git's `WIP on` / `On <branch>:` subject. `listed` are the stashes
/// still on the list. Pure.
pub fn dropped_stashes(commits: &[Commit], listed: &HashSet<String>) -> Vec<Moment> {
    commits
        .iter()
        .filter(|c| c.parents >= 2 && !listed.contains(&c.id))
        .filter(|c| c.subject.starts_with("WIP on ") || c.subject.starts_with("On "))
        .map(|c| Moment {
            time: c.time,
            source: Source::DroppedStash,
            what: format!("dropped stash: {}", c.subject),
            put_back: Some(PutBack::Stash {
                id: c.id.clone(),
                message: c.subject.clone(),
            }),
        })
        .collect()
}

/// The user's own commands from the app's log (not background reads, not dry runs), for the
/// record: what they put back is already a reflog or stash moment. Pure.
pub fn from_log(entries: &[LogEntry]) -> Vec<Moment> {
    entries
        .iter()
        .filter(|e| !e.background && !e.dry_run && e.exit_code == Some(0))
        .map(|e| Moment {
            time: e.at,
            source: Source::App,
            what: e.display.clone(),
            put_back: None,
        })
        .collect()
}

/// Every moment, newest first (a stable sort, so the reflog's own order holds within a second).
pub fn merge(mut parts: Vec<Vec<Moment>>) -> Vec<Moment> {
    let mut all: Vec<Moment> = parts.drain(..).flatten().collect();
    all.sort_by_key(|m| std::cmp::Reverse(m.time));
    all
}

/// The most unreachable commits looked at for dropped stashes.
const MAX_UNREACHABLE: usize = 500;

impl Repo {
    /// HEAD's reflog with times, newest first.
    pub async fn timed_reflog(&self) -> Result<Vec<Timed>, GitError> {
        match self
            .git
            .run_async(
                [
                    "reflog",
                    "show",
                    "-n",
                    "300",
                    "--date=unix",
                    REFLOG_FORMAT,
                    "HEAD",
                    "--",
                ],
                Mode::Background,
            )
            .await
        {
            Ok(out) => parse_reflog(&out),
            // A repository with no commits yet has no reflog.
            Err(GitError::Failed { .. }) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    async fn local_branch_names(&self) -> Result<HashSet<String>, GitError> {
        let out = self
            .git
            .run_async(
                ["for-each-ref", "--format=%(refname:short)", "refs/heads"],
                Mode::Background,
            )
            .await?;
        Ok(String::from_utf8_lossy(&out)
            .lines()
            .map(str::to_string)
            .collect())
    }

    /// Stashes that were dropped (or popped) and that git has not collected yet.
    pub async fn dropped_stash_moments(&self) -> Result<Vec<Moment>, GitError> {
        let out = self
            .git
            .run_async(
                ["fsck", "--unreachable", "--no-reflogs", "--no-progress"],
                Mode::Background,
            )
            .await?;
        let mut ids = parse_fsck(&out);
        ids.truncate(MAX_UNREACHABLE);
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut args: Vec<String> = vec![
            "log".into(),
            "--no-walk=unsorted".into(),
            COMMIT_FORMAT.into(),
        ];
        args.extend(ids);
        args.push("--".into());
        let commits = parse_commits(&self.git.run_async(args, Mode::Background).await?);
        let listed: HashSet<String> = self.stashes().await?.into_iter().map(|s| s.id).collect();
        Ok(dropped_stashes(&commits, &listed))
    }

    /// The whole timeline, newest first: the reflog, dropped stashes, the backups and the app's
    /// own commands from `log`.
    pub async fn timeline(&self, log: &[LogEntry]) -> Result<Vec<Moment>, GitError> {
        let branches = self.local_branch_names().await?;
        let reflog = from_reflog(&self.timed_reflog().await?, &branches);
        let stashes = self.dropped_stash_moments().await?;
        let current = self
            .git
            .run_async(
                ["symbolic-ref", "--quiet", "--short", "HEAD"],
                Mode::Background,
            )
            .await
            .ok()
            .map(|o| String::from_utf8_lossy(&o).trim().to_string());
        let backups = self
            .backups()
            .await?
            .iter()
            .map(|b| super::backup::moment(b, current.as_deref(), &branches))
            .collect();
        Ok(merge(vec![reflog, stashes, backups, from_log(log)]))
    }

    /// Puts a moment back with the user's git.
    pub async fn put_back(&self, p: &PutBack) -> Result<(), GitError> {
        let mut runner = self.git.clone();
        runner
            .env
            .push(("GIT_REFLOG_ACTION".into(), PUT_BACK_ACTION.into()));
        let run = async |args: Vec<&str>| runner.run_async(args, Mode::User).await.map(|_| ());
        match p {
            PutBack::Reset(id) => {
                self.backup_head("put-back").await?;
                run(vec!["reset", "-q", "--keep", id, "--"]).await
            }
            PutBack::Branch { name, id } => {
                self.check_branch_name(name).await?;
                run(vec!["branch", "--", name, id]).await
            }
            PutBack::Stash { id, message } => run(vec!["stash", "store", "-m", message, id]).await,
            PutBack::File { id, .. } => self.put_file_back(id).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::ops::CommitOptions;
    use crate::git::repo::testutil::{git, init, user_repo};

    fn t(id: &str, time: i64, subject: &str) -> Timed {
        Timed {
            id: id.into(),
            time,
            subject: subject.into(),
        }
    }

    #[test]
    fn reads_a_captured_reflog() {
        let raw = b"bbb\x1fHEAD@{1700000100}\x1freset: moving to HEAD~1\naaa\x1fHEAD@{1700000000}\x1fcommit: two\n";
        assert_eq!(
            parse_reflog(raw).unwrap(),
            vec![
                t("bbb", 1_700_000_100, "reset: moving to HEAD~1"),
                t("aaa", 1_700_000_000, "commit: two")
            ]
        );
        assert!(parse_reflog(b"no separators").is_err());
    }

    #[test]
    fn each_moment_puts_head_back_and_a_deleted_branch_is_offered_again() {
        let entries = vec![
            t("c", 5, "checkout: moving from gone to main"),
            t("b", 4, "reset: moving to HEAD"),
            t("b", 3, "reset: moving to HEAD~1"),
            t("a", 2, "checkout: moving from main to kept"),
            t("m", 1, "commit (initial): first"),
        ];
        let branches: HashSet<String> = ["main", "kept"].map(String::from).into();
        let m = from_reflog(&entries, &branches);
        assert_eq!(m.len(), 4, "the no-op reset is not a moment");
        assert_eq!(
            m[0].put_back,
            Some(PutBack::Branch {
                name: "gone".into(),
                id: "b".into()
            })
        );
        assert_eq!(m[1].put_back, Some(PutBack::Reset("a".into())));
        assert_eq!(m[2].put_back, None, "kept still exists");
        assert_eq!(m[3].put_back, None, "nothing before the first commit");
        // A detached HEAD's id is not a branch to make again.
        let d = from_reflog(
            &[
                t("x", 2, "checkout: moving from 0123abcd to main"),
                t("y", 1, "commit: a"),
            ],
            &branches,
        );
        assert_eq!(d[0].put_back, None);
    }

    #[test]
    fn dropped_stashes_are_two_parent_stash_commits_not_on_the_list() {
        let c = |id: &str, parents, subject: &str| Commit {
            id: id.into(),
            time: 1,
            parents,
            subject: subject.into(),
        };
        let commits = vec![
            c("s1", 2, "WIP on main: abc fix"),
            c("s2", 3, "On main: mine"),
            c("ix", 1, "index on main: abc fix"),
            c("m", 2, "Merge branch 'x'"),
            c("listed", 2, "On main: still there"),
        ];
        let listed: HashSet<String> = ["listed".to_string()].into();
        let ids: Vec<String> = dropped_stashes(&commits, &listed)
            .iter()
            .map(|m| m.put_back.as_ref().unwrap().id().to_string())
            .collect();
        assert_eq!(ids, ["s1", "s2"]);
        assert_eq!(
            parse_fsck(b"unreachable blob 11\nunreachable commit 22\n"),
            ["22"]
        );
    }

    #[test]
    fn the_app_log_gives_the_users_own_successful_commands() {
        let e = |display: &str, background, code, at| LogEntry {
            display: display.into(),
            exit_code: code,
            stderr: String::new(),
            duration: std::time::Duration::ZERO,
            background,
            dry_run: false,
            at,
        };
        let m = from_log(&[
            e("git status", true, Some(0), 1),
            e("git reset --hard HEAD~1", false, Some(0), 3),
            e("git push", false, Some(1), 2),
        ]);
        assert_eq!(m.len(), 1);
        let all = merge(vec![
            m,
            vec![Moment {
                time: 5,
                source: Source::Reflog,
                what: "commit: x".into(),
                put_back: None,
            }],
        ]);
        assert_eq!(all[0].time, 5, "newest first");
    }

    fn head(dir: &std::path::Path) -> String {
        git(dir, &["rev-parse", "HEAD"]).trim().to_string()
    }

    #[test]
    fn a_reset_a_deleted_branch_and_a_dropped_stash_are_put_back() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        for n in ["1", "2"] {
            std::fs::write(dir.join("f"), n).unwrap();
            repo.stage_all().wait().unwrap();
            repo.commit(n, CommitOptions::default()).unwrap();
        }
        let two = head(&dir);

        // A hard reset, put back.
        git(&dir, &["reset", "-q", "--hard", "HEAD~1"]);
        let tl = repo.timeline(&[]).wait().unwrap();
        let reset = tl.iter().find(|m| m.what.starts_with("reset:")).unwrap();
        repo.put_back(reset.put_back.as_ref().unwrap())
            .wait()
            .unwrap();
        assert_eq!(head(&dir), two);

        // A branch checked out, left and deleted, made again.
        git(&dir, &["switch", "-q", "-c", "side"]);
        std::fs::write(dir.join("g"), "side").unwrap();
        repo.stage_all().wait().unwrap();
        repo.commit("on side", CommitOptions::default()).unwrap();
        let side = head(&dir);
        git(&dir, &["switch", "-q", "main"]);
        git(&dir, &["branch", "-q", "-D", "side"]);
        let tl = repo.timeline(&[]).wait().unwrap();
        let p = tl
            .iter()
            .find_map(|m| match &m.put_back {
                Some(p @ PutBack::Branch { name, .. }) if name == "side" => Some(p.clone()),
                _ => None,
            })
            .unwrap();
        repo.put_back(&p).wait().unwrap();
        assert_eq!(git(&dir, &["rev-parse", "side"]).trim(), side);

        // A stash dropped, found again by fsck and stored back.
        std::fs::write(dir.join("f"), "dirty").unwrap();
        repo.stash_push("keep me", false).wait().unwrap();
        // Dropped outside the app: no backup, so git fsck finds it.
        git(&dir, &["stash", "drop", "-q"]);
        assert!(repo.stashes().wait().unwrap().is_empty());
        let tl = repo.timeline(&[]).wait().unwrap();
        let s = tl
            .iter()
            .find(|m| m.source == Source::DroppedStash)
            .expect("the dropped stash is listed");
        assert!(s.what.contains("keep me"));
        repo.put_back(s.put_back.as_ref().unwrap()).wait().unwrap();
        assert_eq!(repo.stashes().wait().unwrap().len(), 1);

        // Dropped in the app: its backup keeps it, and puts it back.
        repo.stash_drop("stash@{0}").wait().unwrap();
        assert!(repo.stashes().wait().unwrap().is_empty());
        let tl = repo.timeline(&[]).wait().unwrap();
        let b = tl
            .iter()
            .find(|m| m.source == Source::Backup && m.what.contains("drop stash"))
            .expect("the backup is listed");
        assert!(matches!(b.put_back, Some(PutBack::Stash { .. })));
        repo.put_back(b.put_back.as_ref().unwrap()).wait().unwrap();
        assert_eq!(repo.stashes().wait().unwrap().len(), 1);
    }
}
