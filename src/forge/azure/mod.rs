//! Azure DevOps through the user's own `az` (with its `azure-devops` extension) only (plan
//! `forges`, F6): no token is read or stored by the app, every command goes through [`Runner`]
//! (logged), reads run in `Mode::Background` with `--output json`, actions in `Mode::User`, and
//! text a user typed reaches Azure DevOps in a JSON file (`az devops invoke --in-file`).
//! Pull requests are `az repos pr`, their checks the pull request's policy evaluations (builds
//! among them), runs `az pipelines runs`, issues the project's open work items (`az boards
//! query`). Releases, and re-running failed jobs, have no `az` command with machine output: off
//! in the capabilities.

pub mod args;
pub mod model;
pub mod permissions;

use std::path::{Path, PathBuf};

use args::AzRepo;

use crate::forge::types::*;
use crate::forge::{Availability, Forge, ForgeKind, Problem};
use crate::git::ops::MessageFile;
use crate::git::{CommandLog, GitError, Mode, Runner};

/// The service's host.
pub const DEFAULT_HOST: &str = "dev.azure.com";
/// az's config-folder variable: one folder per app-managed account.
pub const CONFIG_DIR_ENV: &str = "AZURE_CONFIG_DIR";

/// The page where a personal access token is made, for the organisation at `org_url`.
pub fn token_page_url(org_url: &str) -> String {
    format!("{}/_usersSettings/tokens", org_url.trim_end_matches('/'))
}

/// A runner for `az` that never prompts, installs nothing on its own and sends no telemetry,
/// pointed (when given) at an app-managed account folder.
pub fn runner(
    program: impl Into<PathBuf>,
    dir: &Path,
    log: CommandLog,
    config_dir: Option<&Path>,
) -> Runner {
    let mut r = Runner::new(program, dir, log);
    for (k, v) in [
        ("AZURE_CORE_ONLY_SHOW_ERRORS", "true"),
        ("AZURE_CORE_NO_COLOR", "true"),
        ("AZURE_CORE_COLLECT_TELEMETRY", "false"),
        ("AZURE_CORE_SURVEY_MESSAGE", "false"),
        ("AZURE_EXTENSION_USE_DYNAMIC_INSTALL", "no"),
    ] {
        r.env.push((k.into(), v.into()));
    }
    if let Some(c) = config_dir {
        r.env
            .push((CONFIG_DIR_ENV.into(), c.as_os_str().to_owned()));
    }
    r
}

/// Sorts a failed `az` command (its messages are English; the runner sets `LC_ALL=C`).
pub fn problem(e: &GitError) -> Problem {
    match e {
        GitError::Spawn { .. } => Problem::Missing,
        GitError::Failed { stderr, .. } => {
            let low = stderr.to_ascii_lowercase();
            if low.contains("429") || low.contains("rate limit") || low.contains("tf400733") {
                Problem::RateLimited
            } else if low.contains("401")
                || low.contains("unauthorized")
                || low.contains("tf400813")
                || low.contains("az devops login")
                || low.contains("az login")
                || low.contains("before you can run azure devops commands")
            {
                Problem::SignedOut
            } else {
                Problem::Other(stderr.clone())
            }
        }
        other => Problem::Other(other.to_string()),
    }
}

/// The user's `az`, pointed at one repository of one organisation and project.
#[derive(Clone)]
pub struct Az {
    pub runner: Runner,
    pub repo: Option<AzRepo>,
}

impl Az {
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
            repo: AzRepo::new(host, repo),
        }
    }

    fn repo(&self) -> Result<&AzRepo, GitError> {
        self.repo.as_ref().ok_or_else(|| {
            GitError::Other("not an Azure DevOps repository (organisation/project/name)".into())
        })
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

    async fn vote(&self, number: u64, vote: &str, body: &str) -> Result<(), GitError> {
        self.act(args::pr_vote(self.repo()?, number, vote)).await?;
        if !body.trim().is_empty() {
            self.comment(number, body).await?;
        }
        Ok(())
    }
}

impl Forge for Az {
    fn kind(&self) -> ForgeKind {
        ForgeKind::AzureDevOps
    }

    fn change_requests(&self) -> crate::forge::ForgeFuture<'_, Vec<ChangeRequest>> {
        Box::pin(async move {
            let r = self.repo()?;
            model::parse_pr_list(&self.read(args::pr_list(r)).await?, r)
        })
    }

    fn change_request(&self, number: u64) -> crate::forge::ForgeFuture<'_, ChangeRequestDetail> {
        Box::pin(async move {
            let r = self.repo()?;
            let p = model::parse_pr_show(&self.read(args::pr_show(r, number)).await?)?;
            let c = model::parse_commits(&self.read(args::pr_commits(r, number)).await?)?;
            Ok(model::detail(p, c, r))
        })
    }

    /// The pull request's policy evaluations; none (or no answer) is no checks.
    fn checks(&self, number: u64) -> crate::forge::ForgeFuture<'_, Vec<Check>> {
        Box::pin(async move {
            let r = self.repo()?;
            model::parse_policies(&self.read(args::pr_policies(r, number)).await?, r)
        })
    }

    fn runs<'a>(
        &'a self,
        branch: &'a str,
        head: &'a str,
    ) -> crate::forge::ForgeFuture<'a, Vec<CheckRun>> {
        Box::pin(async move {
            let r = self.repo()?;
            model::parse_runs(&self.read(args::runs_list(r, branch)).await?, head, r)
        })
    }

    fn issues(&self) -> crate::forge::ForgeFuture<'_, Vec<Issue>> {
        Box::pin(async move {
            let r = self.repo()?;
            model::parse_work_items(&self.read(args::work_items(r)).await?, r)
        })
    }

    /// Azure DevOps has no releases of a repository that `az` lists as JSON.
    fn releases(&self) -> crate::forge::ForgeFuture<'_, Vec<Release>> {
        Box::pin(async move { Ok(Vec::new()) })
    }

    fn default_branch(&self) -> crate::forge::ForgeFuture<'_, String> {
        Box::pin(async move {
            model::parse_default_branch(&self.read(args::repo_show(self.repo()?)).await?)
        })
    }

    /// Opens a pull request from a JSON body file; returns its page.
    fn create_change_request<'a>(
        &'a self,
        new: &'a NewChangeRequest,
    ) -> crate::forge::ForgeFuture<'a, String> {
        Box::pin(async move {
            let r = self.repo()?;
            let body = Self::file(&model::create_body(new))?;
            let out = self
                .runner
                .run_async(args::pr_create(r, &body.path), Mode::User)
                .await?;
            let id = model::parse_created(&out);
            // The REST body takes reviewers only as ids: they are added by name after.
            if let Some(id) = id.filter(|_| !new.reviewers.is_empty()) {
                self.act(args::pr_reviewers_add(r, id, &new.reviewers))
                    .await?;
            }
            Ok(id.map(|id| r.pr_web_url(id)).unwrap_or_default())
        })
    }

    fn checkout(&self, number: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            self.repo()?;
            self.act(args::pr_checkout(number)).await
        })
    }

    /// Completes the pull request as a merge or a squash. Azure DevOps' rebase completion has no
    /// `az` flag, so a rebase is refused with the reason.
    fn merge(
        &self,
        number: u64,
        method: MergeMethod,
        delete: bool,
    ) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            if method == MergeMethod::Rebase {
                return Err(GitError::Other(
                    "Azure DevOps merges or squashes from here; rebase on its website".into(),
                ));
            }
            self.act(args::pr_complete(self.repo()?, number, method, delete))
                .await
        })
    }

    fn set_draft(&self, number: u64, draft: bool) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { self.act(args::pr_draft(self.repo()?, number, draft)).await })
    }

    fn comment<'a>(&'a self, number: u64, body: &'a str) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            let f = Self::file(&model::comment_body(body))?;
            self.act(args::pr_thread(self.repo()?, number, &f.path))
                .await
        })
    }

    fn review_comments(&self, number: u64) -> crate::forge::ForgeFuture<'_, Vec<ReviewComment>> {
        Box::pin(async move {
            let r = self.repo()?;
            model::parse_threads(&self.read(args::pr_threads(r, number)).await?, r, number)
        })
    }

    /// A new thread anchored on the lines of the new version.
    fn add_review_comment<'a>(
        &'a self,
        number: u64,
        c: &'a NewReviewComment,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            let f = Self::file(&model::line_thread_body(c))?;
            self.act(args::pr_thread(self.repo()?, number, &f.path))
                .await
        })
    }

    /// Answers under the thread's first comment.
    fn reply_review_comment<'a>(
        &'a self,
        number: u64,
        to: &'a ReviewComment,
        body: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            if to.thread.is_empty() {
                return Err(GitError::Other(
                    "this comment has no Azure DevOps thread".into(),
                ));
            }
            let f = Self::file(&model::reply_body(body, 1))?;
            self.act(args::pr_thread_reply(
                self.repo()?,
                number,
                &to.thread,
                &f.path,
            ))
            .await
        })
    }

    /// Approve is the `approve` vote; "request changes" is `wait-for-author`. Text goes as a
    /// comment.
    fn review<'a>(
        &'a self,
        number: u64,
        kind: ReviewKind,
        body: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            match kind {
                ReviewKind::Approve => self.vote(number, "approve", body).await,
                ReviewKind::RequestChanges => self.vote(number, "wait-for-author", body).await,
            }
        })
    }

    fn rerun_failed(&self, _run_id: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            Err(GitError::Other(
                "Azure DevOps cannot re-run failed jobs from here: use its website".into(),
            ))
        })
    }

    fn problem(&self, e: &GitError) -> Problem {
        problem(e)
    }
}

/// The organisation URL of a remote (`host`, `org/project/repo`), for sign-in and accounts.
pub fn org_url_of(host: Option<&str>, repo: &str) -> Option<String> {
    AzRepo::new(host, repo).map(|r| r.org_url)
}

/// Whether Azure DevOps features can work: az must start and be signed in to the organisation
/// (in `config_dir` when given). Reads only (`connectionData`).
pub async fn availability_in(
    program: impl Into<PathBuf>,
    dir: &Path,
    log: CommandLog,
    org_url: &str,
    config_dir: Option<&Path>,
) -> Availability {
    let r = runner(program, dir, log, config_dir);
    match r
        .run_async(args::connection_data(org_url), Mode::Background)
        .await
    {
        Err(GitError::Spawn { .. }) => Availability::Missing,
        Err(_) => Availability::SignedOut,
        Ok(out) => match model::parse_connection(&out) {
            Ok(login) => Availability::Ready { login },
            Err(_) => Availability::SignedOut,
        },
    }
}

/// Whether az starts (`az --version`).
pub async fn found(program: &Path, log: &CommandLog) -> bool {
    runner(program, &std::env::temp_dir(), log.clone(), None)
        .run_async(["--version"], Mode::Background)
        .await
        .is_ok()
}

/// Signs az in to the organisation at `org_url`, in `config_dir`, with a pasted personal access
/// token handed over on standard input (`az devops login`) and wiped.
pub async fn paste_login(
    program: &Path,
    log: &CommandLog,
    config_dir: &Path,
    org_url: &str,
    token: String,
) -> Result<(), GitError> {
    let mut line = token.trim().to_string();
    drop(token);
    if line.is_empty() {
        return Err(GitError::Other("empty token".into()));
    }
    line.push('\n');
    std::fs::create_dir_all(config_dir).map_err(|e| GitError::Other(e.to_string()))?;
    let r = runner(
        program,
        &std::env::temp_dir(),
        log.clone(),
        Some(config_dir),
    );
    let out = r
        .run_with_input_async(
            args::paste_login(org_url),
            Mode::User,
            Some(line.as_bytes()),
        )
        .await;
    let mut bytes = line.into_bytes();
    bytes.iter_mut().for_each(|b| *b = 0);
    std::hint::black_box(&bytes);
    out.map(|_| ())
}

/// Who `az` is signed in as for the organisation at `org_url`, in `config_dir`.
pub async fn signed_in_login(
    program: &Path,
    log: &CommandLog,
    config_dir: Option<&Path>,
    org_url: &str,
) -> Option<String> {
    match availability_in(
        program,
        &std::env::temp_dir(),
        log.clone(),
        org_url,
        config_dir,
    )
    .await
    {
        Availability::Ready { login } => Some(login),
        _ => None,
    }
}

/// The organisations accounts are read for: those of the remotes overridden to Azure DevOps
/// are not known from settings alone, so the open repositories' organisations are passed in.
pub async fn list_accounts(
    program: &Path,
    log: &CommandLog,
    data_dir: Option<&Path>,
    orgs: &[String],
) -> Vec<crate::forge::github::accounts::Account> {
    let mut dirs: Vec<Option<PathBuf>> = vec![None];
    if let Some(d) = data_dir {
        dirs.extend(
            crate::forge::accounts::managed_dirs(d, ForgeKind::AzureDevOps)
                .into_iter()
                .map(Some),
        );
    }
    let mut out = Vec::new();
    for org in orgs {
        for dir in &dirs {
            if let Some(login) = signed_in_login(program, log, dir.as_deref(), org).await {
                out.push(crate::forge::github::accounts::Account {
                    kind: ForgeKind::AzureDevOps,
                    login,
                    host: Some(org.clone()),
                    config_dir: dir.clone(),
                });
            }
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod fake {
    //! A stand-in `az` for tests: a script that records its arguments and `AZURE_CONFIG_DIR`, and
    //! answers `az devops invoke --area a --resource r ...` with `invoke-<r>.json`, any other
    //! `az <a> <b> <c> ...` with `<a>-<b>-<c>.json` (`.err` fails with it on stderr). It never
    //! reaches Azure DevOps.

    use std::path::{Path, PathBuf};

    pub struct FakeAz {
        pub dir: tempfile::TempDir,
        pub program: PathBuf,
    }

    impl FakeAz {
        pub fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            #[cfg(windows)]
            let program = {
                let p = dir.path().join("az.cmd");
                std::fs::write(
                    &p,
                    "@echo off\r\n\
                     >>\"%~dp0args.txt\" echo %*\r\n\
                     >>\"%~dp0cfg.txt\" echo c%AZURE_CONFIG_DIR%\r\n\
                     set \"k=%~1-%~2-%~3\"\r\n\
                     if \"%~1 %~2\"==\"devops invoke\" set \"k=invoke-%~6\"\r\n\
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
                let p = dir.path().join("az");
                std::fs::write(
                    &p,
                    "#!/bin/sh\n\
                     d=$(dirname \"$0\")\n\
                     echo \"$*\" >> \"$d/args.txt\"\n\
                     echo \"c$AZURE_CONFIG_DIR\" >> \"$d/cfg.txt\"\n\
                     k=\"$1-$2-$3\"\n\
                     if [ \"$1 $2\" = \"devops invoke\" ]; then k=\"invoke-$6\"; fi\n\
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
    use super::fake::FakeAz;
    use super::*;
    use crate::git::Wait as _;

    const REPO: &str = "contoso/Web/app";

    fn az(f: &FakeAz, log: &CommandLog) -> Az {
        Az::new(&f.program, f.dir.path(), log.clone(), None, REPO, None)
    }

    #[test]
    fn reads_go_through_the_fake_and_are_parsed() {
        let log = CommandLog::default();
        let f = FakeAz::new();
        let a = az(&f, &log);
        f.answer("repos-pr-list", include_str!("fixtures/pr_list.json"));
        f.answer("repos-pr-show", include_str!("fixtures/pr_show.json"));
        f.answer(
            "invoke-pullRequestCommits",
            include_str!("fixtures/commits.json"),
        );
        f.answer("repos-pr-policy", include_str!("fixtures/policies.json"));
        f.answer("pipelines-runs-list", include_str!("fixtures/runs.json"));
        f.answer(
            "boards-query---wiql",
            include_str!("fixtures/work_items.json"),
        );
        f.answer(
            "repos-show---repository",
            include_str!("fixtures/repo.json"),
        );
        assert_eq!(a.change_requests().wait().unwrap().len(), 2);
        let d = a.change_request(12).wait().unwrap();
        assert_eq!(d.review_decision, review::APPROVED);
        assert_eq!(d.commits.len(), 1);
        assert_eq!(a.checks(12).wait().unwrap().len(), 3);
        let head = "aaaa000000000000000000000000000000000000";
        assert_eq!(a.runs("feature/login", head).wait().unwrap().len(), 2);
        assert_eq!(a.issues().wait().unwrap().len(), 2);
        assert!(a.releases().wait().unwrap().is_empty());
        assert_eq!(a.default_branch().wait().unwrap(), "main");
        assert!(f.calls()[0].starts_with("repos pr list --repository app"));
        assert!(
            f.calls()
                .iter()
                .all(|c| c.contains("https://dev.azure.com/contoso"))
        );
        assert!(log.snapshot().iter().all(|e| e.background));
    }

    #[test]
    fn actions_run_as_user_actions_with_files_for_text() {
        let log = CommandLog::default();
        let f = FakeAz::new();
        let a = az(&f, &log);
        f.answer("invoke-pullRequests", r#"{"pullRequestId": 77}"#);
        let url = a
            .create_change_request(&NewChangeRequest {
                head: "feat".into(),
                base: "main".into(),
                title: "Add it".into(),
                body: "secret line 1\nline 2".into(),
                ..Default::default()
            })
            .wait()
            .unwrap();
        assert_eq!(
            url,
            "https://dev.azure.com/contoso/Web/_git/app/pullrequest/77"
        );
        a.merge(4, MergeMethod::Squash, true).wait().unwrap();
        assert!(a.merge(4, MergeMethod::Rebase, false).wait().is_err());
        a.set_draft(4, true).wait().unwrap();
        a.comment(4, "hi there").wait().unwrap();
        a.review(4, ReviewKind::Approve, "").wait().unwrap();
        a.review(4, ReviewKind::RequestChanges, "").wait().unwrap();
        a.checkout(4).wait().unwrap();
        assert!(a.rerun_failed(1).wait().is_err());
        let calls = f.calls();
        assert!(calls[0].contains("pullRequests") && calls[0].contains("--in-file"));
        assert!(
            !calls
                .iter()
                .any(|c| c.contains("secret") || c.contains("hi there"))
        );
        assert!(calls[1].contains("--status completed --squash true --delete-source-branch true"));
        assert!(calls[2].contains("--draft true"));
        assert!(calls[3].contains("pullRequestThreads"));
        assert!(calls[4].contains("--vote approve"));
        assert!(calls[5].contains("--vote wait-for-author"));
        assert_eq!(calls[6], "repos pr checkout --id 4");
        assert!(log.snapshot().iter().all(|e| !e.background));
    }

    #[test]
    fn line_comments_and_replies_are_threads() {
        let log = CommandLog::default();
        let f = FakeAz::new();
        let a = az(&f, &log);
        f.answer(
            "invoke-pullRequestThreads",
            include_str!("fixtures/threads.json"),
        );
        let cs = a.review_comments(12).wait().unwrap();
        assert_eq!(
            cs.len(),
            2,
            "a general thread and system comments are left out"
        );
        assert_eq!((cs[0].path.as_str(), cs[0].line), ("src/a.rs", Some(7)));
        assert_eq!(cs[0].author.login, "ann@contoso.com");
        assert_eq!(cs[1].in_reply_to, Some(cs[0].id));
        assert_eq!(cs[1].thread, "5");
        assert_ne!(cs[0].id, cs[1].id);
        a.add_review_comment(
            12,
            &NewReviewComment {
                path: "src/a.rs".into(),
                start_line: 6,
                line: 7,
                body: "secret words".into(),
                commit: String::new(),
            },
        )
        .wait()
        .unwrap();
        a.reply_review_comment(12, &cs[1], "more secret")
            .wait()
            .unwrap();
        assert!(
            a.reply_review_comment(12, &ReviewComment::default(), "x")
                .wait()
                .is_err()
        );
        let calls = f.calls();
        assert!(calls[0].contains("pullRequestThreads") && calls[0].contains("pullRequestId=12"));
        assert!(calls[1].contains("pullRequestThreads") && calls[1].contains("--in-file"));
        assert!(calls[2].contains("pullRequestThreadComments") && calls[2].contains("threadId=5"));
        assert!(!calls.iter().any(|c| c.contains("secret")));
        let body: serde_json::Value =
            serde_json::from_str(&model::line_thread_body(&NewReviewComment {
                path: "src/a.rs".into(),
                start_line: 6,
                line: 7,
                body: "b".into(),
                commit: String::new(),
            }))
            .unwrap();
        assert_eq!(body["threadContext"]["filePath"], "/src/a.rs");
        assert_eq!(body["threadContext"]["rightFileStart"]["line"], 6);
        assert_eq!(body["threadContext"]["rightFileEnd"]["line"], 7);
    }

    #[test]
    fn availability_accounts_and_failures_in_azs_words() {
        let log = CommandLog::default();
        let f = FakeAz::new();
        let dir = f.dir.path();
        let org = "https://dev.azure.com/contoso";
        assert_eq!(
            availability_in(dir.join("nope"), dir, log.clone(), org, None).wait(),
            Availability::Missing
        );
        assert_eq!(
            availability_in(&f.program, dir, log.clone(), org, None).wait(),
            Availability::SignedOut
        );
        f.answer(
            "invoke-connectionData",
            include_str!("fixtures/connection.json"),
        );
        assert_eq!(
            availability_in(&f.program, dir, log.clone(), org, None).wait(),
            Availability::Ready {
                login: "me@contoso.com".into()
            }
        );
        let acc = list_accounts(&f.program, &log, None, &[org.to_string()]).wait();
        assert_eq!(acc.len(), 1);
        assert_eq!(acc[0].host.as_deref(), Some(org));
        let a = az(&f, &log);
        f.fail(
            "repos-pr-list",
            "Before you can run Azure DevOps commands, you need to run the login command",
        );
        assert_eq!(
            problem(&a.change_requests().wait().unwrap_err()),
            Problem::SignedOut
        );
        f.fail("boards-query---wiql", "TF400733: rate limit");
        assert_eq!(
            problem(&a.issues().wait().unwrap_err()),
            Problem::RateLimited
        );
        assert_eq!(
            token_page_url(org),
            "https://dev.azure.com/contoso/_usersSettings/tokens"
        );
        let bad = Az::new(&f.program, dir, log.clone(), None, "only/two", None);
        assert!(bad.change_requests().wait().is_err());
        let cfg = dir.join("acct");
        let own = Az::new(&f.program, dir, log.clone(), None, REPO, Some(&cfg));
        own.default_branch().wait().unwrap_err();
        assert_eq!(
            f.config_dirs().last().unwrap(),
            &format!("c{}", cfg.display())
        );
    }
}
