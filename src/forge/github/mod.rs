//! GitHub through the user's own `gh` only: no token is read or stored, every command goes through
//! [`Runner`] (so it is logged), reads run in `Mode::Background` and actions in `Mode::User`, and
//! gh is told never to prompt (`GH_PROMPT_DISABLED`). Output is `--json`, read by the pure parsers
//! in [`model`]; argument vectors are built in [`args`].

pub mod accounts;
pub mod args;
pub(crate) mod dispatch;
pub mod model;
pub mod permissions;
pub mod publish;
pub mod signin;
pub mod signin_flow;
pub mod text;
pub mod token_login;

use std::path::{Path, PathBuf};

use crate::git::ops::MessageFile;
use crate::git::{CommandLog, GitError, Mode, Runner};

pub use args::{MergeMethod, NewPr, ReviewKind};
pub use model::{CheckState, PrDetail, PullRequest, Run};

/// Whether GitHub features can work here, and if not, the next step for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Availability {
    /// `gh` could not be started (not installed, or the path in settings is wrong).
    Missing,
    /// `gh` runs but no github.com account is signed in (or its sign-in stopped working).
    SignedOut,
    /// origin has no provider (plain git, a local remote or none), or not this one.
    NoProvider,
    /// Ready, signed in as this login.
    Ready { login: String },
}

/// Why a `gh` command failed, in the terms the UI acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Missing,
    SignedOut,
    /// GitHub's API limit was reached: back off and show how old the data is.
    RateLimited,
    /// Anything else, with gh's own words.
    Other(String),
}

/// Sorts a failed `gh` command into a [`Problem`]. gh's messages are English (the runner sets
/// `LC_ALL=C`) and these phrases have been stable across gh 2.x.
pub fn problem(e: &GitError) -> Problem {
    match e {
        GitError::Spawn { .. } => Problem::Missing,
        GitError::Failed { stderr, .. } => {
            let low = stderr.to_ascii_lowercase();
            if low.contains("rate limit") {
                Problem::RateLimited
            } else if low.contains("gh auth login")
                || low.contains("not logged in")
                || low.contains("authentication required")
                || low.contains("bad credentials")
            {
                Problem::SignedOut
            } else {
                Problem::Other(stderr.clone())
            }
        }
        other => Problem::Other(other.to_string()),
    }
}

/// The user's `gh`, pointed at one GitHub repository (`owner/name`) from one local repo folder.
#[derive(Clone)]
pub struct Gh {
    pub runner: Runner,
    pub repo: String,
}

impl Gh {
    pub fn new(program: impl Into<PathBuf>, dir: &Path, log: CommandLog, repo: &str) -> Self {
        Self {
            runner: runner(program, dir, log),
            repo: repo.to_string(),
        }
    }

    /// Points every later call at `config_dir` (an app-managed gh config folder for this
    /// repository's account, D15); `None` keeps the user's own gh config.
    pub fn with_config_dir(mut self, config_dir: Option<&Path>) -> Self {
        if let Some(c) = config_dir {
            self.runner
                .env
                .push((accounts::CONFIG_DIR_ENV.into(), c.as_os_str().to_owned()));
        }
        self
    }

    async fn read(&self, args: Vec<String>) -> Result<Vec<u8>, GitError> {
        self.runner.run_async(args, Mode::Background).await
    }

    async fn act(&self, args: Vec<String>) -> Result<(), GitError> {
        self.runner.run_async(args, Mode::User).await.map(|_| ())
    }
}

impl crate::forge::Forge for Gh {
    fn kind(&self) -> crate::forge::ForgeKind {
        crate::forge::ForgeKind::GitHub
    }

    fn change_requests(&self) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::ChangeRequest>> {
        Box::pin(async move {
            Ok(model::neutral(model::parse_pr_list(
                &self.read(args::pr_list(&self.repo)).await?,
            )?))
        })
    }

    fn merged_from<'a>(
        &'a self,
        branch: &'a str,
    ) -> crate::forge::ForgeFuture<'a, Option<crate::forge::ChangeRequest>> {
        Box::pin(async move {
            let out = self.read(args::pr_merged_from(&self.repo, branch)).await?;
            let found: Vec<crate::forge::ChangeRequest> =
                model::neutral(model::parse_pr_list(&out)?);
            Ok(found
                .into_iter()
                .find(|p| !p.from_fork && p.head_branch == branch))
        })
    }

    fn change_request(
        &self,
        number: u64,
    ) -> crate::forge::ForgeFuture<'_, crate::forge::ChangeRequestDetail> {
        Box::pin(async move {
            Ok(model::parse_pr_view(&self.read(args::pr_view(&self.repo, number)).await?)?.into())
        })
    }

    /// The pull request's checks. gh exits 8 while checks are pending and 1 when one failed (or
    /// when there are none), so those exits are read as JSON too; no output means no checks.
    fn checks(&self, number: u64) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::Check>> {
        Box::pin(async move {
            let out = self
                .runner
                .run_accepting_with_input_async(
                    args::pr_checks(&self.repo, number),
                    Mode::Background,
                    None,
                    &[0, 1, 8],
                )
                .await?;
            Ok(model::neutral(model::parse_checks(&out)?))
        })
    }

    /// The newest run of each workflow for `head` on `branch`.
    fn runs<'a>(
        &'a self,
        branch: &'a str,
        head: &'a str,
    ) -> crate::forge::ForgeFuture<'a, Vec<crate::forge::CheckRun>> {
        Box::pin(async move {
            let runs = model::parse_runs(&self.read(args::run_list(&self.repo, branch)).await?)?;
            Ok(model::neutral(model::runs_for_head(&runs, head)))
        })
    }

    fn issues(&self) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::Issue>> {
        Box::pin(async move {
            let mut issues: Vec<crate::forge::Issue> = model::neutral(model::parse_issues(
                &self.read(args::issue_list(&self.repo)).await?,
            )?);
            // Sub-issues are extra: when the query fails (an old GitHub Enterprise) the list is flat.
            if let Ok(pairs) = self
                .read(args::issue_parents(&self.repo))
                .await
                .and_then(|b| model::parse_issue_parents(&b))
            {
                for i in &mut issues {
                    i.parent = pairs.iter().find(|(c, _)| *c == i.number).map(|(_, p)| *p);
                }
            }
            Ok(issues)
        })
    }

    fn closed_issues(&self) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::Issue>> {
        Box::pin(async move {
            Ok(model::neutral(model::parse_issues(
                &self.read(args::issue_list_in(&self.repo, "closed")).await?,
            )?))
        })
    }

    fn releases(&self) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::Release>> {
        Box::pin(async move {
            model::parse_releases(
                &self.read(args::release_list(&self.repo)).await?,
                &self.repo,
            )
        })
    }

    fn problem(&self, e: &GitError) -> Problem {
        problem(e)
    }

    fn default_branch(&self) -> crate::forge::ForgeFuture<'_, String> {
        Box::pin(async move {
            model::parse_default_branch(&self.read(args::default_branch(&self.repo)).await?)
        })
    }

    /// Opens a pull request; returns its URL (gh prints it on stdout).
    fn create_change_request<'a>(&'a self, pr: &'a NewPr) -> crate::forge::ForgeFuture<'a, String> {
        Box::pin(async move {
            let body = MessageFile::new(&pr.body).map_err(|e| GitError::Other(e.to_string()))?;
            let out = self
                .runner
                .run_async(args::pr_create(&self.repo, pr, &body.path), Mode::User)
                .await?;
            Ok(String::from_utf8_lossy(&out).trim().to_string())
        })
    }

    fn checkout(&self, number: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { self.act(args::pr_checkout(&self.repo, number)).await })
    }

    fn merge(
        &self,
        number: u64,
        method: MergeMethod,
        delete: bool,
    ) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            self.act(args::pr_merge(&self.repo, number, method, delete))
                .await
        })
    }

    fn set_draft(&self, number: u64, draft: bool) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { self.act(args::pr_ready(&self.repo, number, draft)).await })
    }

    fn behind<'a>(
        &'a self,
        cr: &'a crate::forge::ChangeRequestDetail,
    ) -> crate::forge::ForgeFuture<'a, Option<u64>> {
        Box::pin(async move {
            let args = args::behind(&self.repo, &cr.base_branch, &cr.head_sha);
            let out = self.read(args).await?;
            Ok(String::from_utf8_lossy(&out).trim().parse().ok())
        })
    }

    fn update_branch(&self, number: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { self.act(args::pr_update_branch(&self.repo, number)).await })
    }

    fn comment<'a>(&'a self, number: u64, body: &'a str) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            let f = MessageFile::new(body).map_err(|e| GitError::Other(e.to_string()))?;
            self.act(args::pr_comment(&self.repo, number, &f.path))
                .await
        })
    }

    fn review<'a>(
        &'a self,
        number: u64,
        kind: ReviewKind,
        body: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            let f = if body.trim().is_empty() {
                None
            } else {
                Some(MessageFile::new(body).map_err(|e| GitError::Other(e.to_string()))?)
            };
            self.act(args::pr_review(
                &self.repo,
                number,
                kind,
                f.as_ref().map(|f| f.path.as_path()),
            ))
            .await
        })
    }

    fn rerun_failed(&self, run_id: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { self.act(args::run_rerun_failed(&self.repo, run_id)).await })
    }

    fn timeline(
        &self,
        number: u64,
    ) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::TimelineItem>> {
        Box::pin(async move {
            model::parse_timeline(&self.read(args::pr_timeline(&self.repo, number)).await?)
        })
    }

    fn issue(&self, number: u64) -> crate::forge::ForgeFuture<'_, crate::forge::IssueDetail> {
        Box::pin(async move {
            model::parse_issue_view(&self.read(args::issue_view(&self.repo, number)).await?)
        })
    }

    fn issue_comment<'a>(
        &'a self,
        number: u64,
        body: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            let f = MessageFile::new(body).map_err(|e| GitError::Other(e.to_string()))?;
            self.act(args::issue_comment(&self.repo, number, &f.path))
                .await
        })
    }

    fn set_issue_state(&self, number: u64, open: bool) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { self.act(args::issue_state(&self.repo, number, open)).await })
    }

    /// Opens an issue; returns its URL (gh prints it on stdout).
    fn create_issue<'a>(
        &'a self,
        new: &'a crate::forge::NewIssue,
    ) -> crate::forge::ForgeFuture<'a, String> {
        Box::pin(async move {
            let body = MessageFile::new(&new.body).map_err(|e| GitError::Other(e.to_string()))?;
            let out = self
                .runner
                .run_async(
                    args::issue_create(&self.repo, &new.title, &body.path),
                    Mode::User,
                )
                .await?;
            Ok(String::from_utf8_lossy(&out).trim().to_string())
        })
    }

    fn review_comments(
        &self,
        number: u64,
    ) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::ReviewComment>> {
        Box::pin(async move {
            model::parse_review_comments(
                &self.read(args::review_comments(&self.repo, number)).await?,
            )
        })
    }

    fn add_review_comment<'a>(
        &'a self,
        number: u64,
        c: &'a crate::forge::NewReviewComment,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            let f = MessageFile::new(&c.body).map_err(|e| GitError::Other(e.to_string()))?;
            self.act(args::add_review_comment(&self.repo, number, c, &f.path))
                .await
        })
    }

    fn merge_methods(&self) -> crate::forge::ForgeFuture<'_, Vec<MergeMethod>> {
        Box::pin(async move {
            model::parse_merge_methods(&self.read(args::merge_settings(&self.repo)).await?)
        })
    }

    fn run_jobs(&self, run_id: u64) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::RunJob>> {
        Box::pin(async move {
            model::parse_run_jobs(&self.read(args::run_jobs(&self.repo, run_id)).await?)
        })
    }

    fn job_log(&self, _run_id: u64, job_id: u64) -> crate::forge::ForgeFuture<'_, Vec<u8>> {
        Box::pin(async move { self.read(args::job_log(&self.repo, job_id)).await })
    }

    fn fork(&self) -> crate::forge::ForgeFuture<'_, crate::forge::types::Fork> {
        Box::pin(async move {
            let out = self.runner.run_async(args::fork(&self.repo), Mode::User);
            model::parse_fork(&out.await?)
        })
    }

    fn owns_picture(&self, url: &str) -> bool {
        crate::forge::pictures::github_owns(url)
    }

    fn picture<'a>(&'a self, url: &'a str) -> crate::forge::ForgeFuture<'a, Vec<u8>> {
        Box::pin(async move {
            // A file in a repository: the contents API, which gh signs in to (a private
            // repository's raw address answers 404 without it); else the address itself.
            let mut last = None;
            for argv in crate::forge::pictures::github_file_tries(url) {
                match self.read(argv).await {
                    Ok(b) => return Ok(b),
                    Err(e) => last = Some(e),
                }
            }
            match self.read(crate::forge::pictures::github_args(url)).await {
                Ok(b) => Ok(b),
                Err(e) => Err(last.unwrap_or(e)),
            }
        })
    }

    fn cancel_run(&self, run_id: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { self.act(args::run_cancel(&self.repo, run_id)).await })
    }

    fn rerun_all(&self, run_id: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { self.act(args::run_rerun_all(&self.repo, run_id)).await })
    }

    fn workflows<'a>(
        &'a self,
        on: &'a str,
    ) -> crate::forge::ForgeFuture<'a, Vec<crate::forge::Workflow>> {
        Box::pin(dispatch::workflows(self, on))
    }

    fn start_run<'a>(
        &'a self,
        new: &'a crate::forge::NewRun,
    ) -> crate::forge::ForgeFuture<'a, crate::forge::StartedRun> {
        Box::pin(dispatch::start(self, new))
    }

    fn labels(&self) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::LabelInfo>> {
        Box::pin(
            async move { model::parse_labels(&self.read(args::label_list(&self.repo)).await?) },
        )
    }

    fn assignable_users(&self) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::ForgeUser>> {
        Box::pin(async move {
            Ok(model::parse_logins(
                &self.read(args::assignees(&self.repo)).await?,
            ))
        })
    }

    fn set_labels<'a>(
        &'a self,
        on: crate::forge::Item,
        c: &'a crate::forge::Change,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move { self.act(args::edit(&self.repo, on, "label", c)).await })
    }

    fn set_assignees<'a>(
        &'a self,
        on: crate::forge::Item,
        c: &'a crate::forge::Change,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move { self.act(args::edit(&self.repo, on, "assignee", c)).await })
    }

    fn request_reviewers<'a>(
        &'a self,
        number: u64,
        c: &'a crate::forge::Change,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            self.act(args::edit(
                &self.repo,
                crate::forge::Item::ChangeRequest(number),
                "reviewer",
                c,
            ))
            .await
        })
    }

    fn set_change_request_open(
        &self,
        number: u64,
        open: bool,
    ) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { self.act(args::pr_state(&self.repo, number, open)).await })
    }

    fn edit_comment<'a>(
        &'a self,
        _on: crate::forge::Item,
        id: &'a str,
        body: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
                return Err(GitError::Other(
                    "this comment cannot be edited from here".into(),
                ));
            }
            let f = MessageFile::new(body).map_err(|e| GitError::Other(e.to_string()))?;
            self.act(args::comment_edit(&self.repo, id, &f.path)).await
        })
    }

    fn submit_review<'a>(
        &'a self,
        number: u64,
        r: &'a crate::forge::NewReview,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            let f = MessageFile::new(&model::review_json(r))
                .map_err(|e| GitError::Other(e.to_string()))?;
            self.act(args::pr_review_submit(&self.repo, number, &f.path))
                .await
        })
    }

    /// GitHub answers the thread's first comment; an answer to an answer goes there too.
    fn reply_review_comment<'a>(
        &'a self,
        number: u64,
        to: &'a crate::forge::ReviewComment,
        body: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            let f = MessageFile::new(body).map_err(|e| GitError::Other(e.to_string()))?;
            let root = to.in_reply_to.unwrap_or(to.id);
            self.act(args::reply_review_comment(
                &self.repo, number, root, &f.path,
            ))
            .await
        })
    }
}

/// A runner for `gh` that can never prompt or print an update notice.
pub(crate) fn runner(program: impl Into<PathBuf>, dir: &Path, log: CommandLog) -> Runner {
    let mut r = Runner::new(program, dir, log);
    for (k, v) in [
        ("GH_PROMPT_DISABLED", "1"),
        ("GH_NO_UPDATE_NOTIFIER", "1"),
        ("GH_SPINNER_DISABLED", "1"),
        ("NO_COLOR", "1"),
    ] {
        r.env.push((k.into(), v.into()));
    }
    r
}

/// Decides whether GitHub features can work: origin must be on GitHub (`github_repo`), `gh` must
/// start, and an account must be signed in to github.com. Reads only (`gh auth status --json`).
#[cfg(test)]
pub async fn availability(
    program: impl Into<PathBuf>,
    dir: &Path,
    log: CommandLog,
    github_repo: Option<&str>,
) -> Availability {
    availability_in(program, dir, log, github_repo, None).await
}

/// As [`availability`], reading the sign-in in `config_dir` when given (D15).
pub async fn availability_in(
    program: impl Into<PathBuf>,
    dir: &Path,
    log: CommandLog,
    github_repo: Option<&str>,
    config_dir: Option<&Path>,
) -> Availability {
    if github_repo.is_none() {
        return Availability::NoProvider;
    }
    let r = accounts::runner_in(program, dir, log, config_dir);
    match r.run_async(args::auth_status(), Mode::Background).await {
        Err(GitError::Spawn { .. }) => Availability::Missing,
        Err(_) => Availability::SignedOut,
        Ok(out) => match model::parse_auth_login(&out) {
            Ok(Some(login)) => Availability::Ready { login },
            _ => Availability::SignedOut,
        },
    }
}

#[cfg(test)]
pub(crate) mod fake {
    //! A stand-in `gh` for tests: a script that records its arguments and environment and
    //! answers `gh <a> <b> ...` with the file `<a>-<b>.json` (or fails with `<a>-<b>.err` on
    //! stderr). It never reaches GitHub.

    use std::path::{Path, PathBuf};

    pub struct FakeGh {
        pub dir: tempfile::TempDir,
        pub program: PathBuf,
    }

    impl FakeGh {
        pub fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            #[cfg(windows)]
            let program = {
                let p = dir.path().join("gh.cmd");
                std::fs::write(
                    &p,
                    "@echo off\r\n\
                     >>\"%~dp0args.txt\" echo %*\r\n\
                     >>\"%~dp0env.txt\" echo v%GH_PROMPT_DISABLED%\r\n\
                     >>\"%~dp0cfg.txt\" echo c%GH_CONFIG_DIR%\r\n\
                     if \"%1 %2\"==\"release download\" (\r\n\
                       if not exist \"%~dp0assets\\%7\" exit /b 1\r\n\
                       copy /y \"%~dp0assets\\%7\" \"%~9\\%7\" >nul\r\n\
                       exit /b 0\r\n\
                     )\r\n\
                     if exist \"%~dp0%1-%2.err\" (\r\n\
                       type \"%~dp0%1-%2.err\" 1>&2\r\n\
                       exit /b 1\r\n\
                     )\r\n\
                     if exist \"%~dp0%1-%2.json\" type \"%~dp0%1-%2.json\"\r\n\
                     exit /b 0\r\n",
                )
                .unwrap();
                p
            };
            #[cfg(unix)]
            let program = {
                let p = dir.path().join("gh");
                std::fs::write(
                    &p,
                    "#!/bin/sh\n\
                     d=$(dirname \"$0\")\n\
                     echo \"$*\" >> \"$d/args.txt\"\n\
                     echo \"v$GH_PROMPT_DISABLED\" >> \"$d/env.txt\"\n\
                     echo \"c$GH_CONFIG_DIR\" >> \"$d/cfg.txt\"\n\
                     if [ \"$1 $2\" = \"release download\" ]; then cp \"$d/assets/$7\" \"$9/$7\" || exit 1; exit 0; fi\n\
                     if [ -f \"$d/$1-$2.err\" ]; then cat \"$d/$1-$2.err\" >&2; exit 1; fi\n\
                     if [ -f \"$d/$1-$2.json\" ]; then cat \"$d/$1-$2.json\"; fi\n\
                     exit 0\n",
                )
                .unwrap();
                crate::git::repo::testutil::make_executable(&p);
                p
            };
            Self { dir, program }
        }

        pub fn answer(&self, cmd: &str, json: &str) {
            std::fs::write(self.dir.path().join(format!("{cmd}.json")), json).unwrap();
        }

        /// A release asset `gh release download ... --pattern <name> --dir <dir>` copies into
        /// `<dir>`.
        pub fn asset(&self, name: &str, bytes: &[u8]) {
            let d = self.dir.path().join("assets");
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join(name), bytes).unwrap();
        }

        pub fn fail(&self, cmd: &str, stderr: &str) {
            let file = self.dir.path().join(format!("{cmd}.err"));
            // `gh api repos/o/r/...` answers from a file of that path.
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, stderr).unwrap();
        }

        /// Every call's arguments, one line each.
        pub fn calls(&self) -> Vec<String> {
            read_lines(&self.dir.path().join("args.txt"))
        }

        /// `GH_CONFIG_DIR` of every call, `c<value>` each (`c` alone when unset).
        pub fn config_dirs(&self) -> Vec<String> {
            read_lines(&self.dir.path().join("cfg.txt"))
        }

        pub fn envs(&self) -> Vec<String> {
            read_lines(&self.dir.path().join("env.txt"))
        }
    }

    fn read_lines(p: &Path) -> Vec<String> {
        std::fs::read_to_string(p)
            .unwrap_or_default()
            .lines()
            .map(|l| l.trim().to_string())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeGh;
    use super::*;
    use crate::forge::Forge;
    use crate::git::Wait as _;

    fn gh(f: &FakeGh, log: &CommandLog) -> Gh {
        Gh::new(&f.program, f.dir.path(), log.clone(), "o/r")
    }

    #[test]
    fn missing_signed_out_not_github_and_ready() {
        let log = CommandLog::default();
        let f = FakeGh::new();
        let dir = f.dir.path();
        assert_eq!(
            availability(&f.program, dir, log.clone(), None).wait(),
            Availability::NoProvider
        );
        assert_eq!(
            availability(dir.join("no-such-gh"), dir, log.clone(), Some("o/r")).wait(),
            Availability::Missing
        );
        f.answer("auth-status", include_str!("fixtures/auth_none.json"));
        assert_eq!(
            availability(&f.program, dir, log.clone(), Some("o/r")).wait(),
            Availability::SignedOut
        );
        f.answer("auth-status", include_str!("fixtures/auth_ok.json"));
        assert_eq!(
            availability(&f.program, dir, log.clone(), Some("o/r")).wait(),
            Availability::Ready {
                login: "me-reviewer".into()
            }
        );
        f.fail("auth-status", "fatal: something broke");
        assert_eq!(
            availability(&f.program, dir, log.clone(), Some("o/r")).wait(),
            Availability::SignedOut
        );
        // Every gh call was logged, and gh was told not to prompt.
        assert_eq!(log.len(), 4, "not a GitHub remote runs nothing");
        assert!(f.envs().iter().all(|e| e == "v1"), "{:?}", f.envs());
    }

    #[test]
    fn reads_go_through_the_fake_and_are_parsed() {
        let log = CommandLog::default();
        let f = FakeGh::new();
        let g = gh(&f, &log);
        f.answer("pr-list", include_str!("fixtures/pr_list.json"));
        f.answer("pr-view", include_str!("fixtures/pr_view.json"));
        f.answer("issue-list", include_str!("fixtures/issue_list.json"));
        f.answer("run-list", include_str!("fixtures/run_list.json"));
        f.answer("repo-view", include_str!("fixtures/repo_view.json"));
        assert_eq!(g.change_requests().wait().unwrap().len(), 4);
        assert_eq!(
            g.change_request(15330).wait().unwrap().title,
            "Draft: a thing"
        );
        assert_eq!(g.issues().wait().unwrap().len(), 2);
        assert_eq!(
            g.runs("feature/x", "850c8d1c6f400eb0a37e24e90ab64100b6cb12e7")
                .wait()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(g.default_branch().wait().unwrap(), "trunk");
        // No pr-checks answer: gh printed nothing, which is "no checks".
        assert!(g.checks(15330).wait().unwrap().is_empty());
        let calls = f.calls();
        assert!(calls[0].starts_with("pr list -R o/r --state open"));
        assert!(
            calls
                .iter()
                .all(|c| c.contains("o/r") || c.contains("owner=o"))
        );
        assert!(log.snapshot().iter().all(|e| e.background));
    }

    #[test]
    fn issues_and_conversations_read_and_write_through_gh() {
        let log = CommandLog::default();
        let f = FakeGh::new();
        let g = gh(&f, &log);
        f.answer("issue-view", include_str!("fixtures/issue_view.json"));
        f.answer("pr-view", include_str!("fixtures/pr_timeline.json"));
        assert_eq!(g.issue(12).wait().unwrap().title, "Crash on click");
        assert_eq!(g.timeline(7).wait().unwrap().len(), 4);
        g.issue_comment(12, "Thanks").wait().unwrap();
        g.set_issue_state(12, false).wait().unwrap();
        g.set_issue_state(12, true).wait().unwrap();
        g.create_issue(&crate::forge::NewIssue {
            title: "New".into(),
            body: "Text".into(),
        })
        .wait()
        .unwrap();
        let calls = f.calls();
        assert!(calls[0].starts_with("issue view 12 -R o/r --json"));
        assert!(calls[1].starts_with("pr view 7 -R o/r --json"), "{calls:?}");
        assert!(calls[2].starts_with("issue comment 12 -R o/r --body-file"));
        assert_eq!(calls[3], "issue close 12 -R o/r");
        assert_eq!(calls[4], "issue reopen 12 -R o/r");
        assert!(calls[5].starts_with("issue create -R o/r --title New --body-file"));
        let user: Vec<bool> = log.snapshot().iter().map(|e| e.background).collect();
        assert_eq!(user, [true, true, false, false, false, false]);
    }

    #[test]
    fn actions_run_as_user_actions_with_files_for_text() {
        let log = CommandLog::default();
        let f = FakeGh::new();
        let g = gh(&f, &log);
        f.answer("pr-create", "https://github.com/o/r/pull/99\n");
        let url = g
            .create_change_request(&NewPr {
                head: "feat".into(),
                base: "main".into(),
                title: "Add it".into(),
                body: "line 1\nline 2".into(),
                draft: true,
                ..Default::default()
            })
            .wait()
            .unwrap();
        assert_eq!(url, "https://github.com/o/r/pull/99");
        g.merge(99, MergeMethod::Squash, true).wait().unwrap();
        g.comment(99, "hi").wait().unwrap();
        g.review(99, ReviewKind::Approve, "").wait().unwrap();
        g.set_draft(99, false).wait().unwrap();
        g.checkout(99).wait().unwrap();
        g.rerun_failed(5).wait().unwrap();
        let calls = f.calls();
        assert!(calls[0].starts_with("pr create -R o/r --head feat --base main"));
        assert!(calls[0].contains("--body-file") && calls[0].ends_with("--draft"));
        // The body file is removed once gh has read it.
        let body_file = calls[0]
            .split(" --body-file ")
            .nth(1)
            .unwrap()
            .trim_end_matches(" --draft");
        assert!(!Path::new(body_file).exists());
        assert_eq!(calls[1], "pr merge 99 -R o/r --squash --delete-branch");
        assert!(calls[2].starts_with("pr comment 99 -R o/r --body-file"));
        assert_eq!(calls[3], "pr review 99 -R o/r --approve");
        assert_eq!(calls[4], "pr ready 99 -R o/r");
        assert_eq!(calls[5], "pr checkout 99 -R o/r");
        assert_eq!(calls[6], "run rerun 5 -R o/r --failed");
        assert!(log.snapshot().iter().all(|e| !e.background));
    }

    #[test]
    fn line_comments_are_read_page_by_page_and_written_with_a_body_file() {
        let log = CommandLog::default();
        let f = FakeGh::new();
        let g = gh(&f, &log);
        f.answer(
            "api---paginate",
            include_str!("fixtures/review_comments.json"),
        );
        let cs = g.review_comments(7).wait().unwrap();
        assert_eq!(cs.len(), 2);
        assert_eq!((cs[0].author.login.as_str(), cs[0].line), ("ann", Some(4)));
        assert_eq!(cs[1].in_reply_to, Some(11));
        assert_eq!(cs[1].suggestion().as_deref(), Some("let x = 1;"));
        g.add_review_comment(
            7,
            &crate::forge::NewReviewComment {
                path: "src/a.rs".into(),
                start_line: 3,
                line: 5,
                body: "Try this".into(),
                commit: "abc".into(),
            },
        )
        .wait()
        .unwrap();
        // Windows' cmd echo keeps the quotes it was given around arguments with `=`.
        let calls: Vec<String> = f.calls().iter().map(|c| c.replace('"', "")).collect();
        assert_eq!(calls[0], "api --paginate repos/o/r/pulls/7/comments");
        assert!(calls[1].starts_with(
            "api -X POST repos/o/r/pulls/7/comments -f commit_id=abc -f path=src/a.rs -F line=5 -f side=RIGHT -F start_line=3"
        ));
        assert!(calls[1].contains("-F body=@"));
        // A reply to an answer goes to the thread's first comment.
        g.reply_review_comment(7, &cs[1], "Thanks").wait().unwrap();
        let calls: Vec<String> = f.calls().iter().map(|c| c.replace('"', "")).collect();
        assert!(
            calls[2].starts_with("api -X POST repos/o/r/pulls/7/comments/11/replies -F body=@")
        );
        assert!(!calls[2].contains("Thanks"));
        let snap = log.snapshot();
        assert!(snap[0].background && !snap[1].background && !snap[2].background);
    }

    #[test]
    fn a_chosen_account_folder_reaches_every_call() {
        let log = CommandLog::default();
        let f = FakeGh::new();
        let cfg = f.dir.path().join("acct");
        f.answer("auth-status", include_str!("fixtures/auth_ok.json"));
        assert!(matches!(
            availability_in(
                &f.program,
                f.dir.path(),
                log.clone(),
                Some("o/r"),
                Some(&cfg)
            )
            .wait(),
            Availability::Ready { .. }
        ));
        let g = gh(&f, &log).with_config_dir(Some(&cfg));
        g.change_requests().wait().unwrap_or_default();
        g.checkout(1).wait().unwrap();
        gh(&f, &log).checkout(2).wait().unwrap();
        let want = format!("c{}", cfg.display());
        assert_eq!(
            f.config_dirs(),
            vec![want.clone(), want.clone(), want, "c".into()]
        );
        assert_eq!(log.len(), 4, "every call logged");
    }

    #[test]
    fn failures_are_sorted_for_the_ui() {
        let log = CommandLog::default();
        let f = FakeGh::new();
        let g = gh(&f, &log);
        f.fail("pr-list", "GraphQL: API rate limit exceeded for user ID 1.");
        assert_eq!(
            problem(&g.change_requests().wait().unwrap_err()),
            Problem::RateLimited
        );
        f.fail(
            "issue-list",
            "To get started with GitHub CLI, please run:  gh auth login",
        );
        assert_eq!(problem(&g.issues().wait().unwrap_err()), Problem::SignedOut);
        f.fail("pr-merge", "Pull request is not mergeable");
        assert_eq!(
            problem(&g.merge(1, MergeMethod::Merge, false).wait().unwrap_err()),
            Problem::Other("Pull request is not mergeable".into())
        );
        let missing = Gh::new(f.dir.path().join("nope"), f.dir.path(), log, "o/r");
        assert_eq!(
            problem(&missing.change_requests().wait().unwrap_err()),
            Problem::Missing
        );
    }
}
