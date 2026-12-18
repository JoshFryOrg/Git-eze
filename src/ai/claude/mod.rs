//! Claude Code's `claude`, the first provider: `claude -p` with no tools, through `Runner`.

pub mod args;
pub mod model;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::ai::{
    AiError, ErrorKind, Event, Outcome, Profile, Provider, ProviderKind, Request, SignIn,
    WorkdirPolicy,
};
use crate::git::GitError;
use crate::git::runner::{CommandLog, Mode, Progress, Runner};

/// Refused before anything runs: the CLI's own stdin cap is 10 MB, and the app's filter keeps a
/// call far under this (`ai::context::Limits`).
pub const MAX_INPUT: usize = 4 * 1024 * 1024;

/// One profile's `claude`, ready to run.
#[derive(Clone)]
pub struct ClaudeCli {
    pub program: PathBuf,
    pub profile: Profile,
    /// The app's empty folder (D4 default).
    pub app_dir: PathBuf,
    /// The repository, used only when the profile opted in (D4).
    pub repo_dir: Option<PathBuf>,
    /// Pass the cost cap (D6: only for API-key sign-ins).
    pub cap_cost: bool,
    pub log: CommandLog,
}

impl ClaudeCli {
    fn runner(&self, dir: &Path) -> Runner {
        // The app's folder is made on first use; a missing working folder cannot be spawned in.
        let _ = std::fs::create_dir_all(dir);
        let mut r = Runner::new(&self.program, dir, self.log.clone());
        r.env = args::env(self.profile.account_dir.as_deref());
        r
    }

    /// The folder a call runs in.
    pub fn call_dir(&self) -> PathBuf {
        match (self.profile.workdir, &self.repo_dir) {
            (WorkdirPolicy::Repository, Some(repo)) => repo.clone(),
            _ => self.app_dir.clone(),
        }
    }

    fn safe_mode(&self) -> bool {
        self.call_dir() == self.app_dir
    }

    /// The argument vector a request runs with (also what the preview's Details show).
    pub fn call_args(&self, req: &Request) -> Vec<String> {
        args::call(&args::CallOptions {
            schema: req.schema,
            model: self.profile.model.as_deref(),
            effort: self.profile.effort.as_deref(),
            max_budget_usd: self.profile.max_cost_usd.filter(|_| self.cap_cost),
            safe_mode: self.safe_mode(),
        })
    }
}

impl Provider for ClaudeCli {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Claude
    }

    async fn version(&self) -> Result<String, AiError> {
        let out = self
            .runner(&self.app_dir)
            .run_async(["--version"], Mode::Background)
            .await
            .map_err(spawn_error)?;
        Ok(String::from_utf8_lossy(&out).trim().to_string())
    }

    async fn status(&self) -> Result<SignIn, AiError> {
        // Signed out exits 1 with the same JSON.
        let out = self
            .runner(&self.app_dir)
            .run_accepting_with_input_async(args::status(), Mode::Background, None, &[0, 1])
            .await
            .map_err(spawn_error)?;
        model::parse_status(&out)
    }

    fn login_command(&self) -> Vec<String> {
        let mut c = vec![self.program.to_string_lossy().into_owned()];
        c.extend(args::login(false));
        c
    }

    async fn run(
        &self,
        req: &Request,
        on_event: &mut (dyn FnMut(Event) + Send),
        cancel: &Progress,
    ) -> Result<Outcome, AiError> {
        if req.input.len() > MAX_INPUT {
            return Err(AiError::new(
                ErrorKind::InputTooLarge,
                "Too much to send in one request.",
            ));
        }
        let dir = self.call_dir();
        // The wall-clock limit: a timer raced with the run cancels it, and the flag tells Timeout
        // from Cancel. No thread waits for it.
        let timed_out = std::sync::Arc::new(AtomicBool::new(false));
        let limit = Duration::from_secs(u64::from(self.profile.timeout_secs.max(1)));
        let timer = async {
            smol::Timer::after(limit).await;
            timed_out.store(true, Ordering::Relaxed);
            cancel.cancel();
            // The run sees the cancel and ends, which decides the race.
            std::future::pending().await
        };
        // The crate's tests run programs to their end inside the first poll (the runner's
        // test path), so the timer could never fire there: a watcher thread stands in for it.
        #[cfg(test)]
        let _watcher = {
            let (timed_out, cancel) = (timed_out.clone(), cancel.clone());
            let (done, wait) = std::sync::mpsc::channel::<()>();
            std::thread::spawn(move || {
                if wait.recv_timeout(limit) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                    timed_out.store(true, Ordering::Relaxed);
                    cancel.cancel();
                }
            });
            done
        };
        let mut result = None;
        let args = self.call_args(req);
        let runner = self.runner(&dir);
        let mut on_line = |line: &str| match model::parse_line(line) {
            Some(model::Line::Text(t)) => on_event(Event::Text(t)),
            Some(model::Line::Retry { attempt, kind }) => {
                on_event(Event::Retrying { attempt, kind })
            }
            Some(model::Line::Result(r)) => result = Some(r),
            None => {}
        };
        let run = runner.run_piped_async(args, req.input.as_bytes(), &mut on_line, cancel);
        let ran = smol::future::or(run, timer).await;
        if timed_out.load(Ordering::Relaxed) {
            return Err(AiError::new(
                ErrorKind::Timeout,
                "Claude took too long and was stopped.",
            ));
        }
        match (ran, result) {
            (Err(GitError::Cancelled), _) => Err(AiError::new(ErrorKind::Cancelled, "Cancelled.")),
            // A failure inside the run is printed as the result, so read it whatever the exit.
            (_, Some(r)) => model::outcome(&r),
            (Err(e @ GitError::Spawn { .. }), None) => Err(spawn_error(e)),
            (Err(GitError::Failed { code, stderr, .. }), None) => Err(AiError::new(
                ErrorKind::Other,
                format!(
                    "Claude stopped without an answer ({}){}",
                    code.map_or("killed".to_string(), |c| format!("exit {c}")),
                    stderr
                        .lines()
                        .last()
                        .map(|l| format!(": {l}"))
                        .unwrap_or_default()
                ),
            )),
            (_, None) => Err(AiError::new(
                ErrorKind::NoStructuredOutput,
                "Claude did not return a usable answer.",
            )),
        }
    }
}

fn spawn_error(e: GitError) -> AiError {
    match e {
        GitError::Spawn { .. } => {
            AiError::new(ErrorKind::NotInstalled, "Claude Code could not be started.")
        }
        other => AiError::new(ErrorKind::Other, other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::fake::FakeClaude;
    use crate::ai::{Request, Task};
    use crate::git::Wait as _;

    fn cli(fake: &FakeClaude, profile: Profile) -> ClaudeCli {
        ClaudeCli {
            program: fake.program.clone(),
            profile,
            app_dir: fake.dir.path().join("work"),
            repo_dir: None,
            cap_cost: false,
            log: CommandLog::default(),
        }
    }

    fn req(input: &str) -> Request {
        Request {
            task: Task::CommitMessage,
            input: input.into(),
            schema: "{\"type\":\"object\"}",
        }
    }

    #[test]
    fn success_streams_text_and_returns_the_answer_and_logs_no_input() {
        let fake = FakeClaude::new();
        fake.reply(include_str!("fixtures/stream-ok.jsonl"));
        let c = cli(&fake, Profile::default());
        let mut texts = Vec::new();
        let o = c
            .run(
                &req("SECRET-INPUT-MARKER diff here"),
                &mut |e| {
                    if let Event::Text(t) = e {
                        texts.push(t)
                    }
                },
                &Progress::default(),
            )
            .wait()
            .unwrap();
        assert_eq!(o.json["subject"], "Add the status parser");
        assert_eq!(texts.concat(), "Add the parser");
        // The input went on stdin, not argv.
        assert!(fake.stdin().contains("SECRET-INPUT-MARKER"));
        assert!(!fake.args().contains("SECRET-INPUT-MARKER"));
        // The log holds the argv and the size, never the input.
        let log = c.log.snapshot();
        let entry = log.last().unwrap();
        assert!(entry.display.contains("--tools"));
        assert!(entry.display.contains("[stdin: "));
        assert!(!entry.display.contains("SECRET-INPUT-MARKER"));
        assert!(!entry.stderr.contains("SECRET-INPUT-MARKER"));
    }

    #[test]
    fn the_account_folder_and_no_traffic_variable_reach_the_program() {
        let fake = FakeClaude::new();
        fake.reply(include_str!("fixtures/stream-ok.jsonl"));
        let acct = fake.dir.path().join("acct");
        let c = cli(
            &fake,
            Profile {
                account_dir: Some(acct.clone()),
                ..Profile::default()
            },
        );
        c.run(&req("x"), &mut |_| {}, &Progress::default())
            .wait()
            .unwrap();
        let env = fake.env();
        assert!(
            env.contains(&format!("CLAUDE_CONFIG_DIR={}", acct.display())),
            "{env}"
        );
        assert!(env.contains("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1"));
    }

    #[test]
    fn is_error_and_a_non_zero_exit_still_read_the_result() {
        let fake = FakeClaude::new();
        fake.reply(include_str!("fixtures/stream-is-error.jsonl"));
        fake.exit_code(1);
        let e = cli(&fake, Profile::default())
            .run(&req("x"), &mut |_| {}, &Progress::default())
            .wait()
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::SignedOut);
    }

    #[test]
    fn killed_with_no_result_is_a_plain_error() {
        let fake = FakeClaude::new();
        fake.exit_code(143);
        let e = cli(&fake, Profile::default())
            .run(&req("x"), &mut |_| {}, &Progress::default())
            .wait()
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Other);
        assert!(e.detail.contains("143"), "{}", e.detail);
    }

    #[test]
    fn timeout_kills_the_run() {
        let fake = FakeClaude::new();
        fake.sleep_secs(4);
        let c = cli(
            &fake,
            Profile {
                timeout_secs: 1,
                ..Profile::default()
            },
        );
        let e = c
            .run(&req("x"), &mut |_| {}, &Progress::default())
            .wait()
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Timeout);
    }

    #[test]
    fn cancel_stops_the_run() {
        let fake = FakeClaude::new();
        fake.sleep_secs(4);
        let c = cli(&fake, Profile::default());
        let p = Progress::default();
        let p2 = p.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            p2.cancel();
        });
        let e = c.run(&req("x"), &mut |_| {}, &p).wait().unwrap_err();
        assert_eq!(e.kind, ErrorKind::Cancelled);
    }

    #[test]
    fn input_over_the_cap_is_refused_before_spawning() {
        let fake = FakeClaude::new();
        let c = cli(&fake, Profile::default());
        let big = "a".repeat(MAX_INPUT + 1);
        let e = c
            .run(&req(&big), &mut |_| {}, &Progress::default())
            .wait()
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::InputTooLarge);
        assert!(c.log.is_empty());
        assert_eq!(fake.args(), "");
    }

    #[test]
    fn status_reads_signed_out_from_exit_1() {
        let fake = FakeClaude::new();
        fake.status(include_str!("fixtures/auth-status-signed-out.json"), 1);
        let s = cli(&fake, Profile::default()).status().wait().unwrap();
        assert!(!s.logged_in);
        fake.status(include_str!("fixtures/auth-status-subscription.json"), 0);
        assert!(
            cli(&fake, Profile::default())
                .status()
                .wait()
                .unwrap()
                .logged_in
        );
    }

    #[test]
    fn cost_cap_only_for_key_billing_and_folder_policy() {
        let fake = FakeClaude::new();
        let mut c = cli(&fake, Profile::default());
        let r = req("x");
        assert!(!c.call_args(&r).iter().any(|a| a == "--max-budget-usd"));
        c.cap_cost = true;
        assert!(c.call_args(&r).iter().any(|a| a == "--max-budget-usd"));
        c.repo_dir = Some(fake.dir.path().join("repo"));
        assert!(c.call_args(&r).iter().any(|a| a == "--safe-mode"));
        c.profile.workdir = WorkdirPolicy::Repository;
        assert_eq!(c.call_dir(), fake.dir.path().join("repo"));
        assert!(!c.call_args(&r).iter().any(|a| a == "--safe-mode"));
    }
}
