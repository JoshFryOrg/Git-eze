//! What the AI programs share: a run with a time limit and Cancel, and their failures to start.

use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::ai::{AiError, ErrorKind, ProviderKind};
use crate::git::GitError;
use crate::git::runner::{Mode, Progress, Runner};

/// Refused before anything runs: the app's filter keeps a call far under this
/// (`ai::context::Limits`).
pub const MAX_INPUT: usize = 4 * 1024 * 1024;

/// One request to a program.
pub struct Call<'a> {
    pub runner: &'a Runner,
    pub args: Vec<OsString>,
    pub input: &'a str,
    pub timeout_secs: u32,
    pub who: ProviderKind,
}

impl Call<'_> {
    /// Runs it, each printed line to `on_line`. The outer error is ours (too much, too long); the
    /// inner result is the program's own end, which the caller reads beside what was printed.
    pub async fn run(
        self,
        on_line: &mut (dyn FnMut(&str) + Send),
        cancel: &Progress,
    ) -> Result<Result<Vec<u8>, GitError>, AiError> {
        if self.input.len() > MAX_INPUT {
            return Err(AiError::new(
                ErrorKind::InputTooLarge,
                "Too much to send in one request.",
            ));
        }
        // The wall-clock limit: a timer raced with the run cancels it, and the flag tells Timeout
        // from Cancel. No thread waits for it.
        let timed_out = std::sync::Arc::new(AtomicBool::new(false));
        let limit = Duration::from_secs(u64::from(self.timeout_secs.max(1)));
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
        let run = self
            .runner
            .run_piped_async(self.args, self.input.as_bytes(), on_line, cancel);
        let ran = smol::future::or(run, timer).await;
        if timed_out.load(Ordering::Relaxed) {
            return Err(AiError::new(
                ErrorKind::Timeout,
                format!("{} took too long and was stopped.", self.who.label()),
            ));
        }
        Ok(ran)
    }
}

/// `program --version`.
pub async fn version(runner: &Runner, who: ProviderKind) -> Result<String, AiError> {
    let out = runner
        .run_async(["--version"], Mode::Background)
        .await
        .map_err(|e| spawn_error(e, who))?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

pub fn spawn_error(e: GitError, who: ProviderKind) -> AiError {
    match e {
        GitError::Spawn { .. } => AiError::new(
            ErrorKind::NotInstalled,
            format!("{} could not be started.", who.program()),
        ),
        other => AiError::new(ErrorKind::Other, other.to_string()),
    }
}

/// A run that ended with no answer to read.
pub fn stopped(e: GitError, who: ProviderKind) -> AiError {
    match e {
        GitError::Cancelled => AiError::new(ErrorKind::Cancelled, "Cancelled."),
        GitError::Failed { code, stderr, .. } => AiError::new(
            ErrorKind::Other,
            format!(
                "{} stopped without an answer ({}){}",
                who.label(),
                code.map_or("killed".to_string(), |c| format!("exit {c}")),
                stderr
                    .lines()
                    .last()
                    .map(|l| format!(": {l}"))
                    .unwrap_or_default()
            ),
        ),
        other => spawn_error(other, who),
    }
}
