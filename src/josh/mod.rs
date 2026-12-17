//! Folder views through the separate `josh` program (D5, D10): a folder (or several) of a
//! repository shown as a repository of its own, with its full history, committed in and written
//! back. Nothing of josh is compiled in; without the program the app works the same and the
//! folder-view items are greyed out with "Install josh".
//!
//! How a view is laid out (D13, `rulebook/git-integration.md`): josh's CLI works on a clone, so
//! each view lives in an app-managed folder, `<data>/josh-views/<repo key>/<view key>/`, holding
//!
//! - `staging.git`: a bare copy of the user's repository made by the user's `git clone --bare
//!   --shared` (it borrows the user's objects, so it costs almost no disk) and refreshed by `git
//!   fetch` run inside it. josh reads and writes only this copy.
//! - `work`: josh's filtered clone of `staging.git`, opened in a tab like any repository.
//! - `view.txt`: which repository, branch and folders ([`render_meta`] / [`parse_meta`]).
//!
//! The user's repository is only read, except when its own `git` fetches a written-back branch
//! from `staging.git` (a fast-forward, refused otherwise). Every call goes through `Runner`, so
//! it is in the `CommandLog`; josh's output is human text and is never parsed: results are read
//! back through git's machine formats.

pub mod args;

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::git::repo::Repo;
use crate::git::{CommandLog, GitError, Mode, Runner};

pub use args::FilterError;

const META: &str = "view.txt";
const META_HEADER: &str = "git-eze-josh-view 1";

/// The program's file name on this OS.
pub fn exe_name() -> &'static str {
    if cfg!(windows) { "josh.exe" } else { "josh" }
}

/// Where the app installs programs it manages (`<data>/tools`); phase 13c's installer puts josh
/// here.
pub fn tools_dir() -> Option<PathBuf> {
    crate::app::settings::data_dir().map(|d| d.join("tools"))
}

/// Where folder views live (`<data>/josh-views`).
pub fn views_root() -> Option<PathBuf> {
    crate::app::settings::data_dir().map(|d| d.join("josh-views"))
}

/// The josh to use: the app-installed copy in `tools` first, then the first on `path` (the
/// `PATH` variable's value). `None` means folder views are unavailable.
pub fn locate_in(tools: Option<&Path>, path: Option<&OsStr>) -> Option<PathBuf> {
    let name = exe_name();
    tools
        .map(|t| t.join(name))
        .into_iter()
        .chain(
            path.into_iter()
                .flat_map(std::env::split_paths)
                .map(|d| d.join(name)),
        )
        .find(|p| p.is_file())
}

/// [`locate_in`] with the app's tools folder and this process's `PATH`. File checks only: cheap,
/// but call it off the UI thread with the other refresh reads.
pub fn locate() -> Option<PathBuf> {
    locate_in(tools_dir().as_deref(), std::env::var_os("PATH").as_deref())
}

/// "Install josh" (phase 13c): the latest josh-project/josh release for this computer,
/// downloaded through the user's `gh`, checked against its SHA-256 and put in [`tools_dir`].
/// The UI asks first.
pub async fn request_install(
    gh: &Path,
    log: &CommandLog,
) -> Result<PathBuf, crate::updates::UpdateError> {
    use crate::updates::{self, UpdateError, release};
    let tools = tools_dir().ok_or_else(|| UpdateError::Failed("no data folder".into()))?;
    let data = crate::app::settings::data_dir();
    let acct = updates::account_dir(gh, log, data.as_deref()).await;
    let runner = updates::gh_runner_in(gh, &std::env::temp_dir(), log, acct.as_deref());
    let rel = updates::latest_release(&runner, release::JOSH_REPO)
        .await?
        .ok_or(UpdateError::NoRelease)?;
    updates::install_josh(
        &runner,
        &rel,
        release::Platform::current(),
        &tools,
        &updates::tar_program(),
    )
    .await
}

/// A short stable key (first 16 hex digits of SHA-256): folder names that are the same on every
/// run and OS for the same text.
fn short_key(text: &str) -> String {
    let d = Sha256::digest(text.as_bytes());
    d.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The folder holding every view of the repository at `source`.
pub fn repo_dir(views_root: &Path, source: &Path) -> PathBuf {
    views_root.join(short_key(&crate::app::hub::key(source)))
}

/// The folder of one view: a readable name (folders joined by `+`) and a key.
pub fn view_dir(views_root: &Path, source: &Path, branch: &str, folders: &[String]) -> PathBuf {
    let name: String = folders
        .join("+")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '+' {
                c
            } else {
                '-'
            }
        })
        .take(40)
        .collect();
    let key = short_key(&format!("{branch}\n{}", folders.join("\n")));
    repo_dir(views_root, source).join(format!("{name}-{key}"))
}

/// One folder view: which repository, branch and folders it shows, and where it lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub source: PathBuf,
    pub branch: String,
    pub folders: Vec<String>,
    pub dir: PathBuf,
}

impl View {
    pub fn new(
        views_root: &Path,
        source: &Path,
        branch: &str,
        folders: &[String],
    ) -> Result<Self, FilterError> {
        let mut list: Vec<String> = Vec::new();
        for f in folders {
            let n = args::normalize_folder(f)?;
            if !list.contains(&n) {
                list.push(n);
            }
        }
        args::filter(&list)?;
        Ok(Self {
            dir: view_dir(views_root, source, branch, &list),
            source: source.to_path_buf(),
            branch: branch.to_string(),
            folders: list,
        })
    }

    pub fn staging(&self) -> PathBuf {
        self.dir.join("staging.git")
    }

    /// The filtered clone, opened in a tab.
    pub fn work(&self) -> PathBuf {
        self.dir.join("work")
    }

    pub fn filter(&self) -> String {
        args::filter(&self.folders).unwrap_or_default()
    }

    /// The folders as shown to the user: `frontend + backend/api`.
    pub fn label(&self) -> String {
        self.folders.join(" + ")
    }
}

/// `view.txt`: a header line, then tab-separated `source`, `branch` and one `folder` per line.
pub fn render_meta(v: &View) -> String {
    let mut s = format!(
        "{META_HEADER}\nsource\t{}\nbranch\t{}\n",
        v.source.display(),
        v.branch
    );
    for f in &v.folders {
        s.push_str(&format!("folder\t{f}\n"));
    }
    s
}

pub fn parse_meta(text: &str, dir: &Path) -> Option<View> {
    let mut lines = text.lines();
    if lines.next()?.trim() != META_HEADER {
        return None;
    }
    let (mut source, mut branch, mut folders) = (None, None, Vec::new());
    for line in lines {
        match line.split_once('\t') {
            Some(("source", v)) => source = Some(PathBuf::from(v)),
            Some(("branch", v)) => branch = Some(v.to_string()),
            Some(("folder", v)) => folders.push(v.to_string()),
            _ => {}
        }
    }
    (!folders.is_empty()).then_some(View {
        source: source?,
        branch: branch?,
        folders,
        dir: dir.to_path_buf(),
    })
}

/// The view whose filtered clone is `work` (a tab's root), if it is one.
pub fn view_of(work: &Path) -> Option<View> {
    if work.file_name()? != "work" {
        return None;
    }
    let dir = work.parent()?;
    parse_meta(&std::fs::read_to_string(dir.join(META)).ok()?, dir)
}

/// Every view made of the repository at `source`.
pub fn list_views(views_root: &Path, source: &Path) -> Vec<View> {
    let Ok(entries) = std::fs::read_dir(repo_dir(views_root, source)) else {
        return Vec::new();
    };
    let mut views: Vec<View> = entries
        .flatten()
        .filter_map(|e| {
            let dir = e.path();
            parse_meta(&std::fs::read_to_string(dir.join(META)).ok()?, &dir)
        })
        .collect();
    views.sort_by_key(View::label);
    views
}

/// Reads `git for-each-ref --format=%(refname)%00 refs/josh/`, keeping only `refs/josh/` names.
pub fn parse_refs(out: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(out)
        .split('\0')
        .map(str::trim)
        .filter(|r| r.starts_with("refs/josh/"))
        .map(str::to_string)
        .collect()
}

/// Reads `git rev-list --left-right --count A...B` into `(ahead, behind)`.
pub fn parse_counts(out: &[u8]) -> Option<(u32, u32)> {
    let text = String::from_utf8_lossy(out);
    let mut it = text.split_whitespace();
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

/// How a view stands against its repository after an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sync {
    /// Same history; `ahead` commits made in the view wait to be written back.
    Current { ahead: u32 },
    /// The repository moved on and the view was fast-forwarded.
    Updated,
    /// Both sides have new commits: rebase the view onto `origin/<branch>` first.
    Diverged { ahead: u32, behind: u32 },
}

/// What a write back did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteBack {
    Nothing,
    Written { commits: u32 },
}

/// The user's `josh` program. Every call is a user action (`Mode::User`) run in an app folder.
#[derive(Clone)]
pub struct Josh {
    pub program: PathBuf,
    pub log: CommandLog,
}

impl Josh {
    pub fn new(program: impl Into<PathBuf>, log: CommandLog) -> Self {
        Self {
            program: program.into(),
            log,
        }
    }

    fn runner(&self, dir: &Path, git: &Runner) -> Runner {
        let mut r = Runner::new(&self.program, dir, self.log.clone());
        // josh runs the user's git: the same git, fences (tests) and no prompts.
        r.env = git.env.clone();
        if let Some(bin) = git.program.parent().filter(|p| !p.as_os_str().is_empty()) {
            let mut path = OsString::from(bin);
            if let Some(old) = std::env::var_os("PATH") {
                path.push(if cfg!(windows) { ";" } else { ":" });
                path.push(old);
            }
            r.env.push(("PATH".into(), path));
        }
        r.env.push(("NO_COLOR".into(), "1".into()));
        r.env.push(("GIT_TERMINAL_PROMPT".into(), "0".into()));
        r
    }

    async fn run_josh(
        &self,
        dir: &Path,
        git: &Runner,
        args: Vec<OsString>,
    ) -> Result<Vec<u8>, GitError> {
        self.runner(dir, git).run_async(args, Mode::User).await
    }

    /// `josh --version`, as `26.12.04`.
    pub async fn version(&self) -> Result<String, GitError> {
        let r = Runner::new(&self.program, std::env::temp_dir(), self.log.clone());
        let out = r.run_async(args::version(), Mode::Background).await?;
        let text = String::from_utf8_lossy(&out);
        args::parse_version(&text).ok_or_else(|| {
            GitError::Other(format!("could not read the josh version from {text:?}"))
        })
    }

    /// Makes (or updates) the view of `folders` at `branch` of `repo`, under `views_root`.
    pub async fn open_view(
        &self,
        repo: &Repo,
        views_root: &Path,
        branch: &str,
        folders: &[String],
    ) -> Result<(View, Sync), GitError> {
        let view = View::new(views_root, &repo.root, branch, folders)
            .map_err(|e| GitError::Other(format!("{e:?}")))?;
        std::fs::create_dir_all(&view.dir).map_err(|e| GitError::Other(e.to_string()))?;
        std::fs::write(view.dir.join(META), render_meta(&view))
            .map_err(|e| GitError::Other(e.to_string()))?;
        self.refresh_staging(repo, &view).await?;
        if !view.work().join(".git").exists() {
            let _ = std::fs::remove_dir_all(view.work());
            self.run_josh(
                &view.dir,
                &repo.git,
                args::clone(&view.staging(), &view.filter(), branch, &view.work()),
            )
            .await?;
            return Ok((view, Sync::Current { ahead: 0 }));
        }
        let sync = self.update(repo, &view).await?;
        Ok((view, sync))
    }

    /// The staging copy: made by the user's git as a bare clone borrowing the repository's objects
    /// (`--shared`), then kept level with every branch by a fetch run inside it.
    async fn refresh_staging(&self, repo: &Repo, view: &View) -> Result<(), GitError> {
        let staging = view.staging();
        if !staging.exists() {
            let mut g = repo.git.clone();
            g.dir = view.dir.clone();
            let mut a: Vec<OsString> = ["clone", "--bare", "--shared", "--no-tags", "-q", "--"]
                .map(OsString::from)
                .to_vec();
            a.push(repo.root.clone().into());
            a.push(staging.clone().into());
            g.run_async(a, Mode::User).await?;
            return Ok(());
        }
        let mut g = repo.git.clone();
        g.dir = staging;
        let mut a: Vec<OsString> = vec!["fetch".into(), "-q".into(), "--prune".into()];
        a.push(repo.root.clone().into());
        a.push("+refs/heads/*:refs/heads/*".into());
        g.run_async(a, Mode::User).await.map(|_| ())
    }

    /// Refreshes the view from the repository: staging fetched, josh fetch, then a fast-forward of
    /// the view's branch when it has nothing of its own.
    pub async fn update(&self, repo: &Repo, view: &View) -> Result<Sync, GitError> {
        self.refresh_staging(repo, view).await?;
        let work = view.work();
        self.run_josh(&work, &repo.git, args::fetch(&view.branch))
            .await?;
        let (ahead, behind) = self.counts(repo, view).await?;
        match (ahead, behind) {
            (_, 0) => Ok(Sync::Current { ahead }),
            (0, _) => {
                let mut g = repo.git.clone();
                g.dir = work;
                g.run_async(
                    [
                        "merge",
                        "--ff-only",
                        "-q",
                        &format!("refs/remotes/origin/{}", view.branch),
                    ],
                    Mode::User,
                )
                .await?;
                Ok(Sync::Updated)
            }
            (ahead, behind) => Ok(Sync::Diverged { ahead, behind }),
        }
    }

    async fn counts(&self, repo: &Repo, view: &View) -> Result<(u32, u32), GitError> {
        let mut g = repo.git.clone();
        g.dir = view.work();
        let out = g
            .run_async(
                [
                    "rev-list",
                    "--left-right",
                    "--count",
                    &format!("HEAD...refs/remotes/origin/{}", view.branch),
                    "--",
                ],
                Mode::Background,
            )
            .await?;
        parse_counts(&out).ok_or_else(|| GitError::Parse {
            what: "rev-list --count",
            detail: String::from_utf8_lossy(&out).into_owned(),
        })
    }

    /// Writes the view's new commits back to its branch in `repo`: josh pushes them, unfiltered,
    /// into the staging copy; then the user's git fetches that branch into the repository as a
    /// fast-forward (`merge --ff-only` when it is checked out). Refuses when the repository's
    /// folder moved on since the view was updated.
    pub async fn write_back(&self, repo: &Repo, view: &View) -> Result<WriteBack, GitError> {
        match self.update(repo, view).await? {
            Sync::Current { ahead: 0 } | Sync::Updated => return Ok(WriteBack::Nothing),
            Sync::Diverged { .. } => {
                return Err(GitError::Other(format!(
                    "the folder changed in the repository: rebase the view onto origin/{} first",
                    view.branch
                )));
            }
            Sync::Current { .. } => {}
        }
        let (ahead, _) = self.counts(repo, view).await?;
        self.run_josh(&view.work(), &repo.git, args::push(&view.branch))
            .await?;
        let staging: OsString = view.staging().into();
        let src = format!("refs/heads/{}", view.branch);
        let current = repo
            .git
            .run_accepting_with_input_async(
                ["symbolic-ref", "--quiet", "HEAD"],
                Mode::Background,
                None,
                &[0, 1],
            )
            .await?;
        if String::from_utf8_lossy(&current).trim() == src {
            repo.git
                .run_async(
                    [OsString::from("fetch"), "-q".into(), staging, src.into()],
                    Mode::User,
                )
                .await?;
            repo.git
                .run_async(["merge", "--ff-only", "-q", "FETCH_HEAD"], Mode::User)
                .await?;
        } else {
            repo.git
                .run_async(
                    [
                        OsString::from("fetch"),
                        "-q".into(),
                        staging,
                        format!("{src}:{src}").into(),
                    ],
                    Mode::User,
                )
                .await?;
        }
        Ok(WriteBack::Written { commits: ahead })
    }

    /// Makes `dest` a new repository holding only the folders' history (the view's branch), by
    /// the user's git cloning the view; it keeps no remote and no josh refs.
    pub async fn split(
        &self,
        repo: &Repo,
        views_root: &Path,
        branch: &str,
        folders: &[String],
        dest: &Path,
    ) -> Result<View, GitError> {
        if dest.exists()
            && std::fs::read_dir(dest)
                .map(|mut d| d.next().is_some())
                .unwrap_or(true)
        {
            return Err(GitError::Other(format!("{} is not empty", dest.display())));
        }
        let (view, _) = self.open_view(repo, views_root, branch, folders).await?;
        let g = Runner {
            dir: view.dir.clone(),
            ..repo.git.clone()
        };
        let mut a: Vec<OsString> = [
            "clone",
            "-q",
            "--no-local",
            "--single-branch",
            "-b",
            branch,
            "--",
        ]
        .map(OsString::from)
        .to_vec();
        a.push(view.work().into());
        a.push(dest.into());
        g.run_async(a, Mode::User).await?;
        let d = Runner {
            dir: dest.to_path_buf(),
            ..repo.git.clone()
        };
        d.run_async(["remote", "remove", "origin"], Mode::User)
            .await?;
        Ok(view)
    }
}

/// The `refs/josh/` refs in the repository (left by josh run inside it at any time).
pub async fn josh_refs(repo: &Repo) -> Result<Vec<String>, GitError> {
    let out = repo
        .git
        .run_async(
            ["for-each-ref", "--format=%(refname)%00", "refs/josh/"],
            Mode::Background,
        )
        .await?;
    Ok(parse_refs(&out))
}

/// "Clear josh data": deletes every `refs/josh/` ref through the user's git (one `update-ref
/// --stdin`) and removes the app's views of this repository (with any commits not written back).
/// Returns how many refs were deleted.
pub async fn clear(repo: &Repo, views_root: Option<&Path>) -> Result<usize, GitError> {
    let refs = josh_refs(repo).await?;
    if !refs.is_empty() {
        let input: String = refs.iter().map(|r| format!("delete {r}\n")).collect();
        repo.git
            .run_with_input_async(
                ["update-ref", "--stdin"],
                Mode::User,
                Some(input.as_bytes()),
            )
            .await?;
    }
    if let Some(root) = views_root {
        let dir = repo_dir(root, &repo.root);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| GitError::Other(e.to_string()))?;
        }
    }
    Ok(refs.len())
}

#[cfg(test)]
pub(crate) mod fake {
    //! A stand-in `josh`: records each call's arguments and answers `josh <global> <sub> ...` with
    //! `<sub>.out`, or fails with `<sub>.err` on stderr. It never touches a repository.

    use std::path::PathBuf;

    pub struct FakeJosh {
        pub dir: tempfile::TempDir,
        pub program: PathBuf,
    }

    impl FakeJosh {
        pub fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            #[cfg(windows)]
            let program = {
                let p = dir.path().join("josh.cmd");
                // %1 is --no-distributed-cache (or --version); %2 the subcommand.
                std::fs::write(
                    &p,
                    "@echo off\r\n\
                     >>\"%~dp0args.txt\" echo %*\r\n\
                     if \"%1\"==\"--version\" (\r\n\
                       echo josh r26.12.04\r\n\
                       exit /b 0\r\n\
                     )\r\n\
                     if exist \"%~dp0%2.err\" (\r\n\
                       type \"%~dp0%2.err\" 1>&2\r\n\
                       exit /b 1\r\n\
                     )\r\n\
                     if exist \"%~dp0%2.out\" type \"%~dp0%2.out\"\r\n\
                     exit /b 0\r\n",
                )
                .unwrap();
                p
            };
            #[cfg(unix)]
            let program = {
                let p = dir.path().join("josh");
                std::fs::write(
                    &p,
                    "#!/bin/sh\n\
                     d=$(dirname \"$0\")\n\
                     echo \"$*\" >> \"$d/args.txt\"\n\
                     if [ \"$1\" = --version ]; then echo 'josh r26.12.04'; exit 0; fi\n\
                     if [ -f \"$d/$2.err\" ]; then cat \"$d/$2.err\" >&2; exit 1; fi\n\
                     if [ -f \"$d/$2.out\" ]; then cat \"$d/$2.out\"; fi\n\
                     exit 0\n",
                )
                .unwrap();
                crate::git::repo::testutil::make_executable(&p);
                p
            };
            Self { dir, program }
        }

        pub fn fail(&self, sub: &str, stderr: &str) {
            std::fs::write(self.dir.path().join(format!("{sub}.err")), stderr).unwrap();
        }

        pub fn calls(&self) -> Vec<String> {
            std::fs::read_to_string(self.dir.path().join("args.txt"))
                .unwrap_or_default()
                .lines()
                .map(|l| l.trim().to_string())
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeJosh;
    use super::*;
    use crate::git::Wait as _;
    use crate::git::repo::testutil::{git, init, user_repo};

    /// A josh binary for the real round-trip test (`GIT_EZE_TEST_JOSH=<path to josh>`).
    const TEST_ENV: &str = "GIT_EZE_TEST_JOSH";

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    /// A repository with `frontend/` and `backend/`, two commits.
    fn monorepo(dir: &Path) -> Repo {
        init(dir);
        git(dir, &["config", "core.autocrlf", "false"]);
        std::fs::create_dir_all(dir.join("frontend")).unwrap();
        std::fs::create_dir_all(dir.join("backend")).unwrap();
        std::fs::write(dir.join("frontend/app.txt"), "one\n").unwrap();
        std::fs::write(dir.join("backend/api.txt"), "one\n").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "init"]);
        std::fs::write(dir.join("frontend/app.txt"), "one\ntwo\n").unwrap();
        git(dir, &["commit", "-q", "-am", "front two"]);
        user_repo(dir)
    }

    #[test]
    fn locate_prefers_the_app_copy_then_path() {
        let t = tempfile::tempdir().unwrap();
        let (tools, on_path) = (t.path().join("tools"), t.path().join("bin"));
        std::fs::create_dir_all(&tools).unwrap();
        std::fs::create_dir_all(&on_path).unwrap();
        let path = std::env::join_paths([t.path().join("nothing"), on_path.clone()]).unwrap();
        assert_eq!(locate_in(Some(&tools), Some(&path)), None);
        std::fs::write(on_path.join(exe_name()), "").unwrap();
        assert_eq!(
            locate_in(Some(&tools), Some(&path)),
            Some(on_path.join(exe_name()))
        );
        std::fs::write(tools.join(exe_name()), "").unwrap();
        assert_eq!(
            locate_in(Some(&tools), Some(&path)),
            Some(tools.join(exe_name()))
        );
        assert_eq!(locate_in(None, None), None);
    }

    #[test]
    fn view_folders_and_metadata_round_trip() {
        let root = Path::new("/data/josh-views");
        let a = View::new(
            root,
            Path::new("/r/mono"),
            "main",
            &v(&["frontend/", "backend"]),
        )
        .unwrap();
        assert_eq!(a.folders, v(&["frontend", "backend"]));
        assert_eq!(a.filter(), ":[::frontend/,::backend/]");
        assert_eq!(a.label(), "frontend + backend");
        let name = a.dir.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("frontend+backend-"), "{name}");
        // Stable: the same view lands in the same folder; another branch does not.
        assert_eq!(
            a,
            View::new(
                root,
                Path::new("/r/mono"),
                "main",
                &v(&["frontend", "backend"])
            )
            .unwrap()
        );
        assert_ne!(
            a.dir,
            View::new(
                root,
                Path::new("/r/mono"),
                "dev",
                &v(&["frontend", "backend"])
            )
            .unwrap()
            .dir
        );
        assert_eq!(
            a.dir.parent(),
            Some(repo_dir(root, Path::new("/r/mono")).as_path())
        );
        let text = render_meta(&a);
        assert_eq!(parse_meta(&text, &a.dir), Some(a.clone()));
        assert_eq!(
            parse_meta(include_str!("fixtures/view.txt"), Path::new("/d")),
            Some(View {
                source: PathBuf::from("C:/repos/mono repo"),
                branch: "feat/x".into(),
                folders: v(&["frontend", "my dir"]),
                dir: PathBuf::from("/d"),
            })
        );
        assert_eq!(parse_meta("something else\nsource\tx\n", &a.dir), None);
        assert_eq!(
            parse_meta("git-eze-josh-view 1\nsource\tx\nbranch\tm\n", &a.dir),
            None
        );
        assert!(View::new(root, Path::new("/r"), "main", &v(&[".."])).is_err());
    }

    #[test]
    fn parsers() {
        assert_eq!(
            parse_refs(include_bytes!("fixtures/for_each_ref.txt")),
            v(&[
                "refs/josh/filtered/d28f4c3ce520588c70942c0f290997d33b41d0b7/heads/main",
                "refs/josh/remotes/origin/main",
            ])
        );
        assert!(parse_refs(b"").is_empty());
        assert_eq!(parse_counts(b"2\t0\n"), Some((2, 0)));
        assert_eq!(parse_counts(b"x"), None);
    }

    #[test]
    fn fake_josh_failures_are_logged_and_leave_the_repo_alone() {
        let t = tempfile::tempdir().unwrap();
        let rd = t.path().join("mono");
        std::fs::create_dir_all(&rd).unwrap();
        let repo = monorepo(&rd);
        let before = git(&rd, &["for-each-ref"]);
        let f = FakeJosh::new();
        let log = CommandLog::default();
        let josh = Josh::new(&f.program, log.clone());
        assert_eq!(josh.version().wait().unwrap(), "26.12.04");
        f.fail("clone", "Failed to parse filter");
        let views = t.path().join("views");
        let e = josh
            .open_view(&repo, &views, "main", &v(&["frontend"]))
            .wait()
            .unwrap_err();
        assert!(e.to_string().contains("Failed to parse filter"), "{e}");
        let calls = f.calls();
        assert_eq!(calls[0], "--version");
        assert!(
            calls[1].starts_with("--no-distributed-cache clone --no-forge -b main ")
                && calls[1].contains(":/frontend"),
            "{calls:?}"
        );
        // The staging copy was made by git, josh was logged, and the repository is unchanged.
        let shown: Vec<String> = log.snapshot().iter().map(|e| e.display.clone()).collect();
        let git_shown: Vec<String> = repo
            .git
            .log
            .snapshot()
            .iter()
            .map(|e| e.display.clone())
            .collect();
        assert!(
            git_shown
                .iter()
                .any(|c| c.contains("clone --bare --shared")),
            "{git_shown:?}"
        );
        assert!(
            shown
                .iter()
                .any(|c| c.contains("josh") && c.contains(" clone ")),
            "{shown:?}"
        );
        assert_eq!(git(&rd, &["for-each-ref"]), before);
        // A missing program is a spawn error.
        let none = Josh::new(t.path().join("no-josh"), log);
        assert!(matches!(none.version().wait(), Err(GitError::Spawn { .. })));
    }

    #[test]
    fn clear_deletes_only_josh_refs_and_views() {
        let t = tempfile::tempdir().unwrap();
        let rd = t.path().join("mono");
        std::fs::create_dir_all(&rd).unwrap();
        let repo = monorepo(&rd);
        git(
            &rd,
            &["update-ref", "refs/josh/remotes/origin/main", "HEAD"],
        );
        git(
            &rd,
            &["update-ref", "refs/josh/filtered/x/heads/main", "HEAD~1"],
        );
        git(&rd, &["update-ref", "refs/other/keep", "HEAD"]);
        let views = t.path().join("views");
        let mine = repo_dir(&views, &repo.root);
        std::fs::create_dir_all(mine.join("a-1")).unwrap();
        std::fs::create_dir_all(views.join("someone-else")).unwrap();
        assert_eq!(josh_refs(&repo).wait().unwrap().len(), 2);
        assert_eq!(clear(&repo, Some(&views)).wait().unwrap(), 2);
        assert!(josh_refs(&repo).wait().unwrap().is_empty());
        assert!(git(&rd, &["for-each-ref", "refs/other/"]).contains("refs/other/keep"));
        assert!(git(&rd, &["branch", "--list", "main"]).contains("main"));
        assert!(!mine.exists() && views.join("someone-else").exists());
        assert_eq!(clear(&repo, Some(&views)).wait().unwrap(), 0);
    }

    /// The real round trip, with the josh binary named by `GIT_EZE_TEST_JOSH`: open a view of
    /// `frontend/`, commit in it, write back while the repository moved on elsewhere, then a
    /// combined view and a split.
    #[test]
    fn real_josh_round_trip() {
        let Some(program) = std::env::var_os(TEST_ENV).filter(|p| !p.is_empty()) else {
            println!("SKIPPED: set {TEST_ENV} to a josh binary to run the real josh round trip");
            return;
        };
        let t = tempfile::tempdir().unwrap();
        let rd = t.path().join("mono repo");
        std::fs::create_dir_all(&rd).unwrap();
        let repo = monorepo(&rd);
        let log = CommandLog::default();
        let josh = Josh::new(PathBuf::from(program), log.clone());
        josh.version().wait().unwrap();
        let views = t.path().join("views");

        let (view, sync) = josh
            .open_view(&repo, &views, "main", &v(&["frontend"]))
            .wait()
            .unwrap();
        assert_eq!(sync, Sync::Current { ahead: 0 });
        let work = view.work();
        assert_eq!(view_of(&work), Some(view.clone()));
        assert!(work.join("app.txt").is_file() && !work.join("backend").exists());
        let subjects = git(&work, &["log", "--format=%s"]);
        assert_eq!(subjects.lines().collect::<Vec<_>>(), ["front two", "init"]);

        // The repository moves on in another folder; the view gets a commit of its own.
        std::fs::write(rd.join("backend/api.txt"), "one\nback\n").unwrap();
        git(&rd, &["commit", "-q", "-am", "back change"]);
        git(&work, &["config", "core.autocrlf", "false"]);
        std::fs::write(work.join("new.txt"), "from the view\n").unwrap();
        git(&work, &["add", "new.txt"]);
        git(&work, &["commit", "-q", "-m", "view change"]);
        assert_eq!(
            josh.write_back(&repo, &view).wait().unwrap(),
            WriteBack::Written { commits: 1 }
        );
        let subjects = git(&rd, &["log", "--format=%s"]);
        assert_eq!(
            subjects.lines().collect::<Vec<_>>(),
            ["view change", "back change", "front two", "init"]
        );
        assert_eq!(
            std::fs::read_to_string(rd.join("frontend/new.txt")).unwrap(),
            "from the view\n"
        );
        assert_eq!(git(&rd, &["status", "--porcelain"]), "");
        // josh left nothing in the user's repository.
        assert!(josh_refs(&repo).wait().unwrap().is_empty());
        assert_eq!(
            josh.write_back(&repo, &view).wait().unwrap(),
            WriteBack::Nothing
        );

        // A commit in the repository's folder reaches the view on update.
        std::fs::write(rd.join("frontend/app.txt"), "three\n").unwrap();
        git(&rd, &["commit", "-q", "-am", "front three"]);
        assert_eq!(josh.update(&repo, &view).wait().unwrap(), Sync::Updated);
        assert_eq!(
            std::fs::read_to_string(work.join("app.txt")).unwrap(),
            "three\n"
        );

        // Combined view keeps each folder at its path.
        let (both, _) = josh
            .open_view(&repo, &views, "main", &v(&["frontend", "backend"]))
            .wait()
            .unwrap();
        assert!(both.work().join("frontend/new.txt").is_file());
        assert!(both.work().join("backend/api.txt").is_file());

        // Split: a new repository with only the folder's history and no remote.
        let dest = t.path().join("split out");
        josh.split(&repo, &views, "main", &v(&["frontend"]), &dest)
            .wait()
            .unwrap();
        assert!(dest.join("new.txt").is_file());
        assert_eq!(git(&dest, &["remote"]), "");
        assert!(git(&dest, &["for-each-ref", "refs/josh/"]).is_empty());
        assert!(git(&dest, &["log", "--format=%s"]).contains("view change"));
        assert!(
            josh.split(&repo, &views, "main", &v(&["frontend"]), &dest)
                .wait()
                .is_err()
        );

        assert!(
            log.snapshot()
                .iter()
                .any(|e| e.display.contains(" push origin main"))
        );
        println!("real josh round trip passed");
    }
}
