//! GitLab through the user's own `glab` only (plan `forges`, F3): no token is read or stored,
//! every command goes through [`Runner`] (logged), reads run in `Mode::Background`, actions in
//! `Mode::User`, and glab is told never to prompt. Reads use `--output json` or `glab api`
//! (`args`), parsed by the pure functions in [`model`] into the neutral types. A self-hosted
//! server is reached by its host (`GITLAB_HOST`, `--hostname`), chosen through the per-host
//! overrides (`gitlab.example.org=gitlab`).

pub mod args;
pub mod model;
pub mod permissions;

use crate::forge::pictures;

use std::path::{Path, PathBuf};

use crate::forge::types::*;
use crate::forge::{Availability, Forge, ForgeKind, Problem};
use crate::git::ops::MessageFile;
use crate::git::{CommandLog, GitError, Mode, Runner};

/// The host glab talks to when none is given.
pub const DEFAULT_HOST: &str = "gitlab.com";
/// glab's config-folder variable: one folder per app-managed account.
pub const CONFIG_DIR_ENV: &str = "GLAB_CONFIG_DIR";
/// The page where a personal access token is made, with the scopes the app needs ticked.
pub fn token_page_url(host: &str) -> String {
    format!(
        "https://{host}/-/user_settings/personal_access_tokens?name=Git-eze&scopes={}",
        permissions::DEFAULT_SCOPES.join(",")
    )
}

/// A runner for `glab` that never prompts or checks for updates, pointed at `host` and, when
/// given, at an app-managed account folder.
pub fn runner(
    program: impl Into<PathBuf>,
    dir: &Path,
    log: CommandLog,
    host: &str,
    config_dir: Option<&Path>,
) -> Runner {
    let mut r = Runner::new(program, dir, log);
    for (k, v) in [
        ("GLAB_NO_PROMPT", "1"),
        ("GLAB_CHECK_UPDATE", "false"),
        ("NO_COLOR", "1"),
        ("GITLAB_HOST", host),
    ] {
        r.env.push((k.into(), v.into()));
    }
    if let Some(c) = config_dir {
        r.env
            .push((CONFIG_DIR_ENV.into(), c.as_os_str().to_owned()));
    }
    r
}

/// Sorts a failed `glab` command (its messages are English; the runner sets `LC_ALL=C`).
pub fn problem(e: &GitError) -> Problem {
    match e {
        GitError::Spawn { .. } => Problem::Missing,
        GitError::Failed { stderr, .. } => {
            let low = stderr.to_ascii_lowercase();
            if low.contains("429")
                || low.contains("rate limit")
                || low.contains("too many requests")
            {
                Problem::RateLimited
            } else if low.contains("401")
                || low.contains("unauthorized")
                || low.contains("glab auth login")
                || low.contains("not authenticated")
                || low.contains("no token")
            {
                Problem::SignedOut
            } else {
                Problem::Other(stderr.clone())
            }
        }
        other => Problem::Other(other.to_string()),
    }
}

/// The user's `glab`, pointed at one project (`group/sub/name`) on one host.
#[derive(Clone)]
pub struct Gl {
    pub runner: Runner,
    pub repo: String,
    pub host: String,
}

impl Gl {
    pub fn new(
        program: impl Into<PathBuf>,
        dir: &Path,
        log: CommandLog,
        host: Option<&str>,
        repo: &str,
        config_dir: Option<&Path>,
    ) -> Self {
        let host = host.unwrap_or(DEFAULT_HOST).to_string();
        Self {
            runner: runner(program, dir, log, &host, config_dir),
            repo: repo.to_string(),
            host,
        }
    }

    async fn read(&self, args: Vec<String>) -> Result<Vec<u8>, GitError> {
        self.runner.run_async(args, Mode::Background).await
    }

    async fn act(&self, args: Vec<String>) -> Result<(), GitError> {
        self.runner.run_async(args, Mode::User).await.map(|_| ())
    }

    fn file(text: &str) -> Result<MessageFile, GitError> {
        MessageFile::new(text).map_err(|e| GitError::Other(e.to_string()))
    }
}

impl Forge for Gl {
    fn kind(&self) -> ForgeKind {
        ForgeKind::GitLab
    }

    fn change_requests(&self) -> crate::forge::ForgeFuture<'_, Vec<ChangeRequest>> {
        Box::pin(async move { model::parse_mr_list(&self.read(args::mr_list(&self.repo)).await?) })
    }

    fn change_request(&self, number: u64) -> crate::forge::ForgeFuture<'_, ChangeRequestDetail> {
        Box::pin(async move {
            let m = model::parse_mr_view(&self.read(args::mr_view(&self.repo, number)).await?)?;
            let a = model::parse_approvals(
                &self
                    .read(args::mr_approvals(&self.host, &self.repo, number))
                    .await?,
            )?;
            let c = model::parse_commits(
                &self
                    .read(args::mr_commits(&self.host, &self.repo, number))
                    .await?,
            )?;
            Ok(model::detail(m, &a, c))
        })
    }

    /// The jobs of the merge request's head pipeline; no pipeline (or no answer) is no checks.
    fn checks(&self, number: u64) -> crate::forge::ForgeFuture<'_, Vec<Check>> {
        Box::pin(async move {
            let out = self.read(args::mr_view(&self.repo, number)).await?;
            if out.iter().all(u8::is_ascii_whitespace) {
                return Ok(Vec::new());
            }
            let Some(p) = model::parse_mr_view(&out)?.head_pipeline else {
                return Ok(Vec::new());
            };
            model::parse_jobs(
                &self
                    .read(args::pipeline_jobs(&self.host, &self.repo, p.id))
                    .await?,
            )
        })
    }

    fn runs<'a>(
        &'a self,
        branch: &'a str,
        head: &'a str,
    ) -> crate::forge::ForgeFuture<'a, Vec<CheckRun>> {
        Box::pin(async move {
            model::parse_pipelines(
                &self.read(args::ci_list(&self.repo, branch, head)).await?,
                head,
            )
        })
    }

    fn issues(&self) -> crate::forge::ForgeFuture<'_, Vec<Issue>> {
        Box::pin(
            async move { model::parse_issues(&self.read(args::issue_list(&self.repo)).await?) },
        )
    }

    fn closed_issues(&self) -> crate::forge::ForgeFuture<'_, Vec<Issue>> {
        Box::pin(async move {
            model::parse_issues(&self.read(args::issue_list_closed(&self.repo)).await?)
        })
    }

    fn releases(&self) -> crate::forge::ForgeFuture<'_, Vec<Release>> {
        Box::pin(
            async move { model::parse_releases(&self.read(args::release_list(&self.repo)).await?) },
        )
    }

    fn default_branch(&self) -> crate::forge::ForgeFuture<'_, String> {
        Box::pin(async move {
            model::parse_default_branch(
                &self
                    .read(args::project_view(&self.host, &self.repo))
                    .await?,
            )
        })
    }

    /// Opens a merge request; returns its `web_url` from the API's answer.
    fn create_change_request<'a>(
        &'a self,
        new: &'a NewChangeRequest,
    ) -> crate::forge::ForgeFuture<'a, String> {
        Box::pin(async move {
            let body = Self::file(&new.body)?;
            let out = self
                .runner
                .run_async(
                    args::mr_create(&self.host, &self.repo, new, &body.path),
                    Mode::User,
                )
                .await?;
            #[derive(serde::Deserialize)]
            struct Made {
                web_url: String,
                #[serde(default)]
                iid: u64,
            }
            let made = serde_json::from_slice::<Made>(&out).ok();
            // The REST call takes people only as ids: they are added by name with glab after.
            if let Some(m) = made.as_ref().filter(|m| m.iid != 0) {
                let on = crate::forge::Item::ChangeRequest(m.iid);
                if !new.assignees.is_empty() {
                    let c = crate::forge::Change {
                        add: new.assignees.clone(),
                        remove: Vec::new(),
                    };
                    self.act(args::update(&self.repo, on, "assignee", &c))
                        .await?;
                }
                if !new.reviewers.is_empty() {
                    let c = crate::forge::Change {
                        add: new.reviewers.clone(),
                        remove: Vec::new(),
                    };
                    self.act(args::update(&self.repo, on, "reviewer", &c))
                        .await?;
                }
            }
            Ok(made.map(|m| m.web_url).unwrap_or_default())
        })
    }

    fn checkout(&self, number: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { self.act(args::mr_checkout(&self.repo, number)).await })
    }

    fn merge(
        &self,
        number: u64,
        method: MergeMethod,
        delete: bool,
    ) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            self.act(args::mr_merge(&self.repo, number, method, delete))
                .await
        })
    }

    fn set_draft(&self, number: u64, draft: bool) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { self.act(args::mr_draft(&self.repo, number, draft)).await })
    }

    fn comment<'a>(&'a self, number: u64, body: &'a str) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            let f = Self::file(body)?;
            self.act(args::mr_note(&self.host, &self.repo, number, &f.path))
                .await
        })
    }

    /// Approves (with the text as a comment, when given). GitLab has no "request changes" that
    /// glab can send, so that is refused with the reason; a comment is the way to ask.
    fn review<'a>(
        &'a self,
        number: u64,
        kind: ReviewKind,
        body: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            match kind {
                ReviewKind::Approve => {
                    self.act(args::mr_approve(&self.repo, number)).await?;
                    if !body.trim().is_empty() {
                        self.comment(number, body).await?;
                    }
                    Ok(())
                }
                ReviewKind::RequestChanges => Err(GitError::Other(
                    "GitLab cannot request changes from here: leave a comment instead".into(),
                )),
            }
        })
    }

    fn rerun_failed(&self, run_id: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            self.act(args::pipeline_retry(&self.host, &self.repo, run_id))
                .await
        })
    }

    fn timeline(
        &self,
        number: u64,
    ) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::TimelineItem>> {
        Box::pin(async move {
            model::parse_notes(
                &self
                    .read(args::mr_notes(&self.host, &self.repo, number))
                    .await?,
            )
        })
    }

    fn issue(&self, number: u64) -> crate::forge::ForgeFuture<'_, crate::forge::IssueDetail> {
        Box::pin(async move {
            let one = self
                .read(args::issue_view(&self.host, &self.repo, number))
                .await?;
            let notes = model::parse_notes(
                &self
                    .read(args::issue_notes(&self.host, &self.repo, number))
                    .await?,
            )?;
            model::parse_issue(&one, notes)
        })
    }

    fn issue_comment<'a>(
        &'a self,
        number: u64,
        body: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            let f = Self::file(body)?;
            self.act(args::issue_note(&self.host, &self.repo, number, &f.path))
                .await
        })
    }

    fn set_issue_state(&self, number: u64, open: bool) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            self.act(args::issue_state(&self.host, &self.repo, number, open))
                .await
        })
    }

    /// Title and description each reach GitLab from a file; returns the new issue's address.
    fn create_issue<'a>(
        &'a self,
        new: &'a crate::forge::NewIssue,
    ) -> crate::forge::ForgeFuture<'a, String> {
        Box::pin(async move {
            let (title, body) = (Self::file(&new.title)?, Self::file(&new.body)?);
            let out = self
                .runner
                .run_async(
                    args::issue_create(&self.host, &self.repo, &title.path, &body.path),
                    Mode::User,
                )
                .await?;
            if self.runner.dry_run {
                return Ok(String::new());
            }
            model::parse_web_url(&out)
        })
    }

    fn review_comments(&self, number: u64) -> crate::forge::ForgeFuture<'_, Vec<ReviewComment>> {
        Box::pin(async move {
            let out = self
                .read(args::mr_discussions(&self.host, &self.repo, number))
                .await?;
            if out.iter().all(u8::is_ascii_whitespace) {
                return Ok(Vec::new());
            }
            let web = self
                .read(args::mr_view(&self.repo, number))
                .await
                .ok()
                .and_then(|v| model::parse_mr_view(&v).ok())
                .map(|m| m.web_url)
                .unwrap_or_default();
            model::parse_discussions(&out, &web)
        })
    }

    /// A thread on the line, positioned with the merge request's `diff_refs`.
    fn add_review_comment<'a>(
        &'a self,
        number: u64,
        c: &'a NewReviewComment,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            let m = model::parse_mr_view(&self.read(args::mr_view(&self.repo, number)).await?)?;
            let refs = m.diff_refs.ok_or_else(|| {
                GitError::Other("GitLab did not say what this merge request's diff is".into())
            })?;
            let f = Self::file(&model::new_diff_note(c, &refs))?;
            self.act(args::mr_new_discussion(
                &self.host, &self.repo, number, &f.path,
            ))
            .await
        })
    }

    fn run_jobs(&self, run_id: u64) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::RunJob>> {
        Box::pin(async move {
            model::parse_run_jobs(
                &self
                    .read(args::pipeline_jobs_all(&self.host, &self.repo, run_id))
                    .await?,
            )
        })
    }

    fn owns_picture(&self, url: &str) -> bool {
        pictures::gitlab_upload_path(&self.host, &self.repo, url).is_some()
    }

    fn picture<'a>(&'a self, url: &'a str) -> crate::forge::ForgeFuture<'a, Vec<u8>> {
        Box::pin(async move {
            let path = pictures::gitlab_upload_path(&self.host, &self.repo, url)
                .ok_or_else(|| crate::forge::unsupported("this picture"))?;
            self.read(pictures::gitlab_args(&path)).await
        })
    }

    fn job_log(&self, _run_id: u64, job_id: u64) -> crate::forge::ForgeFuture<'_, Vec<u8>> {
        Box::pin(async move {
            self.read(args::job_trace(&self.host, &self.repo, job_id))
                .await
        })
    }

    fn cancel_run(&self, run_id: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            self.act(args::pipeline_cancel(&self.host, &self.repo, run_id))
                .await
        })
    }

    fn labels(&self) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::LabelInfo>> {
        Box::pin(async move {
            model::parse_labels(&self.read(args::label_list(&self.host, &self.repo)).await?)
        })
    }

    fn assignable_users(&self) -> crate::forge::ForgeFuture<'_, Vec<crate::forge::ForgeUser>> {
        Box::pin(async move {
            model::parse_members(&self.read(args::members(&self.host, &self.repo)).await?)
        })
    }

    fn set_labels<'a>(
        &'a self,
        on: crate::forge::Item,
        c: &'a crate::forge::Change,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move { self.act(args::update(&self.repo, on, "label", c)).await })
    }

    fn set_assignees<'a>(
        &'a self,
        on: crate::forge::Item,
        c: &'a crate::forge::Change,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move { self.act(args::update(&self.repo, on, "assignee", c)).await })
    }

    fn request_reviewers<'a>(
        &'a self,
        number: u64,
        c: &'a crate::forge::Change,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            self.act(args::update(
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
        Box::pin(async move { self.act(args::mr_state(&self.repo, number, open)).await })
    }

    fn edit_comment<'a>(
        &'a self,
        on: crate::forge::Item,
        id: &'a str,
        body: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
                return Err(GitError::Other(
                    "this comment cannot be edited from here".into(),
                ));
            }
            let f = Self::file(body)?;
            self.act(args::note_edit(&self.host, &self.repo, on, id, &f.path))
                .await
        })
    }

    /// Draft notes, then one publish (D4); the approval and summary follow.
    fn submit_review<'a>(
        &'a self,
        number: u64,
        r: &'a crate::forge::NewReview,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            if !r.comments.is_empty() {
                let m = model::parse_mr_view(&self.read(args::mr_view(&self.repo, number)).await?)?;
                let refs = m.diff_refs.ok_or_else(|| {
                    GitError::Other("GitLab did not say what this merge request's diff is".into())
                })?;
                for c in &r.comments {
                    let f = Self::file(&model::new_draft_note(c, &refs))?;
                    self.act(args::mr_draft_note(&self.host, &self.repo, number, &f.path))
                        .await?;
                }
                self.act(args::mr_publish_drafts(&self.host, &self.repo, number))
                    .await?;
            }
            match r.verdict {
                Some(kind) => self.review(number, kind, &r.body).await,
                None if !r.body.trim().is_empty() => self.comment(number, &r.body).await,
                None => Ok(()),
            }
        })
    }

    fn reply_review_comment<'a>(
        &'a self,
        number: u64,
        to: &'a ReviewComment,
        body: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            if to.thread.is_empty() {
                return Err(GitError::Other("this comment has no GitLab thread".into()));
            }
            let f = Self::file(body)?;
            self.act(args::mr_reply(
                &self.host, &self.repo, number, &to.thread, &f.path,
            ))
            .await
        })
    }

    fn problem(&self, e: &GitError) -> Problem {
        problem(e)
    }
}

/// Whether GitLab features can work: glab must start and be signed in to `host` (in
/// `config_dir` when given). Reads only (`glab api user`).
pub async fn availability_in(
    program: impl Into<PathBuf>,
    dir: &Path,
    log: CommandLog,
    host: Option<&str>,
    config_dir: Option<&Path>,
) -> Availability {
    let host = host.unwrap_or(DEFAULT_HOST);
    // glab's keyring entry is per host, shared by every config folder: an app folder never
    // signed in to this host would still read it. Such a folder is signed out, and glab is not
    // asked.
    if let Some(c) = config_dir
        && !folder_has_host(c, host)
    {
        return Availability::SignedOut;
    }
    let r = runner(program, dir, log, host, config_dir);
    match r.run_async(args::user(host), Mode::Background).await {
        Err(GitError::Spawn { .. }) => Availability::Missing,
        Err(_) => Availability::SignedOut,
        Ok(out) => match model::parse_user(&out) {
            Ok(login) => Availability::Ready { login },
            Err(_) => Availability::SignedOut,
        },
    }
}

/// Whether glab starts (`glab --version`).
pub async fn found(program: &Path, log: &CommandLog) -> bool {
    let r = runner(
        program,
        &std::env::temp_dir(),
        log.clone(),
        DEFAULT_HOST,
        None,
    );
    r.run_async(["--version"], Mode::Background).await.is_ok()
}

/// Signs glab in, in `config_dir`, with a pasted token handed over on standard input and wiped.
pub async fn paste_login(
    program: &Path,
    log: &CommandLog,
    config_dir: &Path,
    host: Option<&str>,
    token: String,
) -> Result<(), GitError> {
    let mut line = token.trim().to_string();
    drop(token);
    if line.is_empty() {
        return Err(GitError::Other("empty token".into()));
    }
    line.push('\n');
    std::fs::create_dir_all(config_dir).map_err(|e| GitError::Other(e.to_string()))?;
    let host = host.unwrap_or(DEFAULT_HOST);
    let r = runner(
        program,
        &std::env::temp_dir(),
        log.clone(),
        host,
        Some(config_dir),
    );
    // glab keeps the token in the system keyring (one per host), never in a file the app asked for.
    let out = r
        .run_with_input_async(args::paste_login(host), Mode::User, Some(line.as_bytes()))
        .await;
    // Overwrite the copy before it is freed.
    let mut bytes = line.into_bytes();
    bytes.iter_mut().for_each(|b| *b = 0);
    std::hint::black_box(&bytes);
    out.map(|_| ())
}

/// Who `glab` is signed in as on `host`, in `config_dir`.
pub async fn signed_in_login(
    program: &Path,
    log: &CommandLog,
    config_dir: Option<&Path>,
    host: Option<&str>,
) -> Option<String> {
    match availability_in(
        program,
        &std::env::temp_dir(),
        log.clone(),
        host,
        config_dir,
    )
    .await
    {
        Availability::Ready { login } => Some(login),
        _ => None,
    }
}

/// Whether glab's config file in `config_dir` lists `host` under `hosts:` (signed in there,
/// its token in the keyring or the file).
pub fn folder_has_host(config_dir: &Path, host: &str) -> bool {
    std::fs::read_to_string(config_dir.join("config.yml"))
        .is_ok_and(|text| config_has_host(&text, host))
}

/// [`folder_has_host`] on the file's text (pure).
pub fn config_has_host(text: &str, host: &str) -> bool {
    let unquote = |s: &str| s.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut in_hosts: Option<usize> = None;
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let ind = indent(line);
        if let Some(h) = in_hosts
            && ind <= h
        {
            in_hosts = None;
        }
        if t == "hosts:" {
            in_hosts = Some(ind);
        } else if in_hosts.is_some_and(|h| ind > h)
            && let Some(name) = t.strip_suffix(':')
            && unquote(name).eq_ignore_ascii_case(host)
        {
            return true;
        }
    }
    false
}

/// The GitLab hosts accounts are read for: gitlab.com and every host overridden to GitLab.
pub fn account_hosts(overrides: &std::collections::BTreeMap<String, ForgeKind>) -> Vec<String> {
    let mut hosts = vec![DEFAULT_HOST.to_string()];
    hosts.extend(
        overrides
            .iter()
            .filter(|(_, k)| **k == ForgeKind::GitLab)
            .map(|(h, _)| h.clone())
            .filter(|h| h != DEFAULT_HOST),
    );
    hosts
}

/// Every GitLab account glab is signed in to, for each of `hosts`, across the user's own glab
/// config and the app's folders (`forge-accounts/gitlab/<n>`). Logins only.
pub async fn list_accounts(
    program: &Path,
    log: &CommandLog,
    data_dir: Option<&Path>,
    hosts: &[String],
) -> Vec<crate::forge::github::accounts::Account> {
    let mut dirs: Vec<Option<PathBuf>> = vec![None];
    if let Some(d) = data_dir {
        dirs.extend(
            crate::forge::accounts::managed_dirs(d, ForgeKind::GitLab)
                .into_iter()
                .map(Some),
        );
    }
    let mut out = Vec::new();
    for host in hosts {
        for dir in &dirs {
            if let Some(login) = signed_in_login(program, log, dir.as_deref(), Some(host)).await {
                out.push(crate::forge::github::accounts::Account {
                    kind: ForgeKind::GitLab,
                    login,
                    host: (host != DEFAULT_HOST).then(|| host.clone()),
                    config_dir: dir.clone(),
                });
            }
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod fake {
    //! A stand-in `glab` for tests: a script that records its arguments, `GLAB_CONFIG_DIR` and
    //! `GITLAB_HOST`, and answers `glab <a> <b> ...` with `<a>-<b>.json`, or a `glab api
    //! --hostname <h> <path>` GET with `api-<last path segment>.json` (`.err` fails with it on
    //! stderr). It never reaches GitLab.

    use std::path::{Path, PathBuf};

    pub struct FakeGlab {
        pub dir: tempfile::TempDir,
        pub program: PathBuf,
    }

    impl FakeGlab {
        pub fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            #[cfg(windows)]
            let program = {
                let p = dir.path().join("glab.cmd");
                std::fs::write(
                    &p,
                    "@echo off\r\n\
                     >>\"%~dp0args.txt\" echo %*\r\n\
                     >>\"%~dp0cfg.txt\" echo c%GLAB_CONFIG_DIR%\r\n\
                     >>\"%~dp0host.txt\" echo h%GITLAB_HOST%\r\n\
                     if not \"%1\"==\"api\" goto cmd\r\n\
                     if not \"%2\"==\"--hostname\" goto cmd\r\n\
                     set \"p=%~4\"\r\n\
                     set \"p=%p:/=\\%\"\r\n\
                     for %%a in (\"%p%\") do set \"k=api-%%~nxa\"\r\n\
                     goto answer\r\n\
                     :cmd\r\n\
                     set \"k=%1-%2\"\r\n\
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
                let p = dir.path().join("glab");
                std::fs::write(
                    &p,
                    "#!/bin/sh\n\
                     d=$(dirname \"$0\")\n\
                     echo \"$*\" >> \"$d/args.txt\"\n\
                     echo \"c$GLAB_CONFIG_DIR\" >> \"$d/cfg.txt\"\n\
                     echo \"h$GITLAB_HOST\" >> \"$d/host.txt\"\n\
                     if [ \"$1\" = api ] && [ \"$2\" = --hostname ]; then p=\"$4\"; k=\"api-${p##*/}\"; else k=\"$1-$2\"; fi\n\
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

        pub fn hosts(&self) -> Vec<String> {
            read_lines(&self.dir.path().join("host.txt"))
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
    use super::fake::FakeGlab;
    use super::*;
    use crate::git::Wait as _;

    fn gl(f: &FakeGlab, log: &CommandLog, host: Option<&str>) -> Gl {
        Gl::new(&f.program, f.dir.path(), log.clone(), host, "g/p", None)
    }

    #[test]
    fn reads_go_through_the_fake_and_are_parsed() {
        let log = CommandLog::default();
        let f = FakeGlab::new();
        let g = gl(&f, &log, None);
        f.answer("mr-list", include_str!("fixtures/mr_list.json"));
        f.answer("mr-view", include_str!("fixtures/mr_view.json"));
        f.answer("api-approvals", include_str!("fixtures/approvals.json"));
        f.answer("api-commits", include_str!("fixtures/commits.json"));
        f.answer("api-jobs", include_str!("fixtures/jobs.json"));
        f.answer("ci-list", include_str!("fixtures/ci_list.json"));
        f.answer("issue-list", include_str!("fixtures/issue_list.json"));
        f.answer("release-list", include_str!("fixtures/release_list.json"));
        assert_eq!(g.change_requests().wait().unwrap().len(), 2);
        let d = g.change_request(42).wait().unwrap();
        assert_eq!(d.review_decision, review::REVIEW_REQUIRED);
        assert_eq!(d.commits.len(), 1);
        assert_eq!(g.checks(42).wait().unwrap().len(), 3);
        let head = "1111111111111111111111111111111111111111";
        assert_eq!(g.runs("feature/parser", head).wait().unwrap().len(), 1);
        assert_eq!(g.issues().wait().unwrap().len(), 1);
        assert_eq!(g.releases().wait().unwrap().len(), 2);
        assert!(f.calls()[0].starts_with("mr list -R g/p"));
        assert!(log.snapshot().iter().all(|e| e.background));
        assert!(f.hosts().iter().all(|h| h == "hgitlab.com"));
    }

    #[test]
    fn a_self_hosted_server_and_an_account_folder_reach_every_call() {
        let log = CommandLog::default();
        let f = FakeGlab::new();
        let cfg = f.dir.path().join("acct");
        let g = Gl::new(
            &f.program,
            f.dir.path(),
            log.clone(),
            Some("gitlab.example.org"),
            "g/sub/p",
            Some(&cfg),
        );
        g.issues().wait().unwrap();
        g.default_branch().wait().unwrap_err(); // no answer: not JSON
        assert!(f.hosts().iter().all(|h| h == "hgitlab.example.org"));
        let want = format!("c{}", cfg.display());
        assert!(f.config_dirs().iter().all(|c| *c == want));
        assert!(f.calls()[1].contains("--hostname gitlab.example.org"));
    }

    #[test]
    fn actions_run_as_user_actions_with_files_for_text() {
        let log = CommandLog::default();
        let f = FakeGlab::new();
        let g = gl(&f, &log, None);
        let url = g
            .create_change_request(&NewChangeRequest {
                head: "feat".into(),
                base: "main".into(),
                title: "Add it".into(),
                body: "line 1\nline 2".into(),
                ..Default::default()
            })
            .wait()
            .unwrap();
        assert_eq!(url, "", "no answer, no URL");
        g.merge(4, MergeMethod::Rebase, false).wait().unwrap();
        g.set_draft(4, true).wait().unwrap();
        g.comment(4, "hi").wait().unwrap();
        g.review(4, ReviewKind::Approve, "").wait().unwrap();
        assert!(
            g.review(4, ReviewKind::RequestChanges, "no")
                .wait()
                .is_err()
        );
        g.checkout(4).wait().unwrap();
        g.rerun_failed(5000).wait().unwrap();
        let calls = f.calls();
        assert!(
            calls[0].contains("projects/g%2Fp/merge_requests")
                && calls[0].contains("description=@")
        );
        assert!(!calls.iter().any(|c| c.contains("line 1")));
        assert_eq!(calls[1], "mr merge 4 -R g/p --yes --rebase");
        assert_eq!(calls[2], "mr update 4 -R g/p --draft");
        assert!(calls[3].contains("/notes") && calls[3].contains("body=@"));
        assert_eq!(calls[4], "mr approve 4 -R g/p");
        assert_eq!(calls[5], "mr checkout 4 -R g/p");
        assert!(
            calls[6]
                .trim_end_matches('"')
                .ends_with("projects/g%2Fp/pipelines/5000/retry"),
            "{calls:?}"
        );
        assert!(log.snapshot().iter().all(|e| !e.background));
    }

    #[test]
    fn line_comments_and_replies_go_through_discussions() {
        let log = CommandLog::default();
        let f = FakeGlab::new();
        let g = gl(&f, &log, None);
        f.answer("api-discussions", include_str!("fixtures/discussions.json"));
        f.answer("mr-view", include_str!("fixtures/mr_view.json"));
        let cs = g.review_comments(42).wait().unwrap();
        assert_eq!(
            cs.len(),
            2,
            "the plain comment thread and system notes are left out"
        );
        assert_eq!((cs[0].path.as_str(), cs[0].line), ("src/a.rs", Some(4)));
        assert_eq!(cs[0].author.login, "ann");
        assert_eq!(cs[1].in_reply_to, Some(101));
        assert_eq!(cs[1].thread, "6a9c1750b37d513a43987b574953fceb50b03ce7");
        assert!(cs[0].url.ends_with("#note_101"));
        g.add_review_comment(
            42,
            &NewReviewComment {
                path: "src/a.rs".into(),
                start_line: 5,
                line: 5,
                body: "secret words".into(),
                commit: String::new(),
            },
        )
        .wait()
        .unwrap();
        g.reply_review_comment(42, &cs[1], "more secret")
            .wait()
            .unwrap();
        assert!(
            g.reply_review_comment(42, &ReviewComment::default(), "x")
                .wait()
                .is_err()
        );
        let calls: Vec<String> = f.calls().iter().map(|c| c.replace('"', "")).collect();
        assert!(calls[0].ends_with("projects/g%2Fp/merge_requests/42/discussions --paginate"));
        let post = calls.iter().find(|c| c.contains("--input")).unwrap();
        assert!(post.contains("-X POST projects/g%2Fp/merge_requests/42/discussions"));
        let reply = calls.last().unwrap();
        assert!(
            reply.contains("discussions/6a9c1750b37d513a43987b574953fceb50b03ce7/notes -F body=@")
        );
        assert!(!calls.iter().any(|c| c.contains("secret")));
        let body = model::new_diff_note(
            &NewReviewComment {
                path: "p".into(),
                line: 3,
                body: "b".into(),
                ..Default::default()
            },
            &model::DiffRefs {
                base_sha: "b".into(),
                head_sha: "h".into(),
                start_sha: "s".into(),
            },
        );
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["position"]["head_sha"], "h");
        assert_eq!(v["position"]["new_line"], 3);
        assert_eq!(v["position"]["position_type"], "text");
    }

    #[test]
    fn availability_and_failures_are_sorted_in_glabs_words() {
        let log = CommandLog::default();
        let f = FakeGlab::new();
        let dir = f.dir.path();
        assert_eq!(
            availability_in(dir.join("nope"), dir, log.clone(), None, None).wait(),
            Availability::Missing
        );
        assert_eq!(
            availability_in(&f.program, dir, log.clone(), None, None).wait(),
            Availability::SignedOut
        );
        f.answer("api-user", include_str!("fixtures/user.json"));
        assert_eq!(
            availability_in(&f.program, dir, log.clone(), None, None).wait(),
            Availability::Ready {
                login: "me-reviewer".into()
            }
        );
        let g = gl(&f, &log, None);
        f.fail("mr-list", "ERROR: 401 Unauthorized");
        assert_eq!(
            problem(&g.change_requests().wait().unwrap_err()),
            Problem::SignedOut
        );
        f.fail("issue-list", "ERROR: 429 Too Many Requests");
        assert_eq!(
            problem(&g.issues().wait().unwrap_err()),
            Problem::RateLimited
        );
        f.fail("mr-merge", "ERROR: merge request is not mergeable");
        assert!(matches!(
            g.problem(&g.merge(1, MergeMethod::Merge, false).wait().unwrap_err()),
            Problem::Other(_)
        ));
    }

    #[test]
    fn the_token_page_names_the_host_and_scopes() {
        let u = token_page_url("gitlab.example.org");
        assert!(
            u.starts_with("https://gitlab.example.org/-/user_settings/personal_access_tokens?")
        );
        assert!(u.contains("scopes=api,read_user,write_repository"));
    }

    #[test]
    fn a_folder_never_signed_in_to_the_host_is_signed_out() {
        let file = "git_protocol: https\nhosts:\n  gitlab.com:\n    api_host: gitlab.com\n    token: \"\"\n    use_keyring: true\n";
        assert!(config_has_host(file, "gitlab.com"), "keyring sign-in");
        assert!(!config_has_host(file, "other.org"));
        assert!(
            !config_has_host("gitlab.com:\n  token: x\n", "gitlab.com"),
            "not under hosts"
        );
        // An app folder never signed in to the host is signed out without asking glab (whose
        // keyring is shared).
        let log = CommandLog::default();
        let f = FakeGlab::new();
        f.answer("api-user", include_str!("fixtures/user.json"));
        let cfg = f.dir.path().join("acct");
        std::fs::create_dir_all(&cfg).unwrap();
        assert_eq!(
            availability_in(&f.program, f.dir.path(), log.clone(), None, Some(&cfg)).wait(),
            Availability::SignedOut
        );
        assert!(f.calls().is_empty());
        std::fs::write(cfg.join("config.yml"), file).unwrap();
        assert!(matches!(
            availability_in(&f.program, f.dir.path(), log.clone(), None, Some(&cfg)).wait(),
            Availability::Ready { .. }
        ));
        let mut o = std::collections::BTreeMap::new();
        o.insert("gitlab.example.org".to_string(), ForgeKind::GitLab);
        o.insert("ghe.example.org".to_string(), ForgeKind::GitHub);
        assert_eq!(account_hosts(&o), ["gitlab.com", "gitlab.example.org"]);
    }
}
