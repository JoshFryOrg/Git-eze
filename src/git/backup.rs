//! Backup refs: before every destructive action the app writes
//! `refs/git-eze/backup/<unix time>-<action>/<what>` with the user's git (`git update-ref`), so
//! the work it would drop stays reachable whatever the reflog's expiry (decisions/next-features.md
//! D1 and D2, N1c: hidden, listed in the timeline, kept 30 days, clearable). `<what>` is the
//! branch moved or deleted, `HEAD` on a detached HEAD, `stash` for a dropped stash, or
//! `remotes/<remote>/<branch>` for what a force-push replaces. They sit outside `refs/heads`
//! and `refs/tags`, so they are never pushed or shown as branches.

use std::collections::HashSet;

use super::repo::Repo;
use super::timeline::{Moment, PutBack, Source};
use super::{GitError, Mode};

pub const PREFIX: &str = "refs/git-eze/backup/";
/// How long a backup is kept (D2): removed at the first app start after this.
pub const KEEP_SECS: i64 = 30 * 24 * 60 * 60;

/// One backup ref.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backup {
    pub refname: String,
    /// Unix seconds when it was written.
    pub time: i64,
    /// What was about to happen (`reset`, `delete-branch`, `drop-stash`, `force-push`...).
    pub action: String,
    /// What it saves: a branch, `HEAD`, `stash` or `remotes/<remote>/<branch>`.
    pub what: String,
    pub id: String,
    /// The commit's subject: a discarded file's path.
    pub subject: String,
}

/// The ref name for a backup. Pure.
pub fn refname(time: i64, action: &str, what: &str) -> String {
    format!("{PREFIX}{time}-{action}/{what}")
}

/// Reads a backup ref name back. Pure.
pub fn parse(refname: &str, id: &str, subject: &str) -> Option<Backup> {
    let rest = refname.strip_prefix(PREFIX)?;
    let (head, what) = rest.split_once('/')?;
    let (time, action) = head.split_once('-')?;
    Some(Backup {
        refname: refname.to_string(),
        time: time.parse().ok()?,
        action: action.to_string(),
        what: what.to_string(),
        id: id.to_string(),
        subject: subject.to_string(),
    })
}

/// Whether a backup written at `time` is past its 30 days at `now`. Pure.
pub fn expired(time: i64, now: i64) -> bool {
    now - time > KEEP_SECS
}

/// A backup as a timeline moment: a branch comes back under its own name when it is gone (or
/// moves back when it is the current one), else beside it as `<branch>-backup-<time>`; a stash
/// goes back on the list; a remote branch is kept as a new local branch. Pure.
pub fn moment(b: &Backup, current: Option<&str>, branches: &HashSet<String>) -> Moment {
    if b.what.starts_with(super::discarded::FILES) {
        return Moment {
            time: b.time,
            source: Source::Backup,
            what: format!("discarded {}", b.subject),
            put_back: Some(PutBack::File {
                id: b.id.clone(),
                path: b.subject.clone(),
            }),
        };
    }
    let beside = |name: &str| PutBack::Branch {
        name: format!("{name}-backup-{}", b.time),
        id: b.id.clone(),
    };
    let put_back = match b.what.as_str() {
        "stash" => PutBack::Stash {
            id: b.id.clone(),
            message: format!("backup before {}", b.action),
        },
        "HEAD" => PutBack::Reset(b.id.clone()),
        w if w.starts_with("remotes/") => beside(w.rsplit('/').next().unwrap_or(w)),
        w if current == Some(w) => PutBack::Reset(b.id.clone()),
        w if branches.contains(w) => beside(w),
        w => PutBack::Branch {
            name: w.to_string(),
            id: b.id.clone(),
        },
    };
    Moment {
        time: b.time,
        source: Source::Backup,
        what: format!("backup before {} ({})", b.action.replace('-', " "), b.what),
        put_back: Some(put_back),
    }
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Repo {
    /// Writes a backup of `rev` before `action`, naming `what` it saves. Nothing is written when
    /// `rev` names no commit (nothing to lose). Returns the ref written.
    pub async fn backup(
        &self,
        action: &str,
        rev: &str,
        what: &str,
    ) -> Result<Option<String>, GitError> {
        let Ok(id) = self
            .git
            .run_async(
                [
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    &format!("{rev}^{{commit}}"),
                ],
                Mode::Background,
            )
            .await
        else {
            return Ok(None);
        };
        let id = String::from_utf8_lossy(&id).trim().to_string();
        let name = refname(now(), action, what);
        self.git
            .run_async(
                [
                    "update-ref",
                    "-m",
                    &format!("git-eze backup: {action}"),
                    &name,
                    &id,
                ],
                Mode::User,
            )
            .await?;
        Ok(Some(name))
    }

    /// A backup of HEAD (its branch, or `HEAD` when detached) before `action`.
    pub async fn backup_head(&self, action: &str) -> Result<Option<String>, GitError> {
        let what = self
            .git
            .run_async(
                ["symbolic-ref", "--quiet", "--short", "HEAD"],
                Mode::Background,
            )
            .await
            .map(|o| String::from_utf8_lossy(&o).trim().to_string())
            .unwrap_or_else(|_| "HEAD".into());
        self.backup(action, "HEAD", &what).await
    }

    /// Every backup, newest first.
    pub async fn backups(&self) -> Result<Vec<Backup>, GitError> {
        let out = self
            .git
            .run_async(
                [
                    "for-each-ref",
                    "--format=%(refname)%00%(objectname)%00%(contents:subject)",
                    PREFIX,
                ],
                Mode::Background,
            )
            .await?;
        let mut list: Vec<Backup> = String::from_utf8_lossy(&out)
            .lines()
            .filter_map(|l| {
                let mut f = l.splitn(3, '\0');
                parse(f.next()?, f.next()?, f.next()?)
            })
            .collect();
        list.sort_by_key(|b| std::cmp::Reverse(b.time));
        Ok(list)
    }

    /// Deletes the given backup refs in one `git update-ref --stdin`, as the app's own
    /// housekeeping (`mode`) or the user's Clear.
    async fn delete_backups(&self, refs: &[String], mode: Mode) -> Result<usize, GitError> {
        if refs.is_empty() {
            return Ok(0);
        }
        let input: String = refs.iter().map(|r| format!("delete {r}\n")).collect();
        self.git
            .run_with_input_async(["update-ref", "--stdin"], mode, Some(input.as_bytes()))
            .await?;
        Ok(refs.len())
    }

    /// Removes the backups older than 30 days (run when the app starts). Returns how many.
    pub async fn prune_backups(&self) -> Result<usize, GitError> {
        let now = now();
        let old: Vec<String> = self
            .backups()
            .await?
            .into_iter()
            .filter(|b| expired(b.time, now))
            .map(|b| b.refname)
            .collect();
        self.delete_backups(&old, Mode::Background).await
    }

    /// Removes every backup (Settings, Advanced, "Clear"). Returns how many.
    pub async fn clear_backups(&self) -> Result<usize, GitError> {
        let all: Vec<String> = self
            .backups()
            .await?
            .into_iter()
            .map(|b| b.refname)
            .collect();
        self.delete_backups(&all, Mode::User).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::ops::CommitOptions;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn names_read_back() {
        let r = refname(1_700_000_000, "delete-branch", "feature/x");
        assert_eq!(r, "refs/git-eze/backup/1700000000-delete-branch/feature/x");
        let b = parse(&r, "abc", "s").unwrap();
        assert_eq!(
            (b.time, b.action.as_str(), b.what.as_str()),
            (1_700_000_000, "delete-branch", "feature/x")
        );
        assert_eq!(parse("refs/heads/main", "abc", ""), None);
        assert_eq!(parse("refs/git-eze/backup/x-reset/main", "abc", ""), None);
        assert!(expired(0, KEEP_SECS + 1));
        assert!(!expired(0, KEEP_SECS));
    }

    #[test]
    fn each_kind_of_backup_has_its_put_back() {
        let b = |what: &str| Backup {
            refname: String::new(),
            time: 7,
            action: "reset".into(),
            what: what.into(),
            id: "c".into(),
            subject: String::new(),
        };
        let branches: HashSet<String> = ["main", "other"].map(String::from).into();
        let p = |what| moment(&b(what), Some("main"), &branches).put_back.unwrap();
        assert_eq!(p("main"), PutBack::Reset("c".into()));
        assert_eq!(p("HEAD"), PutBack::Reset("c".into()));
        assert_eq!(
            p("other"),
            PutBack::Branch {
                name: "other-backup-7".into(),
                id: "c".into()
            }
        );
        assert_eq!(
            p("gone"),
            PutBack::Branch {
                name: "gone".into(),
                id: "c".into()
            }
        );
        assert_eq!(
            p("remotes/origin/main"),
            PutBack::Branch {
                name: "main-backup-7".into(),
                id: "c".into()
            }
        );
        assert!(matches!(p("stash"), PutBack::Stash { .. }));
    }

    #[test]
    fn backups_are_written_listed_hidden_and_cleared() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        assert_eq!(
            repo.backup_head("reset").wait().unwrap(),
            None,
            "no commit yet"
        );
        std::fs::write(dir.join("f"), "1").unwrap();
        repo.stage_all().wait().unwrap();
        repo.commit("one", CommitOptions::default()).unwrap();
        let name = repo.backup_head("reset").wait().unwrap().unwrap();
        assert!(name.ends_with("-reset/main"));
        // An old one, pruned; the new one stays.
        let old = refname(1, "reset", "main");
        git(&dir, &["update-ref", &old, "HEAD"]);
        assert_eq!(repo.backups().wait().unwrap().len(), 2);
        assert_eq!(repo.prune_backups().wait().unwrap(), 1);
        assert_eq!(repo.backups().wait().unwrap().len(), 1);
        // Never a branch.
        assert!(!git(&dir, &["branch", "--list"]).contains("backup"));
        assert_eq!(repo.clear_backups().wait().unwrap(), 1);
        assert!(repo.backups().wait().unwrap().is_empty());
    }
}
