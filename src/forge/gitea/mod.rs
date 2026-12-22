//! Gitea and Forgejo through the user's own `tea` only (plan `forges`, F7): no token is read or
//! stored by the app, every command goes through [`Runner`] (logged), reads run in
//! `Mode::Background` with `--output json`, actions in `Mode::User`. tea picks the saved login
//! for the remote's host (`--login`, from `tea login list`).
//!
//! User text is passed as arguments under the maintainer's tea-only exception. Drafts, checks
//! and runs without machine output, re-runs, and token sign-in (`tea login
//! add --token` takes the token as an argument): the user signs in with `tea login add` in a
//! terminal.

pub mod args;
pub mod model;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::forge::types::*;
use crate::forge::{Availability, Forge, ForgeKind, Problem};
use crate::git::{CommandLog, GitError, Mode, Runner};

/// The host tea talks to when none is given.
pub const DEFAULT_HOST: &str = "gitea.com";
/// tea keeps its logins in `<XDG_CONFIG_HOME>/tea/config.yml`: one folder per app-managed account.
pub const CONFIG_DIR_ENV: &str = "XDG_CONFIG_HOME";

/// A runner for `tea`, pointed (when given) at an app-managed account folder.
pub fn runner(
    program: impl Into<PathBuf>,
    dir: &Path,
    log: CommandLog,
    config_dir: Option<&Path>,
) -> Runner {
    let mut r = Runner::new(program, dir, log);
    r.env.push(("NO_COLOR".into(), "1".into()));
    if let Some(c) = config_dir {
        r.env
            .push((CONFIG_DIR_ENV.into(), c.as_os_str().to_owned()));
    }
    r
}

/// Sorts a failed `tea` command.
pub fn problem(e: &GitError) -> Problem {
    match e {
        GitError::Spawn { .. } => Problem::Missing,
        GitError::Failed { stderr, .. } => {
            let low = stderr.to_ascii_lowercase();
            if low.contains("429") || low.contains("rate limit") {
                Problem::RateLimited
            } else if low.contains("401")
                || low.contains("unauthorized")
                || low.contains("no gitea login")
                || low.contains("tea login add")
                || low.contains("token is required")
            {
                Problem::SignedOut
            } else {
                Problem::Other(stderr.clone())
            }
        }
        other => Problem::Other(other.to_string()),
    }
}

fn refused(what: &str) -> GitError {
    GitError::Other(format!(
        "{what}: tea cannot do this from here, use the website"
    ))
}

/// The user's `tea`, pointed at one repository (`owner/name`) on one host.
pub struct Tea {
    pub runner: Runner,
    pub repo: String,
    pub host: String,
    /// The saved tea login for `host`, read once (`None`: tea's default login).
    login: OnceLock<Option<String>>,
}

impl Tea {
    pub fn new(
        program: impl Into<PathBuf>,
        dir: &Path,
        log: CommandLog,
        host: Option<&str>,
        repo: &str,
        config_dir: Option<&Path>,
    ) -> Self {
        Self {
            runner: runner(program, dir, log, config_dir),
            repo: repo.to_string(),
            host: host.unwrap_or(DEFAULT_HOST).to_string(),
            login: OnceLock::new(),
        }
    }

    async fn login(&self) -> Option<&str> {
        if self.login.get().is_none() {
            let found = async {
                let out = self
                    .runner
                    .run_async(args::login_list(), Mode::Background)
                    .await
                    .ok()?;
                let logins = model::parse_logins(&out).ok()?;
                model::login_for(&logins, &self.host).map(|l| l.name)
            }
            .await;
            // Two calls racing both read it; the first answer is kept.
            let _ = self.login.set(found);
        }
        self.login.get().and_then(|l| l.as_deref())
    }

    async fn read(&self, args: Vec<String>) -> Result<Vec<u8>, GitError> {
        self.runner.run_async(args, Mode::Background).await
    }

    async fn act(&self, args: Vec<String>) -> Result<Vec<u8>, GitError> {
        self.runner.run_async(args, Mode::User).await
    }
}

impl Forge for Tea {
    fn kind(&self) -> ForgeKind {
        ForgeKind::Gitea
    }

    fn change_requests(&self) -> crate::forge::ForgeFuture<'_, Vec<ChangeRequest>> {
        Box::pin(async move {
            model::parse_pulls(
                &self
                    .read(args::pulls_list(&self.repo, self.login().await, "open"))
                    .await?,
            )
        })
    }

    /// The pull request's row (tea has no machine-readable single view).
    fn change_request(&self, number: u64) -> crate::forge::ForgeFuture<'_, ChangeRequestDetail> {
        Box::pin(async move {
            let rows = model::parse_pull_rows(
                &self
                    .read(args::pulls_list(&self.repo, self.login().await, "all"))
                    .await?,
            )?;
            rows.iter()
                .find(|r| r.index.trim() == number.to_string())
                .ok_or_else(|| GitError::Other(format!("no pull request #{number}")))?
                .detail()
        })
    }

    /// No commit statuses with machine output: none.
    fn checks(&self, _number: u64) -> crate::forge::ForgeFuture<'_, Vec<Check>> {
        Box::pin(async move { Ok(Vec::new()) })
    }

    fn runs<'a>(
        &'a self,
        _branch: &'a str,
        _head: &'a str,
    ) -> crate::forge::ForgeFuture<'a, Vec<CheckRun>> {
        Box::pin(async move { Ok(Vec::new()) })
    }

    fn issues(&self) -> crate::forge::ForgeFuture<'_, Vec<Issue>> {
        Box::pin(async move {
            model::parse_issues(
                &self
                    .read(args::issues_list(&self.repo, self.login().await))
                    .await?,
            )
        })
    }

    fn releases(&self) -> crate::forge::ForgeFuture<'_, Vec<Release>> {
        Box::pin(async move {
            model::parse_releases(
                &self
                    .read(args::releases_list(&self.repo, self.login().await))
                    .await?,
            )
        })
    }

    /// tea shows no default branch as JSON: the caller names the base.
    fn default_branch(&self) -> crate::forge::ForgeFuture<'_, String> {
        Box::pin(async move {
            Err(GitError::Other(
                "tea cannot tell the default branch: name the base branch".into(),
            ))
        })
    }

    /// tea receives user text as argv under the maintainer's text-only exception.
    fn create_change_request<'a>(
        &'a self,
        new: &'a NewChangeRequest,
    ) -> crate::forge::ForgeFuture<'a, String> {
        Box::pin(async move {
            let out = self
                .act(args::pulls_create(
                    &self.repo,
                    self.login().await,
                    new,
                    &if new.draft {
                        crate::forge::with_wip(&new.title, true)
                    } else {
                        new.title.clone()
                    },
                ))
                .await?;
            Ok(model::parse_created_url(&out))
        })
    }

    fn checkout(&self, number: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            self.act(args::pulls_checkout(&self.repo, self.login().await, number))
                .await
                .map(|_| ())
        })
    }

    /// Merges in the chosen style. tea cannot delete the head branch while merging; it stays
    /// (delete it from the branch list).
    fn merge(
        &self,
        number: u64,
        method: MergeMethod,
        _delete: bool,
    ) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            let style = match method {
                MergeMethod::Merge => "merge",
                MergeMethod::Squash => "squash",
                MergeMethod::Rebase => "rebase",
            };
            self.act(args::pulls_merge(
                &self.repo,
                self.login().await,
                number,
                style,
            ))
            .await
            .map(|_| ())
        })
    }

    /// Gitea's drafts are a `WIP:` title prefix (D3, C): the title is rewritten.
    fn set_draft(&self, number: u64, draft: bool) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            let d = self.change_request(number).await?;
            let title = crate::forge::with_wip(&d.title, draft);
            let f =
                crate::git::ops::MessageFile::new(&serde_json::json!({"title": title}).to_string())
                    .map_err(|e| GitError::Other(e.to_string()))?;
            self.act(args::pull_edit(
                &self.repo,
                self.login().await,
                number,
                &f.path,
            ))
            .await
            .map(|_| ())
        })
    }

    fn comment<'a>(&'a self, number: u64, body: &'a str) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            self.act(args::comment(&self.repo, self.login().await, number, body))
                .await
                .map(|_| ())
        })
    }

    /// Reviews use tea's approve/reject commands, including the comment as one argument.
    fn review<'a>(
        &'a self,
        number: u64,
        kind: ReviewKind,
        body: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            if matches!(kind, ReviewKind::RequestChanges) && body.trim().is_empty() {
                return Err(GitError::Other(
                    "a reason is required when requesting changes".into(),
                ));
            }
            self.act(args::review(
                &self.repo,
                self.login().await,
                number,
                matches!(kind, ReviewKind::Approve),
                body,
            ))
            .await
            .map(|_| ())
        })
    }

    /// Every review's comments on lines (`tea api`, one read per review that has any).
    fn review_comments(&self, number: u64) -> crate::forge::ForgeFuture<'_, Vec<ReviewComment>> {
        Box::pin(async move {
            let reviews = model::parse_reviews(
                &self
                    .read(args::reviews(&self.repo, self.login().await, number))
                    .await?,
            )?;
            let mut out = Vec::new();
            for r in reviews.iter().filter(|r| r.comments_count > 0) {
                out.extend(model::parse_review_comments(
                    &self
                        .read(args::review_comments(
                            &self.repo,
                            self.login().await,
                            number,
                            r.id,
                        ))
                        .await?,
                )?);
            }
            Ok(out)
        })
    }

    /// The pull request's comments and submitted reviews, oldest first.
    fn timeline(
        &self,
        number: u64,
    ) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::TimelineItem>> {
        Box::pin(async move {
            let login = self.login().await;
            let mut items = model::parse_comments(
                &self
                    .read(args::issue_comments(&self.repo, login, number))
                    .await?,
            )?;
            items.extend(model::review_items(model::parse_reviews(
                &self.read(args::reviews(&self.repo, login, number)).await?,
            )?));
            items.sort_by(|a, b| a.created_at.cmp(&b.created_at));
            Ok(items)
        })
    }

    fn issue(&self, number: u64) -> crate::forge::ForgeFuture<'_, crate::forge::IssueDetail> {
        Box::pin(async move {
            let login = self.login().await;
            let comments = model::parse_comments(
                &self
                    .read(args::issue_comments(&self.repo, login, number))
                    .await?,
            )?;
            model::parse_issue(
                &self
                    .read(args::issue_get(&self.repo, login, number))
                    .await?,
                comments,
            )
        })
    }

    /// `tea comment` takes an issue's number as well as a pull request's.
    fn issue_comment<'a>(
        &'a self,
        number: u64,
        body: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        self.comment(number, body)
    }

    fn set_issue_state(&self, number: u64, open: bool) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            let word = if open { "open" } else { "closed" };
            let f =
                crate::git::ops::MessageFile::new(&serde_json::json!({"state": word}).to_string())
                    .map_err(|e| GitError::Other(e.to_string()))?;
            self.act(args::issue_edit(
                &self.repo,
                self.login().await,
                number,
                &f.path,
            ))
            .await
            .map(|_| ())
        })
    }

    fn create_issue<'a>(
        &'a self,
        new: &'a crate::forge::NewIssue,
    ) -> crate::forge::ForgeFuture<'a, String> {
        Box::pin(async move {
            let f = crate::git::ops::MessageFile::new(
                &serde_json::json!({"title": new.title, "body": new.body}).to_string(),
            )
            .map_err(|e| GitError::Other(e.to_string()))?;
            let out = self
                .act(args::issue_create(&self.repo, self.login().await, &f.path))
                .await?;
            Ok(model::parse_issue_url(&out))
        })
    }

    /// A review holding the one comment, from a JSON file (`tea api -d @file`).
    fn add_review_comment<'a>(
        &'a self,
        number: u64,
        c: &'a NewReviewComment,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            let f = crate::git::ops::MessageFile::new(&model::review_body(c))
                .map_err(|e| GitError::Other(e.to_string()))?;
            self.act(args::review_with_comments(
                &self.repo,
                self.login().await,
                number,
                &f.path,
            ))
            .await
            .map(|_| ())
        })
    }

    fn submit_review<'a>(
        &'a self,
        number: u64,
        r: &'a crate::forge::NewReview,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            let f = crate::git::ops::MessageFile::new(&model::review_json(r))
                .map_err(|e| GitError::Other(e.to_string()))?;
            self.act(args::review_with_comments(
                &self.repo,
                self.login().await,
                number,
                &f.path,
            ))
            .await
            .map(|_| ())
        })
    }

    fn rerun_failed(&self, _run_id: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { Err(refused("re-running jobs")) })
    }

    fn problem(&self, e: &GitError) -> Problem {
        problem(e)
    }
}

/// Whether Gitea features can work: tea must start and have a saved login for `host` (in
/// `config_dir` when given). Reads only (`tea login list`).
pub async fn availability_in(
    program: impl Into<PathBuf>,
    dir: &Path,
    log: CommandLog,
    host: Option<&str>,
    config_dir: Option<&Path>,
) -> Availability {
    let host = host.unwrap_or(DEFAULT_HOST);
    let r = runner(program, dir, log, config_dir);
    match r.run_async(args::login_list(), Mode::Background).await {
        Err(GitError::Spawn { .. }) => Availability::Missing,
        Err(_) => Availability::SignedOut,
        Ok(out) => match model::parse_logins(&out)
            .ok()
            .and_then(|l| model::login_for(&l, host))
        {
            Some(l) if !l.user.is_empty() => Availability::Ready { login: l.user },
            Some(l) => Availability::Ready { login: l.name },
            None => Availability::SignedOut,
        },
    }
}

/// Whether tea starts (`tea --version`).
pub async fn found(program: &Path, log: &CommandLog) -> bool {
    runner(program, &std::env::temp_dir(), log.clone(), None)
        .run_async(["--version"], Mode::Background)
        .await
        .is_ok()
}

/// Every account tea has a login for, on each of `hosts`, across the user's own tea config and
/// the app's folders. Logins only.
pub async fn list_accounts(
    program: &Path,
    log: &CommandLog,
    data_dir: Option<&Path>,
    hosts: &[String],
) -> Vec<crate::forge::github::accounts::Account> {
    let mut dirs: Vec<Option<PathBuf>> = vec![None];
    if let Some(d) = data_dir {
        dirs.extend(
            crate::forge::accounts::managed_dirs(d, ForgeKind::Gitea)
                .into_iter()
                .map(Some),
        );
    }
    let mut out = Vec::new();
    for dir in &dirs {
        let r = runner(program, &std::env::temp_dir(), log.clone(), dir.as_deref());
        let Some(logins) = r
            .run_async(args::login_list(), Mode::Background)
            .await
            .ok()
            .and_then(|o| model::parse_logins(&o).ok())
        else {
            continue;
        };
        for host in hosts {
            if let Some(l) = model::login_for(&logins, host) {
                out.push(crate::forge::github::accounts::Account {
                    kind: ForgeKind::Gitea,
                    login: if l.user.is_empty() { l.name } else { l.user },
                    host: (host != DEFAULT_HOST).then(|| host.clone()),
                    config_dir: dir.clone(),
                });
            }
        }
    }
    out
}

/// The smallest Gitea access token scopes for `features`, as (scope, what it allows) pairs sorted
/// by name; `read:user` is always asked, to read who is signed in. Scope names from Gitea's
/// "Access token scope" documentation (checked 2026-12-16); Forgejo uses the same names.
pub fn minimum_scopes(
    features: &[crate::forge::accounts::Feature],
) -> Vec<(&'static str, &'static str)> {
    use crate::forge::accounts::Feature;
    let mut out: Vec<&'static str> = vec!["read:user"];
    for f in features {
        let s = match f {
            Feature::Browse | Feature::ViewPulls | Feature::Checks => "read:repository",
            Feature::Push | Feature::WritePulls => "write:repository",
            Feature::ReadIssues => "read:issue",
            Feature::WriteIssues => "write:issue",
            // tea has no CI commands, so nothing to allow.
            Feature::Runs | Feature::Updates => continue,
        };
        if !out.contains(&s) {
            out.push(s);
        }
    }
    if out.contains(&"write:repository") {
        out.retain(|s| *s != "read:repository");
    }
    if out.contains(&"write:issue") {
        out.retain(|s| *s != "read:issue");
    }
    out.sort_unstable();
    out.into_iter()
        .map(|s| {
            (
                s,
                if s.starts_with("write:") {
                    "Read and write"
                } else {
                    "Read-only"
                },
            )
        })
        .collect()
}

/// The Gitea and Forgejo hosts accounts are read for: gitea.com, codeberg.org and every host
/// overridden to `gitea`.
pub fn account_hosts(overrides: &std::collections::BTreeMap<String, ForgeKind>) -> Vec<String> {
    let mut hosts = vec![DEFAULT_HOST.to_string(), "codeberg.org".to_string()];
    for (h, k) in overrides {
        if *k == ForgeKind::Gitea && !hosts.contains(h) {
            hosts.push(h.clone());
        }
    }
    hosts
}

#[cfg(test)]
pub(crate) mod fake {
    //! A stand-in `tea` for tests: a script that records its arguments and `XDG_CONFIG_HOME`, and
    //! answers `tea <a> <b> ...` with `<a>-<b>.json` (`.err` fails with it on stderr). It never
    //! reaches a server.

    use std::path::{Path, PathBuf};

    pub struct FakeTea {
        pub dir: tempfile::TempDir,
        pub program: PathBuf,
    }

    impl FakeTea {
        pub fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            #[cfg(windows)]
            let program = {
                let p = dir.path().join("tea.cmd");
                std::fs::write(
                    &p,
                    "@echo off\r\n\
                     >>\"%~dp0args.txt\" echo %*\r\n\
                     >>\"%~dp0cfg.txt\" echo c%XDG_CONFIG_HOME%\r\n\
                     set \"k=%~1-%~2\"\r\n\
                     if not \"%~1\"==\"api\" goto answer\r\n\
                     :last\r\n\
                     if not \"%~2\"==\"\" (shift /1 & goto last)\r\n\
                     set \"p=%~1\"\r\n\
                     set \"p=%p:/=\\%\"\r\n\
                     for %%a in (\"%p%\") do set \"k=api-%%~nxa\"\r\n\
                     :answer\r\n\
                     if exist \"%~dp0%k%.err\" (\r\n\
                       type \"%~dp0%k%.err\" 1>&2\r\n\
                       exit /b 1\r\n\
                     )\r\n\
                     if exist \"%~dp0%k%.json\" type \"%~dp0%k%.json\"\r\n\
                     exit /b 0\r\n",
                )
                .unwrap();
                p
            };
            #[cfg(unix)]
            let program = {
                let p = dir.path().join("tea");
                std::fs::write(
                    &p,
                    "#!/bin/sh\n\
                     d=$(dirname \"$0\")\n\
                     echo \"$*\" >> \"$d/args.txt\"\n\
                     echo \"c$XDG_CONFIG_HOME\" >> \"$d/cfg.txt\"\n\
                     k=\"$1-$2\"\n\
                     if [ \"$1\" = api ]; then for l in \"$@\"; do :; done; k=\"api-${l##*/}\"; fi\n\
                     if [ -f \"$d/$k.err\" ]; then cat \"$d/$k.err\" >&2; exit 1; fi\n\
                     if [ -f \"$d/$k.json\" ]; then cat \"$d/$k.json\"; fi\n\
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

        pub fn fail(&self, cmd: &str, stderr: &str) {
            std::fs::write(self.dir.path().join(format!("{cmd}.err")), stderr).unwrap();
        }

        pub fn calls(&self) -> Vec<String> {
            read_lines(&self.dir.path().join("args.txt"))
        }

        pub fn config_dirs(&self) -> Vec<String> {
            read_lines(&self.dir.path().join("cfg.txt"))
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
    use super::fake::FakeTea;
    use super::*;
    use crate::git::Wait as _;

    fn tea(f: &FakeTea, log: &CommandLog) -> Tea {
        Tea::new(
            &f.program,
            f.dir.path(),
            log.clone(),
            Some("codeberg.org"),
            "o/r",
            None,
        )
    }

    #[test]
    fn reads_go_through_the_fake_with_the_hosts_login() {
        let log = CommandLog::default();
        let f = FakeTea::new();
        f.answer("login-list", include_str!("fixtures/login_list.json"));
        f.answer("pulls-list", include_str!("fixtures/pulls_list.json"));
        f.answer("issues-list", include_str!("fixtures/issues_list.json"));
        f.answer("releases-list", include_str!("fixtures/releases_list.json"));
        let t = tea(&f, &log);
        assert_eq!(t.change_requests().wait().unwrap().len(), 2);
        assert_eq!(t.change_request(9).wait().unwrap().state, state::MERGED);
        assert!(t.change_request(99).wait().is_err());
        assert_eq!(t.issues().wait().unwrap().len(), 1);
        assert_eq!(t.releases().wait().unwrap().len(), 2);
        assert!(
            t.checks(1).wait().unwrap().is_empty()
                && t.runs("main", "x").wait().unwrap().is_empty()
        );
        let calls = f.calls();
        assert_eq!(
            calls.iter().filter(|c| c.starts_with("login list")).count(),
            1
        );
        assert!(
            calls
                .iter()
                .skip(1)
                .all(|c| c.contains("--repo o/r --login codeberg.org"))
        );
        assert!(log.snapshot().iter().all(|e| e.background));
    }

    #[test]
    fn actions_preserve_typed_text_and_keep_unsupported_actions_refused() {
        let log = CommandLog::default();
        let f = FakeTea::new();
        let t = tea(&f, &log);
        let new = NewChangeRequest {
            head: "feat".into(),
            base: "main".into(),
            title: "Add it".into(),
            ..Default::default()
        };
        assert_eq!(t.create_change_request(&new).wait().unwrap(), "");
        let with_body = NewChangeRequest {
            body: "description words".into(),
            ..new.clone()
        };
        t.create_change_request(&with_body).wait().unwrap();
        t.merge(4, MergeMethod::Rebase, true).wait().unwrap();
        t.review(4, ReviewKind::Approve, "").wait().unwrap();
        t.review(4, ReviewKind::Approve, "looks good")
            .wait()
            .unwrap();
        t.review(4, ReviewKind::RequestChanges, "please fix")
            .wait()
            .unwrap();
        assert!(t.review(4, ReviewKind::RequestChanges, "").wait().is_err());
        t.comment(4, "hi").wait().unwrap();
        assert!(
            t.set_draft(4, true).wait().is_err(),
            "no pull request #4 in the fake"
        );
        assert!(t.default_branch().wait().is_err());
        t.checkout(4).wait().unwrap();
        let calls: Vec<_> = f
            .calls()
            .into_iter()
            .filter(|c| !c.starts_with("login list") && !c.starts_with("pulls list"))
            .collect();
        assert!(calls[0].starts_with("pulls create --head feat --base main --title"));
        assert!(calls[1].contains("--description") && calls[1].contains("description words"));
        assert!(calls[2].starts_with("pulls merge 4 --style rebase"));
        assert!(calls[3].starts_with("pulls approve --repo o/r -- 4"));
        assert!(calls[4].contains("looks good"));
        assert!(calls[5].starts_with("pulls reject") && calls[5].contains("please fix"));
        assert!(calls[6].starts_with("comment --repo o/r -- 4 hi"));
        assert!(calls[7].starts_with("pulls checkout 4"));
    }

    #[test]
    fn line_comments_are_reviews_through_tea_api() {
        let log = CommandLog::default();
        let f = FakeTea::new();
        let t = tea(&f, &log);
        f.answer(
            "api-reviews",
            r#"[{"id":3,"comments_count":1},{"id":4,"comments_count":0}]"#,
        );
        f.answer(
            "api-comments",
            r#"[{"id":31,"body":"Nit","user":{"login":"ann"},"path":"src/a.rs","position":4,"original_position":0,"html_url":"https://codeberg.org/o/r/pulls/9#issuecomment-31","created_at":"2026-12-01T10:00:00Z","pull_request_review_id":3}]"#,
        );
        let cs = t.review_comments(9).wait().unwrap();
        assert_eq!(cs.len(), 1, "a review with no comments is not read");
        assert_eq!((cs[0].path.as_str(), cs[0].line), ("src/a.rs", Some(4)));
        assert_eq!(cs[0].author.login, "ann");
        t.add_review_comment(
            9,
            &NewReviewComment {
                path: "src/a.rs".into(),
                start_line: 4,
                line: 4,
                body: "secret words".into(),
                commit: "abc".into(),
            },
        )
        .wait()
        .unwrap();
        assert!(
            t.reply_review_comment(9, &cs[0], "x").wait().is_err(),
            "no replies"
        );
        let calls: Vec<String> = f.calls().iter().map(|c| c.replace('"', "")).collect();
        let api: Vec<&String> = calls.iter().filter(|c| c.starts_with("api")).collect();
        assert!(api[0].ends_with("repos/o/r/pulls/9/reviews"));
        assert!(api[1].ends_with("repos/o/r/pulls/9/reviews/3/comments"));
        assert!(api[2].contains("-X POST -d @") && api[2].ends_with("repos/o/r/pulls/9/reviews"));
        assert!(!calls.iter().any(|c| c.contains("secret")));
        let v: serde_json::Value = serde_json::from_str(&model::review_body(&NewReviewComment {
            path: "p".into(),
            line: 2,
            body: "b".into(),
            commit: "c".into(),
            ..Default::default()
        }))
        .unwrap();
        assert_eq!(v["event"], "COMMENT");
        assert_eq!(v["comments"][0]["new_position"], 2);
    }

    #[test]
    fn availability_accounts_and_failures_in_teas_words() {
        let log = CommandLog::default();
        let f = FakeTea::new();
        let dir = f.dir.path();
        assert_eq!(
            availability_in(dir.join("nope"), dir, log.clone(), None, None).wait(),
            Availability::Missing
        );
        assert_eq!(
            availability_in(&f.program, dir, log.clone(), Some("codeberg.org"), None).wait(),
            Availability::SignedOut
        );
        f.answer("login-list", include_str!("fixtures/login_list.json"));
        assert_eq!(
            availability_in(&f.program, dir, log.clone(), Some("codeberg.org"), None).wait(),
            Availability::Ready {
                login: "me-reviewer".into()
            }
        );
        let mut o = std::collections::BTreeMap::new();
        o.insert("git.corp.example".to_string(), ForgeKind::Gitea);
        let hosts = account_hosts(&o);
        assert_eq!(hosts, ["gitea.com", "codeberg.org", "git.corp.example"]);
        let acc = list_accounts(&f.program, &log, None, &hosts).wait();
        let logins: Vec<_> = acc.iter().map(|a| a.login.as_str()).collect();
        assert_eq!(logins, ["me-reviewer", "me-at-work"]);
        let t = tea(&f, &log);
        f.fail("pulls-list", "Error: 401 Unauthorized");
        assert_eq!(
            problem(&t.change_requests().wait().unwrap_err()),
            Problem::SignedOut
        );
        let cfg = dir.join("acct");
        let own = Tea::new(&f.program, dir, log.clone(), None, "o/r", Some(&cfg));
        own.issues().wait().unwrap();
        assert_eq!(
            f.config_dirs().last().unwrap(),
            &format!("c{}", cfg.display())
        );
    }
}
