//! Large repositories (N3c): sparse checkout in cone mode, partial clone, and the two settings
//! that help git with many files (`core.fsmonitor`, `feature.manyFiles`). Every change goes
//! through the user's git (`git sparse-checkout`, `git config --local`) as a user action, after
//! the window or the command line has asked.

use super::repo::Repo;
use super::{GitError, Mode};

/// The repository's sparse checkout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sparse {
    pub enabled: bool,
    /// Cone mode: whole folders (git's default since 2.37).
    pub cone: bool,
    /// The folders checked out (cone mode); the patterns otherwise.
    pub dirs: Vec<String>,
}

/// One suggested setting for a large repository, with why it helps (the words are the UI's).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tune {
    pub key: &'static str,
    pub value: &'static str,
}

/// Above this many tracked files, `feature.manyFiles` (the index format and untracked cache
/// for big trees) is suggested.
pub const MANY_FILES: usize = 100_000;
/// Above this many, the file system monitor (`core.fsmonitor`, built into git on Windows and
/// macOS) is suggested: `git status` stops scanning every folder.
pub const MONITOR_FILES: usize = 20_000;

/// The settings worth suggesting for `files` tracked files, given the current values (`None`
/// when unset). The monitor only where git has its own (`fsmonitor_builtin`).
pub fn suggestions(
    files: usize,
    many_files: Option<&str>,
    fsmonitor: Option<&str>,
    fsmonitor_builtin: bool,
) -> Vec<Tune> {
    let on = |v: Option<&str>| v.is_some_and(|v| matches!(v, "true" | "1" | "yes" | "on"));
    let mut out = Vec::new();
    if files >= MONITOR_FILES && fsmonitor_builtin && !on(fsmonitor) {
        out.push(Tune {
            key: "core.fsmonitor",
            value: "true",
        });
    }
    if files >= MANY_FILES && !on(many_files) {
        out.push(Tune {
            key: "feature.manyFiles",
            value: "true",
        });
    }
    out
}

/// The keys the app may suggest and set: nothing else goes through [`Repo::set_tune`].
pub const TUNE_KEYS: [&str; 2] = ["core.fsmonitor", "feature.manyFiles"];

/// What a clone also asks for (the clone dialog's More options).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CloneOptions {
    /// Partial clone: file contents are downloaded when first needed (`--filter=blob:none`).
    pub partial: bool,
    /// Start with a sparse checkout of the top folder's files only (`--sparse`, cone mode).
    pub sparse: bool,
}

impl CloneOptions {
    /// The options' arguments, placed before `--`.
    pub fn args(self) -> Vec<&'static str> {
        let mut a = Vec::new();
        if self.partial {
            a.push("--filter=blob:none");
        }
        if self.sparse {
            a.push("--sparse");
        }
        a
    }
}

/// Folder lines a user typed: one per line, trimmed, slashes made forward and outer ones
/// removed, blanks and repeats dropped. A line starting with `-` or holding `..` is refused.
pub fn parse_dirs(text: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for l in text.lines() {
        let d = l.trim().replace('\\', "/");
        let d = d.trim_matches('/').to_string();
        if d.is_empty() {
            continue;
        }
        if d.starts_with('-') || d.split('/').any(|p| p == "..") {
            return Err(d);
        }
        if !out.contains(&d) {
            out.push(d);
        }
    }
    Ok(out)
}

impl Repo {
    async fn config_value(&self, key: &str) -> Option<String> {
        let out = self
            .git
            .run_accepting_with_input_async(
                ["config", "--get", key],
                Mode::Background,
                None,
                &[0, 1],
            )
            .await
            .ok()?;
        let v = String::from_utf8_lossy(&out).trim().to_string();
        (!v.is_empty()).then_some(v)
    }

    pub async fn sparse(&self) -> Result<Sparse, GitError> {
        let enabled = self.config_value("core.sparseCheckout").await.as_deref() == Some("true");
        let cone = self
            .config_value("core.sparseCheckoutCone")
            .await
            .is_none_or(|v| v == "true");
        let dirs = if enabled {
            let out = self
                .git
                .run_async(["sparse-checkout", "list"], Mode::Background)
                .await?;
            String::from_utf8_lossy(&out)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect()
        } else {
            Vec::new()
        };
        Ok(Sparse {
            enabled,
            cone,
            dirs,
        })
    }

    /// Checks out only `dirs` (and the files at the top), in cone mode.
    pub async fn sparse_set(&self, dirs: &[String]) -> Result<(), GitError> {
        let mut a: Vec<String> = vec!["sparse-checkout".into(), "set".into(), "--cone".into()];
        a.push("--".into());
        a.extend(dirs.iter().cloned());
        self.git.run_async(a, Mode::User).await.map(|_| ())
    }

    pub async fn sparse_add(&self, dirs: &[String]) -> Result<(), GitError> {
        let mut a: Vec<String> = vec!["sparse-checkout".into(), "add".into(), "--".into()];
        a.extend(dirs.iter().cloned());
        self.git.run_async(a, Mode::User).await.map(|_| ())
    }

    /// Every file checked out again.
    pub async fn sparse_disable(&self) -> Result<(), GitError> {
        self.git
            .run_async(["sparse-checkout", "disable"], Mode::User)
            .await
            .map(|_| ())
    }

    /// The top folders of the tree at HEAD: what a sparse checkout chooses from.
    pub async fn top_folders(&self) -> Result<Vec<String>, GitError> {
        let out = self
            .git
            .run_async(
                ["ls-tree", "-d", "-z", "--name-only", "HEAD"],
                Mode::Background,
            )
            .await?;
        Ok(out
            .split(|b| *b == 0)
            .filter(|p| !p.is_empty())
            .map(|p| String::from_utf8_lossy(p).into_owned())
            .collect())
    }

    /// How many files HEAD tracks (counted from `git ls-files -z`).
    pub async fn tracked_count(&self) -> Result<usize, GitError> {
        let out = self
            .git
            .run_async(["ls-files", "-z"], Mode::Background)
            .await?;
        Ok(out.split(|b| *b == 0).filter(|p| !p.is_empty()).count())
    }

    /// The suggestions for this repository ([`suggestions`]).
    pub async fn tunes(&self) -> Result<Vec<Tune>, GitError> {
        let files = self.tracked_count().await?;
        Ok(suggestions(
            files,
            self.config_value("feature.manyFiles").await.as_deref(),
            self.config_value("core.fsmonitor").await.as_deref(),
            cfg!(any(windows, target_os = "macos")),
        ))
    }

    /// Sets one suggested key in this repository's own config, through the user's git.
    pub async fn set_tune(&self, key: &str, value: &str) -> Result<(), GitError> {
        if !TUNE_KEYS.contains(&key) {
            return Err(GitError::Other(format!("{key} is not a suggested setting")));
        }
        self.git
            .run_async(["config", "--local", key, value], Mode::User)
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn suggestions_follow_the_size_the_platform_and_what_is_set() {
        assert!(suggestions(10, None, None, true).is_empty());
        let keys = |v: Vec<Tune>| v.iter().map(|t| t.key).collect::<Vec<_>>();
        assert_eq!(
            keys(suggestions(MONITOR_FILES, None, None, true)),
            vec!["core.fsmonitor"]
        );
        assert!(suggestions(MONITOR_FILES, None, None, false).is_empty());
        assert_eq!(
            keys(suggestions(MANY_FILES, None, Some("true"), true)),
            vec!["feature.manyFiles"]
        );
        assert!(suggestions(MANY_FILES, Some("true"), Some("true"), true).is_empty());
    }

    #[test]
    fn typed_folders_are_cleaned_and_unsafe_ones_refused() {
        assert_eq!(
            parse_dirs(" src/app/ \n\\docs\\\n\nsrc/app\n"),
            Ok(vec!["src/app".to_string(), "docs".to_string()])
        );
        assert!(parse_dirs("-x").is_err());
        assert!(parse_dirs("a/../b").is_err());
    }

    #[test]
    fn clone_options_add_their_flags() {
        assert!(CloneOptions::default().args().is_empty());
        let both = CloneOptions {
            partial: true,
            sparse: true,
        };
        assert_eq!(both.args(), vec!["--filter=blob:none", "--sparse"]);
    }

    #[test]
    fn a_sparse_checkout_is_set_listed_widened_and_turned_off() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("r");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        for d in ["a", "b", "c"] {
            std::fs::create_dir(dir.join(d)).unwrap();
            std::fs::write(dir.join(d).join("f.txt"), d).unwrap();
        }
        std::fs::write(dir.join("top.txt"), "t").unwrap();
        git(&dir, &["add", "."]);
        git(
            &dir,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@x",
                "commit",
                "-qm",
                "one",
            ],
        );
        let repo = user_repo(&dir);
        assert!(!repo.sparse().wait().unwrap().enabled);
        assert_eq!(repo.top_folders().wait().unwrap(), vec!["a", "b", "c"]);
        assert_eq!(repo.tracked_count().wait().unwrap(), 4);
        repo.sparse_set(&["a".into()]).wait().unwrap();
        let s = repo.sparse().wait().unwrap();
        assert!(s.enabled && s.cone);
        assert_eq!(s.dirs, vec!["a"]);
        assert!(!dir.join("b").join("f.txt").exists() && dir.join("top.txt").exists());
        repo.sparse_add(&["b".into()]).wait().unwrap();
        assert_eq!(repo.sparse().wait().unwrap().dirs, vec!["a", "b"]);
        repo.sparse_disable().wait().unwrap();
        assert!(dir.join("c").join("f.txt").exists());
        assert!(!repo.sparse().wait().unwrap().enabled);
        assert!(repo.set_tune("user.name", "x").wait().is_err());
        repo.set_tune("feature.manyFiles", "true").wait().unwrap();
        assert!(repo.tunes().wait().unwrap().is_empty());
    }
}
