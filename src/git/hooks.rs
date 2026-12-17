//! Git hooks, made visible: which hooks this repository has (read-only), and which of them run for
//! a commit or a push. Hooks run because the user's git runs them; the app only shows them, streams
//! their output (`Runner::run_streaming`) and offers to skip them (`--no-verify`) when asked.

use std::path::{Path, PathBuf};

use super::repo::Repo;
use super::{GitError, Mode};

/// Every hook name git runs (githooks(5)), so other files in the folder are not listed.
pub const KNOWN: &[&str] = &[
    "applypatch-msg",
    "pre-applypatch",
    "post-applypatch",
    "pre-commit",
    "pre-merge-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "pre-rebase",
    "post-checkout",
    "post-merge",
    "pre-push",
    "pre-receive",
    "update",
    "proc-receive",
    "post-receive",
    "post-update",
    "reference-transaction",
    "push-to-checkout",
    "pre-auto-gc",
    "post-rewrite",
    "sendemail-validate",
    "fsmonitor-watchman",
    "p4-changelist",
    "p4-prepare-changelist",
    "p4-post-changelist",
    "p4-pre-submit",
    "post-index-change",
];

/// What the user is doing, for the hooks that can stop it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookedOp {
    Commit,
    Push,
}

/// The installed hooks that can stop `op`, in the order git runs them.
pub fn blocking_hooks(op: HookedOp, installed: &[String]) -> Vec<String> {
    let wanted: &[&str] = match op {
        HookedOp::Commit => &["pre-commit", "prepare-commit-msg", "commit-msg"],
        HookedOp::Push => &["pre-push"],
    };
    wanted
        .iter()
        .filter(|w| installed.iter().any(|i| i == *w))
        .map(|w| w.to_string())
        .collect()
}

/// The hook names among a folder's files: known names only, never `*.sample`, and on Unix only
/// executable files (git skips the rest). `files` is (file name, executable).
pub fn hook_names(files: &[(String, bool)]) -> Vec<String> {
    let mut out: Vec<String> = files
        .iter()
        .filter(|(name, exec)| KNOWN.contains(&name.as_str()) && (*exec || !cfg!(unix)))
        .map(|(n, _)| n.clone())
        .collect();
    out.sort();
    out
}

/// The hooks folder and its hooks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hooks {
    pub dir: PathBuf,
    pub names: Vec<String>,
}

fn list_dir(dir: &Path) -> Vec<(String, bool)> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    rd.filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file() || t.is_symlink()))
        .map(|e| {
            #[cfg(unix)]
            let exec = {
                use std::os::unix::fs::PermissionsExt;
                e.metadata()
                    .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
            };
            #[cfg(not(unix))]
            let exec = true;
            (e.file_name().to_string_lossy().into_owned(), exec)
        })
        .collect()
}

impl Repo {
    /// The hooks git will run here: `git rev-parse --git-path hooks` follows `core.hooksPath`, so
    /// hook managers that set it are covered.
    pub async fn hooks(&self) -> Result<Hooks, GitError> {
        let out = self
            .git
            .run_async(
                ["rev-parse", "--path-format=absolute", "--git-path", "hooks"],
                Mode::Background,
            )
            .await?;
        Ok(Self::hooks_in(PathBuf::from(
            String::from_utf8_lossy(&out).trim(),
        )))
    }

    /// The hooks installed in `dir`, git's hooks folder already found.
    pub fn hooks_in(dir: PathBuf) -> Hooks {
        let names = hook_names(&list_dir(&dir));
        Hooks { dir, names }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::ops::CommitOptions;
    use crate::git::repo::testutil::{git, init, user_repo};
    use crate::git::runner::Progress;

    #[test]
    fn names_and_blocking_hooks() {
        let files = [
            ("pre-commit".to_string(), true),
            ("pre-commit.sample".into(), true),
            ("README".into(), true),
            ("commit-msg".into(), true),
            ("pre-push".into(), true),
        ];
        let names = hook_names(&files);
        assert_eq!(names, ["commit-msg", "pre-commit", "pre-push"]);
        assert_eq!(
            blocking_hooks(HookedOp::Commit, &names),
            ["pre-commit", "commit-msg"]
        );
        assert_eq!(blocking_hooks(HookedOp::Push, &names), ["pre-push"]);
        assert!(blocking_hooks(HookedOp::Push, &[]).is_empty());
    }

    fn hook(dir: &Path, name: &str, body: &str) {
        let f = dir.join(name);
        std::fs::write(&f, format!("#!/bin/sh\n{body}\n")).unwrap();
        #[cfg(unix)]
        {
            crate::git::repo::testutil::make_executable(&f);
        }
    }

    #[test]
    fn hooks_pass_fail_and_are_skipped_with_output_captured() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        git(tmp.path(), &["init", "-q", "--bare", "r.git"]);
        let remote = tmp.path().join("r.git");
        git(&dir, &["remote", "add", "origin", remote.to_str().unwrap()]);
        let repo = user_repo(&dir);
        let hooks = tmp.path().join("hooks");
        std::fs::create_dir(&hooks).unwrap();
        git(&dir, &["config", "core.hooksPath", hooks.to_str().unwrap()]);
        hook(&hooks, "pre-commit", "echo 'lint ok' >&2");
        hook(
            &hooks,
            "commit-msg",
            "grep -q JIRA \"$1\" || { echo 'commit-msg: message needs a JIRA key' >&2; exit 1; }",
        );
        hook(
            &hooks,
            "pre-push",
            "echo 'pre-push: tests failed' >&2; exit 1",
        );
        let listed = repo.hooks().wait().unwrap();
        assert_eq!(listed.names, ["commit-msg", "pre-commit", "pre-push"]);

        std::fs::write(dir.join("f"), "1\n").unwrap();
        repo.stage_all().wait().unwrap();
        // Fails in commit-msg; the output of both hooks is in the error and the progress.
        let p = Progress::default();
        let err = repo
            .commit_streamed("no key", CommitOptions::default(), &p)
            .wait()
            .unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("lint ok") && text.contains("needs a JIRA key"),
            "{text}"
        );
        assert!(p.line().contains("JIRA"), "{}", p.line());
        // Passes when the hook is satisfied.
        repo.commit_streamed("JIRA-1 ok", CommitOptions::default(), &p)
            .wait()
            .unwrap();
        // Skipped on request.
        std::fs::write(dir.join("f"), "2\n").unwrap();
        repo.stage_all().wait().unwrap();
        repo.commit_streamed(
            "no key, hooks skipped",
            CommitOptions {
                amend: false,
                skip_hooks: true,
            },
            &p,
        )
        .wait()
        .unwrap();
        assert_eq!(
            git(&dir, &["log", "-1", "--format=%s"]).trim(),
            "no key, hooks skipped"
        );

        // pre-push blocks a push, with its output; skipping hooks lets it through.
        let err = repo.push_branch(false, false, &p).unwrap_err();
        assert!(err.to_string().contains("tests failed"), "{err}");
        repo.push_branch_with(false, false, true, &p)
            .wait()
            .unwrap();
        assert_eq!(
            git(&remote, &["log", "-1", "--format=%s", "main"]).trim(),
            "no key, hooks skipped"
        );
    }
}
