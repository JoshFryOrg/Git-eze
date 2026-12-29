//! Submodules: `git submodule status` (one fixed-format line each), update / init, and the summary
//! of what a submodule change brings in (`Subproject commit` lines of a patch, then the commits
//! between the two ids, read inside the submodule).

use std::path::PathBuf;

use super::repo::Repo;
use super::{GitError, Mode};

/// Where a submodule stands against the commit the parent repository records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubState {
    /// Checked out at the recorded commit.
    UpToDate,
    /// Not initialised (`-`): no files yet.
    NotInitialised,
    /// Checked out at another commit (`+`): update to the recorded one, or commit the new one.
    OutOfDate,
    /// In a merge conflict (`U`).
    Conflicted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Submodule {
    pub path: String,
    /// The commit checked out (or recorded, when not initialised).
    pub commit: String,
    pub state: SubState,
    /// Files changed inside it (from the parent's status), filled by the caller.
    pub dirty: bool,
}

/// Parses `git submodule status`: `<flag><sha> <path>[ (<describe>)]` per line. The describe part
/// is only present for checked-out submodules, so it is cut only from an initialised line.
pub fn parse_status(out: &[u8]) -> Result<Vec<Submodule>, GitError> {
    let text = String::from_utf8_lossy(out);
    let mut list = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let bad = || GitError::Parse {
            what: "submodule status",
            detail: format!("{line:?}"),
        };
        let mut chars = line.chars();
        let flag = chars.next().ok_or_else(bad)?;
        let rest = chars.as_str();
        let (commit, after) = rest.split_once(' ').ok_or_else(bad)?;
        if !super::oid::is_full_id(commit) {
            return Err(bad());
        }
        let state = match flag {
            ' ' => SubState::UpToDate,
            '-' => SubState::NotInitialised,
            '+' => SubState::OutOfDate,
            'U' => SubState::Conflicted,
            _ => return Err(bad()),
        };
        let path = match (state, after.rfind(" (")) {
            (SubState::NotInitialised, _) | (_, None) => after,
            (_, Some(i)) if after.ends_with(')') => &after[..i],
            _ => after,
        };
        list.push(Submodule {
            path: path.to_string(),
            commit: commit.to_string(),
            state,
            dirty: false,
        });
    }
    Ok(list)
}

/// The submodules to bring along after a pull, from their states before and after it: those that
/// were in step and no longer are, and those the pull brought. One already at another commit, or
/// never set up here, was left so on purpose and stays.
pub fn left_behind(before: &[Submodule], after: &[Submodule]) -> Vec<String> {
    let was = |path: &str| before.iter().find(|b| b.path == path).map(|b| b.state);
    after
        .iter()
        .filter(|a| match a.state {
            SubState::OutOfDate => was(&a.path) == Some(SubState::UpToDate),
            SubState::NotInitialised => was(&a.path).is_none(),
            _ => false,
        })
        .map(|a| a.path.clone())
        .collect()
}

/// The old and new commit of a submodule change in a patch (`-Subproject commit <id>` /
/// `+Subproject commit <id>`); a side is `None` when the submodule was added or removed.
pub fn subproject_change(patch: &str) -> Option<(Option<String>, Option<String>)> {
    let mut old = None;
    let mut new = None;
    for l in patch.lines() {
        if let Some(id) = l.strip_prefix("-Subproject commit ") {
            old = Some(id.trim().trim_end_matches("-dirty").to_string());
        } else if let Some(id) = l.strip_prefix("+Subproject commit ") {
            new = Some(id.trim().trim_end_matches("-dirty").to_string());
        }
    }
    (old.is_some() || new.is_some()).then_some((old, new))
}

/// One commit in a submodule summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubCommit {
    pub id: String,
    pub subject: String,
    /// Brought in by the change (`true`) or taken away (`false`, the change went backwards).
    pub added: bool,
}

/// Parses `log --left-right --format=%m%x00%H%x00%s%x00` (`<` taken away, `>` brought in).
pub fn parse_summary(out: &[u8]) -> Vec<SubCommit> {
    let text = String::from_utf8_lossy(out);
    let mut f = text.split('\0').map(|s| s.trim_start_matches('\n'));
    let mut list = Vec::new();
    while let (Some(m), Some(id), Some(subject)) = (f.next(), f.next(), f.next()) {
        if id.is_empty() {
            break;
        }
        list.push(SubCommit {
            id: id.into(),
            subject: subject.into(),
            added: m != "<",
        });
    }
    list
}

/// The summary of a submodule change: the commits between `old` and `new`, or why there is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Summary {
    Commits(Vec<SubCommit>),
    Added(String),
    Removed(String),
    /// The submodule is not checked out here, or lacks one of the commits (fetch it first).
    Unavailable,
}

impl Repo {
    pub async fn submodules(&self) -> Result<Vec<Submodule>, GitError> {
        // No `.gitmodules`: skip the call (it is the common case and costs a process).
        if !self.root.join(".gitmodules").exists() {
            return Ok(Vec::new());
        }
        parse_status(
            &self
                .git
                .run_async(["submodule", "status"], Mode::Background)
                .await?,
        )
    }

    /// The folder of a submodule, to open it as its own repository.
    pub fn submodule_dir(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    /// Pulls, then with `submodules` updates the ones the pull left behind ([`left_behind`]).
    pub async fn pull_with_submodules(
        &self,
        how: super::branch_ops::PullMode,
        submodules: bool,
        progress: &super::runner::Progress,
    ) -> Result<(), GitError> {
        // Not knowing how they stood is no reason to refuse the pull: they are then left alone.
        let before = match submodules {
            true => self.submodules().await.ok(),
            false => None,
        };
        self.pull(how, progress).await?;
        if let Some(before) = before {
            for path in left_behind(&before, &self.submodules().await?) {
                self.update_submodules(Some(&path), progress).await?;
            }
        }
        Ok(())
    }

    /// Initialises (when needed) and checks out the recorded commit; `None` for all of them.
    pub async fn update_submodules(
        &self,
        path: Option<&str>,
        progress: &super::runner::Progress,
    ) -> Result<(), GitError> {
        let mut a: Vec<String> = ["submodule", "update", "--init", "--recursive", "--progress"]
            .map(String::from)
            .into();
        if let Some(p) = path {
            a.extend(["--".into(), p.into()]);
        }
        self.git
            .run_streaming_async(a, Mode::User, progress)
            .await
            .map(|_| ())
    }

    /// What a submodule change brings in, read inside the submodule (`Mode::Background`).
    pub async fn submodule_summary(
        &self,
        path: &str,
        old: Option<&str>,
        new: Option<&str>,
    ) -> Summary {
        let (old, new) = match (old, new) {
            (Some(o), Some(n)) => (o, n),
            (None, Some(n)) => return Summary::Added(n.into()),
            (Some(o), None) => return Summary::Removed(o.into()),
            (None, None) => return Summary::Unavailable,
        };
        let mut r = self.git.clone();
        r.dir = self.submodule_dir(path);
        if !r.dir.join(".git").exists() {
            return Summary::Unavailable;
        }
        match r
            .run_async(
                [
                    "log".to_string(),
                    "--left-right".into(),
                    "--max-count=200".into(),
                    "--format=%m%x00%H%x00%s%x00".into(),
                    format!("{old}...{new}"),
                    "--".into(),
                ],
                Mode::Background,
            )
            .await
        {
            Ok(out) => Summary::Commits(parse_summary(&out)),
            Err(_) => Summary::Unavailable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn parses_status_lines() {
        let out = b" fde0c3ba79b75128cb096055a86187fd9896fbc5 my sub (heads/main)\n\
+0640e41e5ab88203cb779cb6aba345a3b36bc578 lib/a (v1.0-2-g0640e41)\n\
-1111111111111111111111111111111111111111 odd (name)\n\
U0000000000000000000000000000000000000000 c\n";
        let l = parse_status(out).unwrap();
        assert_eq!(l[0].path, "my sub");
        assert_eq!(l[0].state, SubState::UpToDate);
        assert_eq!(l[1].state, SubState::OutOfDate);
        assert_eq!(l[1].path, "lib/a");
        assert_eq!(
            l[2].path, "odd (name)",
            "no describe part when not initialised"
        );
        assert_eq!(l[2].state, SubState::NotInitialised);
        assert_eq!(l[3].state, SubState::Conflicted);
        assert!(parse_status(b"?abc x\n").is_err());
    }

    #[test]
    fn finds_subproject_lines() {
        let p = "diff --git a/s b/s\nindex 1..2 160000\n--- a/s\n+++ b/s\n@@ -1 +1 @@\n\
-Subproject commit aaa\n+Subproject commit bbb-dirty\n";
        assert_eq!(
            subproject_change(p),
            Some((Some("aaa".into()), Some("bbb".into())))
        );
        assert_eq!(
            subproject_change("+Subproject commit c\n"),
            Some((None, Some("c".into())))
        );
        assert_eq!(subproject_change("+text\n"), None);
        let s = parse_summary(b">\0abc\0two\0\n<\0def\0one\0\n");
        assert_eq!(s.len(), 2);
        assert!(s[0].added && !s[1].added);
        assert_eq!(s[1].subject, "one");
    }

    #[test]
    fn add_update_status_and_summary_in_temp_repos() {
        let tmp = tempfile::tempdir().unwrap();
        let sub = tmp.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        init(&sub);
        std::fs::write(sub.join("s"), "s\n").unwrap();
        git(&sub, &["add", "s"]);
        git(&sub, &["commit", "-q", "-m", "first"]);
        let dir = tmp.path().join("top");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        git(
            &dir,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                "../sub",
                "my sub",
            ],
        );
        git(&dir, &["commit", "-q", "-m", "add sub"]);
        // Local-path submodules need `protocol.file.allow` since git 2.38.1.
        let mut repo = user_repo(&dir);
        repo.git.env.push(("GIT_CONFIG_COUNT".into(), "1".into()));
        repo.git
            .env
            .push(("GIT_CONFIG_KEY_0".into(), "protocol.file.allow".into()));
        repo.git
            .env
            .push(("GIT_CONFIG_VALUE_0".into(), "always".into()));
        let l = repo.submodules().wait().unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].path, "my sub");
        assert_eq!(l[0].state, SubState::UpToDate);

        // A new commit inside: out of date, and the patch summary lists it.
        let inner = dir.join("my sub");
        std::fs::write(inner.join("t"), "t\n").unwrap();
        git(&inner, &["add", "t"]);
        git(&inner, &["commit", "-q", "-m", "second inside"]);
        assert_eq!(
            repo.submodules().wait().unwrap()[0].state,
            SubState::OutOfDate
        );
        let patch = repo
            .patch(&crate::git::diff::PatchSource::Unstaged {
                path: "my sub".into(),
            })
            .wait()
            .unwrap();
        let (old, new) = subproject_change(&patch).unwrap();
        match repo
            .submodule_summary("my sub", old.as_deref(), new.as_deref())
            .wait()
        {
            Summary::Commits(c) => {
                assert_eq!(c.len(), 1);
                assert_eq!(c[0].subject, "second inside");
                assert!(c[0].added);
            }
            other => panic!("{other:?}"),
        }

        // Update puts it back at the recorded commit.
        repo.update_submodules(Some("my sub"), &Default::default())
            .wait()
            .unwrap();
        assert_eq!(
            repo.submodules().wait().unwrap()[0].state,
            SubState::UpToDate
        );

        // A fresh clone has it not initialised until update.
        let clone = tmp.path().join("clone");
        git(
            tmp.path(),
            &["clone", "-q", &dir.to_string_lossy(), "clone"],
        );
        let mut c = user_repo(&clone);
        c.git.env = repo.git.env.clone();
        assert_eq!(
            c.submodules().wait().unwrap()[0].state,
            SubState::NotInitialised
        );
        c.update_submodules(None, &Default::default())
            .wait()
            .unwrap();
        assert_eq!(c.submodules().wait().unwrap()[0].state, SubState::UpToDate);
    }

    #[test]
    fn a_pull_brings_along_only_what_was_in_step_or_is_new() {
        let sub = |path: &str, state| Submodule {
            path: path.into(),
            commit: "a".repeat(40),
            state,
            dirty: false,
        };
        use SubState::*;
        let before = [
            sub("in-step", UpToDate),
            sub("own-work", OutOfDate),
            sub("never-wanted", NotInitialised),
            sub("untouched", UpToDate),
        ];
        let after = [
            sub("in-step", OutOfDate),
            sub("own-work", OutOfDate),
            sub("never-wanted", NotInitialised),
            sub("untouched", UpToDate),
            sub("new", NotInitialised),
        ];
        assert_eq!(left_behind(&before, &after), ["in-step", "new"]);
    }

    #[test]
    fn a_pull_updates_the_submodule_it_moved_and_the_setting_turns_it_off() {
        let tmp = tempfile::tempdir().unwrap();
        let make = |name: &str| {
            let dir = tmp.path().join(name);
            std::fs::create_dir(&dir).unwrap();
            init(&dir);
            dir
        };
        let lib = make("lib");
        git(&lib, &["commit", "-q", "--allow-empty", "-m", "one"]);
        let up = make("up");
        let allow = ["-c", "protocol.file.allow=always"];
        let sub = |dir: &std::path::Path, args: &[&str]| git(dir, &[&allow[..], args].concat());
        sub(&up, &["submodule", "add", "-q", "../lib", "lib"]);
        git(&up, &["commit", "-q", "-m", "add lib"]);
        sub(
            tmp.path(),
            &["clone", "-q", "--recurse-submodules", "up", "mine"],
        );
        let mine = tmp.path().join("mine");
        let mut repo = user_repo(&mine);
        for (k, v) in [
            ("GIT_CONFIG_COUNT", "1"),
            ("GIT_CONFIG_KEY_0", "protocol.file.allow"),
            ("GIT_CONFIG_VALUE_0", "always"),
        ] {
            repo.git.env.push((k.into(), v.into()));
        }
        let move_lib = |subject: &str| {
            let inner = up.join("lib");
            git(&inner, &["config", "user.name", "T"]);
            git(&inner, &["config", "user.email", "t@e"]);
            git(&inner, &["commit", "-q", "--allow-empty", "-m", subject]);
            git(
                &inner,
                &["push", "-q", "origin", "HEAD:refs/heads/moved", "-f"],
            );
            git(&up, &["commit", "-q", "-am", subject]);
        };
        let state = || repo.submodules().wait().unwrap()[0].state;
        let pull = |on| {
            let how = crate::git::branch_ops::PullMode::FfOnly;
            repo.pull_with_submodules(how, on, &Default::default())
                .wait()
                .unwrap()
        };
        move_lib("two");
        pull(true);
        assert_eq!(state(), SubState::UpToDate);
        move_lib("three");
        pull(false);
        assert_eq!(state(), SubState::OutOfDate);
        // Left at another commit: the next pull does not touch it.
        move_lib("four");
        pull(true);
        assert_eq!(state(), SubState::OutOfDate);
    }
}
