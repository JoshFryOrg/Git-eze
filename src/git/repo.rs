//! A repository the app has open, and the typed reads it makes.

use std::path::{Path, PathBuf};

use super::{
    CommandLog, GitError, MIN_VERSION, Mode, ObjectFormat, Runner, diff, log, parse_version, refs,
    status,
};

#[derive(Clone)]
pub struct Repo {
    /// The work tree root (`git rev-parse --show-toplevel`).
    pub root: PathBuf,
    pub git: Runner,
    /// A bare repository: no work tree, `root` is the git folder itself. Actions that need files
    /// on disk are turned off with a reason.
    pub bare: bool,
    /// SHA-1 or SHA-256 (`git rev-parse --show-object-format`), read once when the repository
    /// opens. Ids are never assumed to be 40 long: see `git::oid`.
    pub format: ObjectFormat,
    /// How many digits git shows for a short id here (`git rev-parse --short HEAD`, which
    /// follows `core.abbrev` and grows with the repository), read when it opens; 7 when HEAD is
    /// unborn. Shorten ids with `git::oid::short(id, repo.abbrev)`, never a fixed slice.
    pub abbrev: usize,
}

/// Checks the `git` binary runs and is new enough; returns its version text.
pub async fn check_git(git: &Path, log: &CommandLog) -> Result<String, GitError> {
    let r = Runner::new(git, std::env::temp_dir(), log.clone());
    let out = String::from_utf8_lossy(&r.run_async(["--version"], Mode::Background).await?)
        .trim()
        .to_string();
    match parse_version(&out) {
        Some(v) if v >= MIN_VERSION => Ok(out),
        Some(_) => Err(GitError::Other(format!(
            "{out} is too old: Git-eze needs git {}.{} or newer",
            MIN_VERSION.0, MIN_VERSION.1
        ))),
        None => Err(GitError::Other(format!(
            "could not read the git version from {out:?}"
        ))),
    }
}

impl Repo {
    /// A stand-in for the repository at `path` until `open` answers: the folder as its root, the
    /// common defaults for the rest. The tab shows the repository screen with it at once and
    /// fills it in when git answers (maintainer, 2026-12-18: opening must change the screen at
    /// once). Never refreshed or written through.
    pub fn provisional(git: &Path, path: &Path, log: &CommandLog) -> Self {
        Self {
            root: path.to_path_buf(),
            git: Runner::new(git, path, log.clone()),
            bare: false,
            format: ObjectFormat::default(),
            abbrev: 7,
        }
    }

    /// Opens the repository containing `path`.
    pub async fn open(git: &Path, path: &Path, log: &CommandLog) -> Result<Self, GitError> {
        Self::open_folder(git, path, path.is_dir(), log).await
    }

    /// `open` with the folder check already made (`is_dir`), so the app can ask the disk off
    /// the UI thread and only await git here.
    pub async fn open_folder(
        git: &Path,
        path: &Path,
        is_dir: bool,
        log: &CommandLog,
    ) -> Result<Self, GitError> {
        if !is_dir {
            return Err(GitError::Other(format!(
                "{} is not a folder",
                path.display()
            )));
        }
        let probe = Runner::new(git, path, log.clone());
        // One process answers everything, each on its own line in argument order: a bare repository
        // or not, the git folder, the object format (SHA-1 or SHA-256), the work tree's top folder and
        // HEAD's short id (whose length is git's abbreviation here). git stops at the first argument
        // it can't answer, with exit 128: `--show-toplevel` in a bare repository, `--short HEAD` before
        // the first commit. The lines printed before it still stand; fewer than three is a real failure.
        let out = probe
            .run_accepting_with_input_async(
                [
                    "rev-parse",
                    "--is-bare-repository",
                    "--path-format=absolute",
                    "--git-dir",
                    "--show-object-format",
                    "--show-toplevel",
                    "--short",
                    "HEAD",
                ],
                Mode::Background,
                None,
                &[0, 128],
            )
            .await?;
        let text = String::from_utf8_lossy(&out);
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let [bare, git_dir, format_name, rest @ ..] = lines.as_slice() else {
            // Not a repository: ask again for git's own refusal (its stderr), which callers show.
            probe
                .run_async(["rev-parse", "--git-dir"], Mode::Background)
                .await?;
            return Err(GitError::Other(format!(
                "{} is not a git repository",
                path.display()
            )));
        };
        let bare = *bare == "true";
        // A format this build does not know by name: learn its id length from an id git makes
        // (the empty blob's), never a table.
        let sample = if ObjectFormat::needs_sample(format_name) {
            probe
                .run_with_input_async(["hash-object", "--stdin"], Mode::Background, Some(b""))
                .await
                .ok()
                .map(|o| String::from_utf8_lossy(&o).into_owned())
        } else {
            None
        };
        let format = ObjectFormat::from_git(format_name, sample.as_deref());
        let (root, short_head) = if bare {
            (PathBuf::from(git_dir), None)
        } else {
            let Some(top) = rest.first() else {
                return Err(GitError::Other(format!(
                    "{} is inside a git folder, not a work tree",
                    path.display()
                )));
            };
            (PathBuf::from(top), rest.get(1))
        };
        Ok(Self {
            git: Runner::new(git, &root, log.clone()),
            root,
            bare,
            format,
            abbrev: short_head
                .map(|h| h.len())
                .filter(|&n| n >= super::oid::MIN_ABBREV)
                .unwrap_or(super::oid::DEFAULT_ABBREV),
        })
    }

    pub fn name(&self) -> String {
        self.root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub async fn status(&self) -> Result<status::Status, GitError> {
        if self.bare {
            // No work tree: nothing to stage, and `git status` would fail.
            let head = self
                .git
                .run_async(
                    ["symbolic-ref", "--quiet", "--short", "HEAD"],
                    Mode::Background,
                )
                .await
                .ok()
                .map(|o| String::from_utf8_lossy(&o).trim().to_string());
            let mut st = status::Status::default();
            st.branch.head = head;
            return Ok(st);
        }
        let mut st = status::parse(&self.git.run_async(status::ARGS, Mode::Background).await?)?;
        self.without_worktrees(&mut st).await?;
        Ok(st)
    }

    pub async fn refs(&self) -> Result<Vec<refs::Ref>, GitError> {
        refs::parse(&self.git.run_async(refs::ARGS, Mode::Background).await?)
    }

    /// One page of the graph's commits. An unborn HEAD is left out (other branches still show);
    /// a repository with no commits at all gives none.
    #[cfg(test)]
    pub fn log_page(&self, skip: usize, count: usize) -> Result<Vec<log::Commit>, GitError> {
        smol::block_on(self.log_page_with(&log::Walk::default(), skip, count, &[]))
    }

    /// As `log_page`, also walking `extra` tips (stash commits). `skip` and `count` count every
    /// commit git lists, before stash bookkeeping commits are hidden by the caller.
    pub async fn log_page_with(
        &self,
        walk: &log::Walk,
        skip: usize,
        count: usize,
        extra: &[String],
    ) -> Result<Vec<log::Commit>, GitError> {
        match self
            .git
            .run_async(
                log::page_args(walk, skip, count, true, extra),
                Mode::Background,
            )
            .await
        {
            Ok(out) => log::parse(&out),
            Err(GitError::Failed { stderr, .. })
                if stderr.contains("unknown revision") || stderr.contains("bad revision") =>
            {
                let out = self
                    .git
                    .run_async(
                        log::page_args(walk, skip, count, false, extra),
                        Mode::Background,
                    )
                    .await?;
                log::parse(&out)
            }
            Err(e) => Err(e),
        }
    }

    /// How many commits the whole graph lists for `walk`, with the stashes' commits.
    pub async fn graph_total(
        &self,
        walk: &log::Walk,
        stashes: &[super::stash::Stash],
    ) -> Result<usize, GitError> {
        let tips: Vec<String> = stashes.iter().map(|s| s.id.clone()).collect();
        let out = match self
            .git
            .run_async(log::count_args(walk, true, &tips), Mode::Background)
            .await
        {
            Ok(out) => out,
            Err(GitError::Failed { stderr, .. })
                if stderr.contains("unknown revision") || stderr.contains("bad revision") =>
            {
                self.git
                    .run_async(log::count_args(walk, false, &tips), Mode::Background)
                    .await?
            }
            Err(e) => return Err(e),
        };
        Ok(String::from_utf8_lossy(&out).trim().parse().unwrap_or(0))
    }

    /// One page of the graph with each stash as a node beside the commit it was made on: the
    /// commits kept, and how many git listed (the next page's skip).
    pub async fn graph_page(
        &self,
        walk: &log::Walk,
        skip: usize,
        count: usize,
        stashes: &[super::stash::Stash],
    ) -> Result<(Vec<log::Commit>, usize), GitError> {
        let tips: Vec<String> = stashes.iter().map(|s| s.id.clone()).collect();
        let commits = self.log_page_with(walk, skip, count, &tips).await?;
        let listed = commits.len();
        let mut commits = log::hide_stash_internals(commits, stashes);
        if walk.first_parent {
            // git still prints every parent: keep the mainline one, or the other lanes never close.
            for c in &mut commits {
                c.parents.truncate(1);
            }
        }
        if !walk.keeps_lines() {
            // Limited by author or date: the parents shown would not be the real neighbours.
            for c in &mut commits {
                c.parents.clear();
            }
        }
        Ok((commits, listed))
    }

    /// `owner/repo` when `origin` points at GitHub.
    pub async fn github_repo(&self) -> Option<String> {
        let f = self.origin_forge(&Default::default()).await;
        (f.kind == crate::forge::ForgeKind::GitHub).then_some(f.repo)
    }

    /// The forge `origin` is on (plain git when there is no origin), with the per-host
    /// overrides from settings.
    pub async fn origin_forge(
        &self,
        overrides: &std::collections::BTreeMap<String, crate::forge::ForgeKind>,
    ) -> crate::forge::RemoteForge {
        origin_forge_in(&self.remote_config().await.unwrap_or_default(), overrides)
    }

    /// Every remote's forge, by remote name: a repo can use a different provider per remote.
    pub async fn remote_forges(
        &self,
        overrides: &std::collections::BTreeMap<String, crate::forge::ForgeKind>,
    ) -> Vec<(String, crate::forge::RemoteForge)> {
        remote_forges_in(&self.remote_config().await.unwrap_or_default(), overrides)
    }

    /// The files a commit changed, against its first parent.
    pub async fn commit_files(&self, id: &str) -> Result<Vec<diff::ChangedFile>, GitError> {
        diff::parse_name_status(
            &self
                .git
                .run_async(diff::commit_files_args(id), Mode::Background)
                .await?,
        )
    }

    /// The patch text for one file, with git's usual context (the app reads through
    /// [`Self::patch_with_context`]).
    #[cfg(test)]
    pub async fn patch(&self, source: &diff::PatchSource) -> Result<String, GitError> {
        self.patch_with_context(source, None, diff::Whitespace::default())
            .await
    }

    /// The patch text with `context` lines around each change (`None`: git's default), leaving
    /// out the whitespace differences `ws` names. Dropping the future kills the `git diff`, so a
    /// view that moves on to another file stops the stale read at once.
    pub async fn patch_with_context(
        &self,
        source: &diff::PatchSource,
        context: Option<u32>,
        ws: diff::Whitespace,
    ) -> Result<String, GitError> {
        if let diff::PatchSource::Blob { rev, path } = source {
            let bytes = self.blob_at(rev, path).await?;
            if bytes.contains(&0) {
                return Ok(String::new()); // Binary: nothing to show as text.
            }
            return Ok(diff::whole_file_patch(
                path,
                &String::from_utf8_lossy(&bytes),
            ));
        }
        let (args, one_ok) = source.args_with(context, ws);
        let ok: &[i32] = if one_ok { &[0, 1] } else { &[0] };
        let out = self
            .git
            .run_accepting_with_input_async(args, Mode::Background, None, ok)
            .await?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// Every file in a commit's tree (`ls-tree -r -z --name-only`), for browsing it.
    pub async fn tree_files(&self, rev: &str) -> Result<Vec<String>, GitError> {
        let out = self
            .git
            .run_async(
                [
                    "ls-tree",
                    "-r",
                    "-z",
                    "--name-only",
                    "--full-tree",
                    &format!("{rev}^{{tree}}"),
                ],
                Mode::Background,
            )
            .await?;
        Ok(diff::split_z(&out))
    }

    /// A file's bytes at a revision (`rev:path`), or the index's copy when `rev` is empty.
    pub async fn blob_at(&self, rev: &str, path: &str) -> Result<Vec<u8>, GitError> {
        self.git
            .run_async(
                ["cat-file", "blob", &format!("{rev}:{path}")],
                Mode::Background,
            )
            .await
    }

    /// Whether the object store has a commit-graph file, which makes `--topo-order` fast.
    pub async fn has_commit_graph(&self) -> bool {
        self.git_paths(&["objects/info/commit-graph", "objects/info/commit-graphs"])
            .await
            .is_ok_and(|paths| paths.iter().any(|p| p.exists()))
    }

    /// Whether the app may write git's commit-graph cache here by itself: not a bare repository,
    /// no operation (merge, rebase, ...) in progress, and its `objects/info` folder writable.
    pub async fn may_write_commit_graph(&self) -> bool {
        if self.bare || self.in_progress().await.ok().flatten().is_some() {
            return false;
        }
        let Ok(info) = self.git_path("objects/info").await else {
            return false;
        };
        let dir = if info.exists() {
            info
        } else {
            match info.parent() {
                Some(p) => p.to_path_buf(),
                None => return false,
            }
        };
        std::fs::metadata(&dir).is_ok_and(|m| !m.permissions().readonly())
    }

    /// Writes git's commit-graph cache (`git commit-graph write --reachable`), which makes the
    /// graph's `--topo-order` walk fast. It only adds files under `objects/info`; refs, HEAD,
    /// the staging area and config are untouched. At most one run per repository at a time.
    pub async fn write_commit_graph(&self) -> Result<(), GitError> {
        static RUNNING: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
        let key = self.root.clone();
        {
            let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
            if running.contains(&key) {
                return Ok(());
            }
            running.push(key.clone());
        }
        let out = self
            .git
            .run_async(["commit-graph", "write", "--reachable"], Mode::Background)
            .await
            .map(|_| ());
        RUNNING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|p| *p != key);
        out
    }

    /// The `.git`-relative path git uses for `name` (handles linked worktrees and `$GIT_DIR`).
    /// [`Repo::git_path`] for several names in one process: one absolute path per name, in order
    /// (`git rev-parse` prints one line per `--git-path`).
    pub async fn git_paths(&self, names: &[&str]) -> Result<Vec<PathBuf>, GitError> {
        let mut args = vec!["rev-parse", "--path-format=absolute"];
        for n in names {
            args.extend(["--git-path", n]);
        }
        let out = self.git.run_async(args, Mode::Background).await?;
        let paths: Vec<PathBuf> = String::from_utf8_lossy(&out)
            .lines()
            .map(|l| PathBuf::from(l.trim()))
            .collect();
        if paths.len() == names.len() {
            Ok(paths)
        } else {
            Err(GitError::Other(format!(
                "git rev-parse gave {} paths for {} names",
                paths.len(),
                names.len()
            )))
        }
    }

    pub async fn git_path(&self, name: &str) -> Result<PathBuf, GitError> {
        let out = self
            .git
            .run_async(
                ["rev-parse", "--path-format=absolute", "--git-path", name],
                Mode::Background,
            )
            .await?;
        Ok(PathBuf::from(String::from_utf8_lossy(&out).trim()))
    }
}

#[cfg(test)]
pub(crate) mod testutil {
    use std::path::Path;
    use std::process::Command;

    /// Marks a fake program written by a test as executable. The file is rewritten by a
    /// child `sh`, so this process never holds the final file open: on Linux, a parallel
    /// test's fork can otherwise keep a write handle alive and running the script fails
    /// with "Text file busy" (ETXTBSY).
    #[cfg(unix)]
    pub fn make_executable(p: &Path) {
        use std::io::Write;
        let data = std::fs::read(p).unwrap();
        std::fs::remove_file(p).unwrap();
        let mut child = Command::new("sh")
            .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
            .arg(p)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(&data).unwrap();
        assert!(child.wait().unwrap().success());
    }

    /// The object format test repositories are made with: SHA-1, or SHA-256 when
    /// `GIT_EZE_TEST_OBJECT_FORMAT=sha256` (the whole suite then runs against SHA-256 repos;
    /// `rulebook/git-integration.md`).
    pub fn test_format() -> super::ObjectFormat {
        super::ObjectFormat::from_git(
            &std::env::var("GIT_EZE_TEST_OBJECT_FORMAT").unwrap_or_default(),
            None,
        )
    }

    /// Whether the installed git can make SHA-256 repositories (2.29 and newer). Tests that need
    /// one return early with a message when it cannot.
    pub fn sha256_supported() -> bool {
        let tmp = tempfile::tempdir().unwrap();
        let ok = Command::new("git")
            .env(crate::git::runner::CEILING, crate::git::runner::ceiling())
            .current_dir(tmp.path())
            .args(["init", "-q", "--object-format=sha256", "probe"])
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .is_ok_and(|o| o.status.success());
        if !ok {
            eprintln!("skipped: the installed git cannot make SHA-256 repositories (needs 2.29+)");
        }
        ok
    }

    /// Runs git in a throwaway repo with a fixed identity, panicking on failure. `git init`
    /// (and `clone` of nothing else) takes the suite's object format from [`test_format`].
    pub fn git(dir: &Path, args: &[&str]) -> String {
        let format = format!("--object-format={}", test_format().name());
        let mut args: Vec<&str> = args.to_vec();
        if args.first() == Some(&"init") && !args.iter().any(|a| a.starts_with("--object-format")) {
            args.insert(1, &format);
        }
        let args = &args[..];
        let out = Command::new("git")
            .env(crate::git::runner::CEILING, crate::git::runner::ceiling())
            .current_dir(dir)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=t@example.com",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .expect("git runs");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    pub fn init(dir: &Path) {
        git(dir, &["init", "-q", "-b", "main"]);
    }

    /// A SHA-256 repository whatever the suite's format.
    pub fn init_sha256(dir: &Path) {
        git(dir, &["init", "-q", "--object-format=sha256", "-b", "main"]);
    }

    /// A `Repo` for the app's own write operations, fenced from the user's git config: a fixed
    /// identity, no system or global config (so no signing, hooks path or autocrlf of theirs).
    pub fn user_repo(dir: &Path) -> super::Repo {
        let mut repo = smol::block_on(super::Repo::open(
            Path::new("git"),
            dir,
            &super::CommandLog::default(),
        ))
        .unwrap();
        let empty = dir.parent().unwrap_or(dir).join("empty-gitconfig");
        std::fs::write(&empty, "").unwrap();
        for (k, v) in [
            ("GIT_CONFIG_NOSYSTEM", "1".to_string()),
            ("GIT_CONFIG_GLOBAL", empty.to_string_lossy().into_owned()),
            ("GIT_AUTHOR_NAME", "Test".into()),
            ("GIT_AUTHOR_EMAIL", "t@example.com".into()),
            ("GIT_COMMITTER_NAME", "Test".into()),
            ("GIT_COMMITTER_EMAIL", "t@example.com".into()),
        ] {
            repo.git.env.push((k.into(), v.into()));
        }
        repo
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::{git, init};
    use super::*;
    use crate::git::Wait;

    #[test]
    fn writing_the_commit_graph_only_adds_files_under_objects_info() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        for i in 0..3 {
            std::fs::write(dir.join("f.txt"), format!("{i}\n")).unwrap();
            git(dir, &["add", "f.txt"]);
            git(dir, &["commit", "-q", "-m", &format!("c{i}")]);
        }
        let repo = Repo::open(Path::new("git"), dir, &CommandLog::default())
            .wait()
            .unwrap();
        assert!(!repo.has_commit_graph().wait());
        assert!(repo.may_write_commit_graph().wait());
        let git_dir = dir.join(".git");
        let snapshot = |root: &Path| {
            let mut out = Vec::new();
            let mut stack = vec![root.to_path_buf()];
            while let Some(d) = stack.pop() {
                for e in std::fs::read_dir(&d).unwrap().flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else {
                        let bytes = std::fs::read(&p).unwrap_or_default();
                        out.push((p.strip_prefix(root).unwrap().to_path_buf(), bytes));
                    }
                }
            }
            out.sort();
            out
        };
        let info = Path::new("objects").join("info");
        let outside = |v: Vec<(PathBuf, Vec<u8>)>| -> Vec<(PathBuf, Vec<u8>)> {
            v.into_iter()
                .filter(|(p, _)| !p.starts_with(&info))
                .collect()
        };
        let before = outside(snapshot(&git_dir));
        repo.write_commit_graph().wait().unwrap();
        assert!(repo.has_commit_graph().wait());
        assert_eq!(
            before,
            outside(snapshot(&git_dir)),
            "nothing else in .git changed"
        );
        // Never during a merge or rebase.
        std::fs::write(
            git_dir.join("MERGE_HEAD"),
            repo.git_path("HEAD").wait().is_ok().to_string(),
        )
        .unwrap();
        assert!(!repo.may_write_commit_graph().wait());
    }

    #[test]
    fn reads_a_real_throwaway_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let log = CommandLog::default();
        let repo = Repo::open(Path::new("git"), dir, &log).wait().unwrap();
        assert!(
            repo.log_page(0, 10).unwrap().is_empty(),
            "unborn repo has no commits"
        );

        std::fs::write(dir.join("a b.txt"), "one\n").unwrap();
        git(dir, &["add", "--", "a b.txt"]);
        git(dir, &["commit", "-q", "-m", "first"]);
        git(dir, &["switch", "-q", "-c", "side"]);
        std::fs::write(dir.join("side.txt"), "s\n").unwrap();
        git(dir, &["add", "side.txt"]);
        git(dir, &["commit", "-q", "-m", "side work"]);
        git(dir, &["switch", "-q", "main"]);
        std::fs::write(dir.join("a b.txt"), "two\n").unwrap();
        git(dir, &["commit", "-q", "-am", "second"]);
        git(dir, &["merge", "-q", "--no-ff", "-m", "merge side", "side"]);
        git(dir, &["tag", "-a", "v1", "-m", "v1"]);
        std::fs::write(dir.join("new.txt"), "n\n").unwrap();

        let commits = repo.log_page(0, 100).unwrap();
        assert_eq!(commits.len(), 4);
        assert_eq!(commits[0].subject, "merge side");
        assert_eq!(commits[0].parents.len(), 2);

        let refs = repo.refs().wait().unwrap();
        let tag = refs.iter().find(|r| r.name == "v1").unwrap();
        assert_eq!(tag.target, commits[0].id);
        assert!(refs.iter().any(|r| r.name == "main" && r.is_head));

        let st = repo.status().wait().unwrap();
        assert_eq!(st.branch.head.as_deref(), Some("main"));
        assert_eq!(st.files.len(), 1);
        assert_eq!(st.files[0].path, "new.txt");

        assert!(
            repo.git_path("MERGE_HEAD")
                .wait()
                .unwrap()
                .ends_with("MERGE_HEAD")
        );
        let log_len = repo.git.log.snapshot().len();
        let both = repo.git_paths(&["MERGE_HEAD", "hooks"]).wait().unwrap();
        assert_eq!(
            both,
            [
                repo.git_path("MERGE_HEAD").wait().unwrap(),
                repo.git_path("hooks").wait().unwrap()
            ]
        );
        assert_eq!(
            repo.git.log.snapshot().len(),
            log_len + 3,
            "one call for both, then two"
        );
        assert!(!repo.has_commit_graph().wait());
        git(dir, &["commit-graph", "write", "--reachable"]);
        assert!(repo.has_commit_graph().wait());
        assert!(log.len() >= 5, "every call is logged");
    }

    #[test]
    fn lists_commit_files_and_builds_every_kind_of_patch() {
        use super::diff::PatchSource;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = Repo::open(Path::new("git"), dir, &CommandLog::default())
            .wait()
            .unwrap();
        std::fs::write(dir.join("keep.txt"), "a\nb\nc\nd\ne\n").unwrap();
        std::fs::write(dir.join("old name.txt"), "same content here\n".repeat(5)).unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "root"]);
        let root = repo.log_page(0, 1).unwrap()[0].id.clone();
        let files = repo.commit_files(&root).wait().unwrap();
        assert_eq!(
            files.len(),
            2,
            "a root commit lists its files against the empty tree"
        );

        git(dir, &["mv", "old name.txt", "new name.txt"]);
        std::fs::write(dir.join("keep.txt"), "a\nB\nc\nd\ne\n").unwrap();
        git(dir, &["commit", "-q", "-am", "second"]);
        let second = repo.log_page(0, 1).unwrap()[0].id.clone();
        let files = repo.commit_files(&second).wait().unwrap();
        let renamed = files.iter().find(|f| f.status == 'R').unwrap();
        assert_eq!(renamed.old_path.as_deref(), Some("old name.txt"));
        let keep = files.iter().find(|f| f.path == "keep.txt").unwrap().clone();
        let patch = repo
            .patch(&PatchSource::Commit {
                id: second,
                file: keep,
            })
            .wait()
            .unwrap();
        assert!(patch.contains("-b\n+B"), "{patch}");

        std::fs::write(dir.join("keep.txt"), "a\nB\nc\nd\nE\n").unwrap();
        let p = repo
            .patch(&PatchSource::Unstaged {
                path: "keep.txt".into(),
            })
            .wait()
            .unwrap();
        assert!(p.contains("+E"));
        git(dir, &["add", "keep.txt"]);
        let p = repo
            .patch(&PatchSource::Staged {
                path: "keep.txt".into(),
            })
            .wait()
            .unwrap();
        assert!(p.contains("+E"));
        std::fs::write(dir.join("fresh file.txt"), "hello\n").unwrap();
        let p = repo
            .patch(&PatchSource::Untracked {
                path: "fresh file.txt".into(),
            })
            .wait()
            .unwrap();
        assert!(p.contains("+hello"), "{p}");
    }

    /// A test whose repository is gone gets an error, never the repository around the
    /// temporary folder.
    #[test]
    fn a_vanished_test_repository_never_leads_to_a_real_one() {
        let tmp = tempfile::tempdir().unwrap();
        testutil::init(tmp.path());
        std::fs::remove_dir_all(tmp.path().join(".git")).unwrap();
        let args = ["rev-parse", "--show-toplevel"];
        let git = Runner::new("git", tmp.path(), CommandLog::default());
        assert!(git.run(args, Mode::User).is_err());
        assert!(std::panic::catch_unwind(|| testutil::git(tmp.path(), &args)).is_err());
    }

    #[test]
    fn opening_a_non_repo_fails_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let log = CommandLog::default();
        let probe = Runner::new("git", tmp.path(), log);
        let err = probe
            .run(["rev-parse", "--show-toplevel"], Mode::Background)
            .unwrap_err();
        assert!(matches!(err, GitError::Failed { .. }));
    }

    #[test]
    fn opens_a_bare_repository_read_only() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir(&src).unwrap();
        init(&src);
        std::fs::write(src.join("a"), "a\n").unwrap();
        git(&src, &["add", "a"]);
        git(&src, &["commit", "-q", "-m", "one"]);
        git(tmp.path(), &["clone", "-q", "--bare", "src", "b.git"]);
        let repo = Repo::open(
            Path::new("git"),
            &tmp.path().join("b.git"),
            &CommandLog::default(),
        )
        .wait()
        .unwrap();
        assert!(repo.bare);
        assert!(repo.root.ends_with("b.git"));
        let st = repo.status().wait().unwrap();
        assert_eq!(st.branch.head.as_deref(), Some("main"));
        assert!(st.files.is_empty());
        assert_eq!(repo.log_page(0, 10).unwrap().len(), 1);
        let normal = Repo::open(Path::new("git"), &src, &CommandLog::default())
            .wait()
            .unwrap();
        assert!(!normal.bare);
    }

    #[test]
    fn opening_takes_one_git_call_in_every_kind_of_repository() {
        let tmp = tempfile::tempdir().unwrap();
        let full = tmp.path().join("full");
        std::fs::create_dir(&full).unwrap();
        init(&full);
        git(&full, &["commit", "-q", "--allow-empty", "-m", "one"]);
        std::fs::create_dir(full.join("sub")).unwrap();
        let empty = tmp.path().join("empty");
        std::fs::create_dir(&empty).unwrap();
        init(&empty);
        git(tmp.path(), &["init", "-q", "--bare", "b.git"]);
        let short = git(&full, &["rev-parse", "--short", "HEAD"]).trim().len();
        for (path, bare, root, abbrev) in [
            (full.join("sub"), false, full.clone(), short),
            (
                empty.clone(),
                false,
                empty.clone(),
                super::super::oid::DEFAULT_ABBREV,
            ),
            (
                tmp.path().join("b.git"),
                true,
                tmp.path().join("b.git"),
                super::super::oid::DEFAULT_ABBREV,
            ),
        ] {
            let log = CommandLog::default();
            let repo = Repo::open(Path::new("git"), &path, &log).wait().unwrap();
            assert_eq!(repo.bare, bare, "{}", path.display());
            assert_eq!(
                repo.root.canonicalize().unwrap(),
                root.canonicalize().unwrap()
            );
            assert_eq!(repo.abbrev, abbrev, "{}", path.display());
            assert_eq!(log.len(), 1, "one rev-parse for {}", path.display());
        }
    }

    #[test]
    fn awaited_reads_agree_with_git() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        git(dir, &["add", "a.txt"]);
        git(dir, &["commit", "-q", "-m", "one"]);
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        let log = CommandLog::default();
        let repo = Repo::open(Path::new("git"), dir, &log).wait().unwrap();
        let source = diff::PatchSource::Unstaged {
            path: "a.txt".into(),
        };
        let ws = diff::Whitespace::default();
        let id = git(dir, &["rev-parse", "HEAD"]).trim().to_string();
        smol::block_on(async {
            let patch = repo.patch_with_context(&source, None, ws).await.unwrap();
            assert!(patch.contains("-one\n+two\n"), "{patch}");
            let files = repo.commit_files(&id).await.unwrap();
            assert_eq!(files.len(), 1);
            assert_eq!((files[0].status, files[0].path.as_str()), ('A', "a.txt"));
        });
    }

    #[test]
    fn opening_a_missing_folder_fails_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let tmp = tmp.path().join("does-not-exist");
        let err = Repo::open(Path::new("git"), &tmp, &CommandLog::default())
            .wait()
            .err()
            .unwrap();
        assert!(matches!(err, GitError::Other(_)), "{err}");
    }
}

/// The forge `origin` is on, from a [`RemoteConfig`] already read (plain git when there is no
/// origin). The URL is the one git uses, `insteadOf` rewrites applied.
pub fn origin_forge_in(
    config: &super::branch_ops::RemoteConfig,
    overrides: &std::collections::BTreeMap<String, crate::forge::ForgeKind>,
) -> crate::forge::RemoteForge {
    config
        .url("origin")
        .map(|u| crate::forge::detect(&u, overrides))
        .unwrap_or_else(crate::forge::RemoteForge::default_plain)
}

/// Every remote's forge, by remote name, from a [`RemoteConfig`] already read.
pub fn remote_forges_in(
    config: &super::branch_ops::RemoteConfig,
    overrides: &std::collections::BTreeMap<String, crate::forge::ForgeKind>,
) -> Vec<(String, crate::forge::RemoteForge)> {
    config
        .urls
        .iter()
        .map(|(name, url)| {
            (
                name.clone(),
                crate::forge::detect(&config.rewrite(url), overrides),
            )
        })
        .collect()
}
