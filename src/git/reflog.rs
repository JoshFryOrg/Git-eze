//! Undo and redo, driven by HEAD's reflog: what the last action was, and how to put HEAD back
//! where it was before it. The planning is pure (tested on captured reflogs); carrying a plan out
//! runs the user's git like any other write, with `GIT_REFLOG_ACTION` naming the app's own undo and
//! redo so the next undo steps over them.

use super::repo::Repo;
use super::{GitError, Mode};

/// Reflog subject prefix of the app's own undo, so an undone action is not offered again.
pub const UNDO_ACTION: &str = "git-eze undo";
/// Reflog subject prefix of the app's own redo.
pub const REDO_ACTION: &str = "git-eze redo";

/// `git reflog` format read by [`parse`]: `%H %gs`, unit-separated, one entry per line.
pub const FORMAT: &str = "--format=%H%x1f%gs";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Where HEAD pointed after this action.
    pub id: String,
    /// What git wrote: `commit: msg`, `checkout: moving from a to b`, `reset: moving to X`...
    pub subject: String,
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Entry>, GitError> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let Some((id, subject)) = line.split_once('\u{1f}') else {
            return Err(GitError::Parse {
                what: "reflog",
                detail: line.chars().take(200).collect(),
            });
        };
        out.push(Entry {
            id: id.to_string(),
            subject: subject.to_string(),
        });
    }
    Ok(out)
}

/// The branches left most recently, newest first, each once. A commit's id can be among them
/// (HEAD was detached there): the caller keeps the names that are branches.
pub fn left_branches(entries: &[Entry]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in entries {
        if let Some(moved) = e.subject.strip_prefix("checkout: moving from ")
            && let Some((from, _)) = moved.split_once(" to ")
            && !out.iter().any(|b| b == from)
        {
            out.push(from.to_string());
        }
    }
    out
}

/// How HEAD is put back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// `git reset --soft`: a commit or amend undone, its changes left staged.
    Soft(String),
    /// `git reset --keep`: a merge, cherry-pick, revert, rebase or pull undone. Uncommitted work
    /// is kept, and git refuses rather than overwrite it.
    Keep(String),
    /// A reset undone: `--mixed` when the files already match the old commit (a soft or mixed
    /// reset), else `--keep` (a hard reset).
    Restore(String),
    /// A checkout undone: switch back to this branch (or commit).
    Checkout(String),
}

impl Action {
    /// The commit HEAD ends on.
    pub fn target(&self) -> &str {
        match self {
            Action::Soft(t) | Action::Keep(t) | Action::Restore(t) | Action::Checkout(t) => t,
        }
    }
}

/// What the Undo button would do now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The action being undone, in git's words (`commit: fix typo`).
    pub undoes: String,
    pub action: Action,
    /// HEAD now; the redo goes back here.
    pub from: String,
}

/// Why nothing can be undone, for the button's tooltip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoUndo {
    Nothing,
    /// The first commit has no earlier state.
    Initial,
    /// An action the app does not know how to put back (named).
    Unknown(String),
}

/// The undo for the newest reflog entry that is not itself an undo or a no-op. Pure.
pub fn plan(entries: &[Entry]) -> Result<Plan, NoUndo> {
    let mut undone = 0usize;
    let mut i = 0;
    while i < entries.len() {
        let e = &entries[i];
        let prev = entries.get(i + 1);
        // `git stash` and similar write "reset: moving to HEAD" without moving: not an action.
        if e.subject.starts_with("reset: moving to HEAD") && prev.is_some_and(|p| p.id == e.id) {
            i += 1;
            continue;
        }
        if e.subject.starts_with(UNDO_ACTION) {
            undone += 1;
            i += 1;
            continue;
        }
        if undone > 0 {
            undone -= 1;
            i = skip_operation(entries, i) + 1;
            continue;
        }
        let verb = e.subject.split(':').next().unwrap_or("").trim();
        if verb == "commit (initial)" {
            return Err(NoUndo::Initial);
        }
        let end = skip_operation(entries, i);
        let Some(before) = entries.get(end + 1) else {
            return Err(NoUndo::Initial);
        };
        let action = match verb {
            "commit" | "commit (amend)" => Action::Soft(before.id.clone()),
            v if v.starts_with("checkout") => match checkout_from(&e.subject) {
                Some(from) => Action::Checkout(from),
                None => return Err(NoUndo::Unknown(e.subject.clone())),
            },
            v if v.starts_with("reset") || v.starts_with(REDO_ACTION) => {
                Action::Restore(before.id.clone())
            }
            v if v.starts_with("merge")
                || v.starts_with("commit (merge)")
                || v.starts_with("cherry-pick")
                || v.starts_with("revert")
                || v.starts_with("pull")
                || v.starts_with("rebase")
                || v.starts_with("am") =>
            {
                Action::Keep(before.id.clone())
            }
            _ => return Err(NoUndo::Unknown(e.subject.clone())),
        };
        return Ok(Plan {
            undoes: entries[i].subject.clone(),
            action,
            from: entries[0].id.clone(),
        });
    }
    Err(NoUndo::Nothing)
}

/// A rebase writes one entry per step; its `(finish)` entry and everything back to its `(start)`
/// are one action. Returns the index of the operation's oldest entry.
/// What redoes the last undo, read from the reflog alone (the command line keeps no redo stack
/// between runs, unlike the app): when HEAD's latest entry is an undo, work out what that undo
/// took back (the [`plan`] of the entries before it) and go forward again. A checkout undone
/// switches back to where it went; anything else is put back as [`Action::Restore`] (files kept
/// when they already match, else `--keep`, which refuses to overwrite work).
pub fn redo_plan(entries: &[Entry]) -> Option<Action> {
    let last = entries.first()?;
    if !last.subject.starts_with(UNDO_ACTION) {
        return None;
    }
    let before = entries.get(1)?;
    // git writes a bare `GIT_REFLOG_ACTION` for a checkout, so the undo's own subject cannot
    // say it was one: the plan it carried out can.
    if let Ok(undone) = plan(&entries[1..])
        && matches!(undone.action, Action::Checkout(_))
        && let Some(to) = checkout_to(&undone.undoes)
    {
        return Some(Action::Checkout(to));
    }
    Some(Action::Restore(before.id.clone()))
}

fn checkout_to(subject: &str) -> Option<String> {
    let rest = subject.split_once("moving from ")?.1;
    let (_, to) = rest.rsplit_once(" to ")?;
    (!to.is_empty()).then(|| to.to_string())
}

fn skip_operation(entries: &[Entry], i: usize) -> usize {
    let s = &entries[i].subject;
    let Some(kind) = s.split(" (").next().filter(|_| s.contains(" (finish)")) else {
        return i;
    };
    let start = format!("{kind} (start)");
    entries[i..]
        .iter()
        .position(|e| e.subject.starts_with(&start))
        .map_or(i, |p| i + p)
}

/// `checkout: moving from <from> to <to>` gives `<from>`.
fn checkout_from(subject: &str) -> Option<String> {
    let rest = subject.split_once("moving from ")?.1;
    let (from, _) = rest.rsplit_once(" to ")?;
    (!from.is_empty()).then(|| from.to_string())
}

impl Repo {
    /// HEAD's recent reflog.
    pub async fn reflog(&self) -> Result<Vec<Entry>, GitError> {
        match self
            .git
            .run_async(
                ["reflog", "show", "-n", "200", FORMAT, "HEAD", "--"],
                Mode::Background,
            )
            .await
        {
            Ok(out) => parse(&out),
            // A repository with no commits yet has no reflog.
            Err(GitError::Failed { .. }) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// Whether `id` is on a remote branch: undoing it would undo a push, which the app never does.
    pub async fn is_pushed(&self, id: &str) -> Result<bool, GitError> {
        let out = self
            .git
            .run_async(
                ["branch", "-r", "--contains", id, "--format=%(refname)"],
                Mode::Background,
            )
            .await?;
        Ok(!String::from_utf8_lossy(&out).trim().is_empty())
    }

    /// Whether `a` is an ancestor of (or equal to) `b`.
    pub(crate) async fn is_ancestor(&self, a: &str, b: &str) -> Result<bool, GitError> {
        match self
            .git
            .run_async(["merge-base", "--is-ancestor", a, b], Mode::Background)
            .await
        {
            Ok(_) => Ok(true),
            Err(GitError::Failed { code: Some(1), .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Whether carrying out `action` would take a pushed commit off the branch: HEAD is on a
    /// remote and the target does not contain it.
    pub async fn undo_unpushes(&self, action: &Action) -> Result<bool, GitError> {
        if matches!(action, Action::Checkout(_)) {
            return Ok(false);
        }
        let head = self
            .git
            .run_async(["rev-parse", "HEAD"], Mode::Background)
            .await?;
        let head = String::from_utf8_lossy(&head).trim().to_string();
        Ok(self.is_pushed(&head).await? && !self.is_ancestor(&head, action.target()).await?)
    }

    /// Whether every file that `HEAD` and `target` differ in is on disk as `target` has it, as a
    /// mixed reset leaves them: added files too, which the staging area no longer knows. Other
    /// edits don't count, as going back to `target` leaves them alone. Read through a staging area
    /// of its own, never the user's.
    async fn files_are_at(&self, target: &str) -> Result<bool, GitError> {
        let names = |out: Vec<u8>| -> std::collections::HashSet<Vec<u8>> {
            out.split(|b| *b == 0)
                .filter(|n| !n.is_empty())
                .map(<[u8]>::to_vec)
                .collect()
        };
        let list = ["diff", "--name-only", "--no-renames", "-z"];
        let moved = self
            .git
            .run_async(
                list.iter().copied().chain(["HEAD", target, "--"]),
                Mode::Background,
            )
            .await?;
        let index = super::discarded::OwnIndex::new();
        let mut runner = self.git.clone();
        runner
            .env
            .push(("GIT_INDEX_FILE".into(), index.path().into()));
        runner
            .run_async(["read-tree", target], Mode::Background)
            .await?;
        let edited = runner
            .run_async(list.iter().copied().chain(["--"]), Mode::Background)
            .await?;
        Ok(names(moved).is_disjoint(&names(edited)))
    }

    /// Carries out an undo (`label` = [`UNDO_ACTION`]) or redo ([`REDO_ACTION`]).
    pub async fn run_undo(&self, action: &Action, label: &str) -> Result<(), GitError> {
        let mut runner = self.git.clone();
        runner.env.push(("GIT_REFLOG_ACTION".into(), label.into()));
        let run = async |args: &[&str]| {
            runner
                .run_async(args.iter().copied(), Mode::User)
                .await
                .map(|_| ())
        };
        match action {
            Action::Soft(t) => run(&["reset", "-q", "--soft", t, "--"]).await,
            Action::Keep(t) => run(&["reset", "-q", "--keep", t, "--"]).await,
            Action::Restore(t) => {
                let same = self.files_are_at(t).await?;
                let mode = if same { "--mixed" } else { "--keep" };
                run(&["reset", "-q", mode, t, "--"]).await
            }
            Action::Checkout(t) => {
                if self.branch_exists_named(t).await {
                    run(&["checkout", "-q", t, "--"]).await
                } else {
                    run(&["checkout", "-q", "--detach", t, "--"]).await
                }
            }
        }
    }

    async fn branch_exists_named(&self, name: &str) -> bool {
        let full = format!("refs/heads/{name}");
        self.git
            .run_async(
                ["show-ref", "--verify", "--quiet", full.as_str()],
                Mode::Background,
            )
            .await
            .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::ops::CommitOptions;
    use crate::git::repo::testutil::{git, init, user_repo};
    use std::path::Path;

    fn e(id: &str, subject: &str) -> Entry {
        Entry {
            id: id.into(),
            subject: subject.into(),
        }
    }

    #[test]
    fn parses_a_captured_reflog() {
        // From `git reflog --format=%H%x1f%gs` (git 2.56), shortened ids.
        let out = b"08d7\x1freset: moving to HEAD\n08d7\x1fcommit: again\n0ad4\x1freset: moving to HEAD~1\n8062\x1fcheckout: moving from side to main\n";
        let r = parse(out).unwrap();
        assert_eq!(r.len(), 4);
        assert_eq!(r[1].subject, "commit: again");
        assert!(parse(b"no separator\n").is_err());
    }

    #[test]
    fn plans_each_kind_of_undo() {
        let log = [
            e("c", "reset: moving to HEAD"),
            e("c", "commit: again"),
            e("b", "commit (amend): two"),
            e("a", "commit (initial): one"),
        ];
        let p = plan(&log).unwrap();
        assert_eq!(p.undoes, "commit: again");
        assert_eq!(p.action, Action::Soft("b".into()));
        assert_eq!(p.from, "c");
        assert_eq!(plan(&log[2..]).unwrap().action, Action::Soft("a".into()));
        assert_eq!(plan(&log[3..]), Err(NoUndo::Initial));
        assert_eq!(plan(&[]), Err(NoUndo::Nothing));

        let co = [
            e("b", "checkout: moving from feat/x to main"),
            e("a", "commit: x"),
        ];
        assert_eq!(plan(&co).unwrap().action, Action::Checkout("feat/x".into()));
        let reset = [e("a", "reset: moving to HEAD~1"), e("b", "commit: x")];
        assert_eq!(plan(&reset).unwrap().action, Action::Restore("b".into()));
        let pick = [e("p", "cherry-pick: x"), e("b", "commit: y")];
        assert_eq!(plan(&pick).unwrap().action, Action::Keep("b".into()));
        let weird = [e("p", "bisect: x"), e("b", "commit: y")];
        assert!(matches!(plan(&weird), Err(NoUndo::Unknown(_))));
    }

    #[test]
    fn steps_over_undos_and_whole_rebases() {
        let log = [
            e("b", "git-eze undo: moving to b"),
            e("c", "commit: second"),
            e("b", "commit: first"),
            e("a", "commit: base"),
        ];
        let p = plan(&log).unwrap();
        assert_eq!(p.undoes, "commit: first");
        assert_eq!(p.action, Action::Soft("a".into()));

        let rebase = [
            e("r2", "rebase (finish): returning to refs/heads/main"),
            e("r2", "rebase (pick): two"),
            e("r1", "rebase (pick): one"),
            e("o", "rebase (start): checkout origin/main"),
            e("m", "commit: mine"),
        ];
        assert_eq!(plan(&rebase).unwrap().action, Action::Keep("m".into()));
    }

    fn head(dir: &Path) -> String {
        git(dir, &["rev-parse", "HEAD"]).trim().to_string()
    }

    #[test]
    fn redo_comes_from_the_reflog_after_an_undo() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        assert_eq!(redo_plan(&repo.reflog().wait().unwrap()), None);
        for n in ["1", "2"] {
            std::fs::write(dir.join("f"), n).unwrap();
            repo.stage_all().wait().unwrap();
            repo.commit(n, CommitOptions::default()).unwrap();
        }
        let two = head(&dir);
        assert_eq!(redo_plan(&repo.reflog().wait().unwrap()), None);
        let p = plan(&repo.reflog().wait().unwrap()).unwrap();
        repo.run_undo(&p.action, UNDO_ACTION).wait().unwrap();
        let redo = redo_plan(&repo.reflog().wait().unwrap()).unwrap();
        assert_eq!(redo, Action::Restore(two.clone()));
        repo.run_undo(&redo, REDO_ACTION).wait().unwrap();
        assert_eq!(head(&dir), two);
        // A checkout undone is redone by switching back.
        git(&dir, &["switch", "-q", "-c", "side"]);
        let p = plan(&repo.reflog().wait().unwrap()).unwrap();
        repo.run_undo(&p.action, UNDO_ACTION).wait().unwrap();
        assert_eq!(
            redo_plan(&repo.reflog().wait().unwrap()),
            Some(Action::Checkout("side".into()))
        );
    }

    #[test]
    fn undoes_and_redoes_commit_amend_checkout_and_reset() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        let undo = |repo: &Repo| {
            let p = plan(&repo.reflog().wait().unwrap()).unwrap();
            repo.run_undo(&p.action, UNDO_ACTION).wait().unwrap();
            p
        };
        std::fs::write(dir.join("f"), "1\n").unwrap();
        repo.stage_all().wait().unwrap();
        repo.commit("one", CommitOptions::default()).unwrap();
        let one = head(&dir);
        std::fs::write(dir.join("f"), "2\n").unwrap();
        repo.stage_all().wait().unwrap();
        repo.commit("two", CommitOptions::default()).unwrap();
        let two = head(&dir);

        // Commit: undone with its change left staged; redone.
        let p = undo(&repo);
        assert_eq!(head(&dir), one);
        assert_eq!(git(&dir, &["diff", "--cached", "--name-only"]).trim(), "f");
        repo.run_undo(&Action::Soft(p.from), REDO_ACTION)
            .wait()
            .unwrap();
        assert_eq!(head(&dir), two);

        // Amend: the commit before the amend comes back.
        repo.commit(
            "two, amended",
            CommitOptions {
                amend: true,
                skip_hooks: false,
            },
        )
        .unwrap();
        undo(&repo);
        assert_eq!(head(&dir), two);

        // Checkout: back on the branch we came from.
        git(&dir, &["switch", "-q", "-c", "side"]);
        undo(&repo);
        assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "main");

        // A hard reset: undone without touching other work.
        repo.reset(&one, crate::git::history::ResetMode::Hard)
            .wait()
            .unwrap();
        std::fs::write(dir.join("other"), "mine\n").unwrap();
        undo(&repo);
        assert_eq!(head(&dir), two);
        assert_eq!(std::fs::read_to_string(dir.join("f")).unwrap(), "2\n");
        assert!(dir.join("other").exists());
        // A mixed reset: undone with a clean tree.
        repo.reset(&one, crate::git::history::ResetMode::Mixed)
            .wait()
            .unwrap();
        undo(&repo);
        assert_eq!(head(&dir), two);
        assert_eq!(git(&dir, &["diff", "HEAD", "--name-only"]).trim(), "");

        // A mixed reset over a commit that added a file, with another edit under way: undone too,
        // the edit kept (seen refused in the app, 2026-12-28).
        std::fs::write(dir.join("added"), "new\n").unwrap();
        repo.stage(&["added".into()]).wait().unwrap();
        repo.commit("three", CommitOptions::default()).unwrap();
        let three = head(&dir);
        std::fs::write(dir.join("f"), "edited\n").unwrap();
        repo.reset(&two, crate::git::history::ResetMode::Mixed)
            .wait()
            .unwrap();
        undo(&repo);
        assert_eq!(head(&dir), three);
        assert_eq!(git(&dir, &["diff", "HEAD", "--name-only"]).trim(), "f");
        assert_eq!(std::fs::read_to_string(dir.join("f")).unwrap(), "edited\n");
    }

    #[test]
    fn never_undoes_a_push() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        git(tmp.path(), &["init", "-q", "--bare", "r.git"]);
        let repo = user_repo(&dir);
        for n in ["1", "2"] {
            std::fs::write(dir.join("f"), n).unwrap();
            repo.stage_all().wait().unwrap();
            repo.commit(n, CommitOptions::default()).unwrap();
        }
        let p = plan(&repo.reflog().wait().unwrap()).unwrap();
        assert!(!repo.undo_unpushes(&p.action).wait().unwrap());
        let remote = tmp.path().join("r.git");
        git(&dir, &["remote", "add", "origin", remote.to_str().unwrap()]);
        git(&dir, &["push", "-q", "-u", "origin", "main"]);
        assert!(repo.undo_unpushes(&p.action).wait().unwrap());
    }
}
