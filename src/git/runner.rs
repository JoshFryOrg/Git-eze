//! Runs the user's own `git` binary. Every call is an argument vector (never a shell string) and is
//! recorded in the [`CommandLog`].

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::GitError;

mod credential;
mod log;
mod progress;

pub use credential::Credential;
pub(crate) use log::unix_now;
pub use log::{CommandLog, LogEntry};
use progress::readable;
pub use progress::{Progress, display_command, hide_passwords, last_progress_line};

/// Tests only: runs `cmd` to its end with std's blocking calls, stdin written on a thread.
#[cfg(test)]
fn blocking_output(
    mut cmd: Command,
    input: Option<&[u8]>,
) -> std::io::Result<std::process::Output> {
    use std::io::Write;
    let mut child = cmd.spawn()?;
    let writer = match (child.stdin.take(), input) {
        (Some(mut stdin), Some(bytes)) => {
            let bytes = bytes.to_vec();
            Some(std::thread::spawn(move || {
                let _ = stdin.write_all(&bytes);
            }))
        }
        _ => None,
    };
    let out = child.wait_with_output();
    if let Some(w) = writer {
        let _ = w.join();
    }
    out
}

/// Runs `cmd` to its end as smol's async child (killed if the future is dropped), stdin written
/// alongside the output read so a large patch cannot deadlock against a full stdout pipe.
#[cfg(not(test))]
async fn async_output(cmd: Command, input: Option<&[u8]>) -> std::io::Result<std::process::Output> {
    let mut cmd = smol::process::Command::from(cmd);
    // `From` keeps the program, arguments, folder and environment but not the pipes: set them
    // here, or the output goes to the app's own stdout and the read comes back empty.
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);
    let mut child = cmd.spawn()?;
    let stdin = child.stdin.take();
    let write = async move {
        if let (Some(mut stdin), Some(bytes)) = (stdin, input) {
            use smol::io::AsyncWriteExt;
            // A program that stops reading early closes the pipe: not an error here.
            let _ = stdin.write_all(bytes).await;
            let _ = stdin.close().await;
        }
    };
    let (_, out) = smol::future::zip(write, child.output()).await;
    out
}

/// What git sets for its hooks, naming the repository, its files and its index.
pub const REPO_VARS: [&str; 8] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
];

/// Keeps a test's git inside the temporary folder: when its repository is deleted under it (Windows
/// clears temporary files on a full disk), git would search upwards and work on a real one, such
/// as a home folder under git (2026-12-22). For every git a test starts, here or by itself.
#[cfg(test)]
pub(crate) const CEILING: &str = "GIT_CEILING_DIRECTORIES";
#[cfg(test)]
pub(crate) fn ceiling() -> PathBuf {
    // Without the separator `temp_dir` can end in.
    std::env::temp_dir().components().collect()
}

/// How a command is run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// A read the app starts by itself: takes no optional locks, never prompts.
    #[default]
    Background,
    /// A user action: may take locks and lets a credential helper show its own prompt.
    User,
}

/// Runs a CLI tool (`git` or `gh`) in one directory.
#[derive(Clone)]
pub struct Runner {
    pub program: PathBuf,
    pub dir: PathBuf,
    pub log: CommandLog,
    /// Extra environment for every call (tests use it to fence git inside a temp dir).
    pub env: Vec<(OsString, OsString)>,
    /// A dry run (the command line's `--dry-run`): every `Mode::User` command is logged with
    /// `dry_run` set and not started, and answers with empty output. Reads still run, so the
    /// exact argument vectors a write would use are what the log shows.
    pub dry_run: bool,
    /// A failure also carries the end of what the program wrote to its output: a person's own
    /// program (a saved flow's) reports there as often as not. Off for git and the rest.
    pub say_output: bool,
    /// Keeps a piped program's stderr out of the log: its words can hold part of a secret. The
    /// failure still carries them, for the caller to read and never to show as they are.
    pub private_errors: bool,
}

impl Runner {
    pub fn new(program: impl Into<PathBuf>, dir: impl Into<PathBuf>, log: CommandLog) -> Self {
        Self {
            program: program.into(),
            dir: dir.into(),
            log,
            env: Vec::new(),
            dry_run: false,
            say_output: false,
            private_errors: false,
        }
    }

    /// The end of `stdout`, then `stderr`, for a program asked to [`Runner::say_output`].
    fn both(&self, stdout: &[u8], stderr: String) -> String {
        const LAST: usize = 4000;
        let from = stdout.len().saturating_sub(LAST);
        match self.say_output {
            true => format!("{}\n{stderr}", readable(&stdout[from..]).trim())
                .trim()
                .to_string(),
            false => stderr,
        }
    }

    /// `stderr` as the log keeps it.
    fn logged(&self, stderr: &str) -> String {
        match self.private_errors {
            true => String::new(),
            false => stderr.to_string(),
        }
    }

    /// Runs and returns stdout; a non-zero exit is an error carrying stderr.
    pub fn run<I, S>(&self, args: I, mode: Mode) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.run_with_input(args, mode, None)
    }

    /// As [`Runner::run`], feeding `input` on stdin (used for `git apply`).
    pub fn run_with_input<I, S>(
        &self,
        args: I,
        mode: Mode,
        input: Option<&[u8]>,
    ) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.run_accepting(args, mode, input, &[0])
    }

    /// As [`Runner::run_with_input`], treating every exit code in `ok` as success (e.g. `git diff
    /// --no-index` exits 1 when the files differ).
    pub fn run_accepting<I, S>(
        &self,
        args: I,
        mode: Mode,
        input: Option<&[u8]>,
        ok: &[i32],
    ) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        // One code path: the blocking form waits on the async one (the command line, tests).
        smol::block_on(self.run_inner_async(args, mode, input, ok, false))
    }

    /// Runs and returns stdout, awaited: the calling thread is free while the program runs.
    pub async fn run_async<I, S>(&self, args: I, mode: Mode) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.run_inner_async(args, mode, None, &[0], false).await
    }

    /// As [`Runner::run_async`], feeding `input` on stdin.
    pub async fn run_with_input_async<I, S>(
        &self,
        args: I,
        mode: Mode,
        input: Option<&[u8]>,
    ) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.run_inner_async(args, mode, input, &[0], false).await
    }

    /// As [`Runner::run_accepting`] with no stdin, but awaited: the program runs as an async
    /// child (smol's process) and is killed if the future is dropped. A view that drops its task
    /// when a newer request replaces it stops the stale `git` at once instead of letting it run
    /// to the end. Logged like every command; a dropped run is not logged, as it never finished.
    pub async fn run_accepting_async<I, S>(
        &self,
        args: I,
        mode: Mode,
        ok: &[i32],
    ) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.run_inner_async(args, mode, None, ok, false).await
    }

    /// As [`Runner::run_async`], for a program whose words can hold part of a secret: what it
    /// writes to stderr is dropped unread, from the log and from a failure alike.
    pub async fn run_unquoted_async<I, S>(&self, args: I, mode: Mode) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.run_inner_async(args, mode, None, &[0], true).await
    }

    /// The one place a program is run to its end: an async child, stdin written alongside the
    /// output read so a large patch cannot deadlock against a full stdout pipe.
    async fn run_inner_async<I, S>(
        &self,
        args: I,
        mode: Mode,
        input: Option<&[u8]>,
        ok: &[i32],
        sensitive: bool,
    ) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
        if self.skip(&args, mode) {
            return Ok(Vec::new());
        }
        let mut cmd = self.command(&args, mode);
        cmd.stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        let display = display_command(&self.program, &args);
        let started = Instant::now();
        // GPUI's UI-test scheduler allows no wakeups from other threads, and smol's child pipes
        // wake from its reactor (on Windows, from pipe threads). The crate's own tests run the
        // program with std's blocking calls inside this async fn instead, so every future that
        // reaches a program completes on its first poll.
        #[cfg(test)]
        let output = blocking_output(cmd, input);
        #[cfg(not(test))]
        let output = async_output(cmd, input).await;
        self.finish(display, mode, started, output, ok, sensitive)
    }

    /// Logs a finished (or unstartable) command and turns its exit code into the result.
    fn finish(
        &self,
        display: String,
        mode: Mode,
        started: Instant,
        output: std::io::Result<std::process::Output>,
        ok: &[i32],
        sensitive: bool,
    ) -> Result<Vec<u8>, GitError> {
        let duration = started.elapsed();
        let output = match output {
            Ok(o) => o,
            Err(e) => {
                self.log.push(LogEntry {
                    display: display.clone(),
                    exit_code: None,
                    stderr: e.to_string(),
                    duration,
                    background: mode == Mode::Background,
                    dry_run: false,
                    at: unix_now(),
                });
                return Err(GitError::Spawn {
                    program: self.program.clone(),
                    source: e,
                });
            }
        };
        let stderr = if sensitive {
            String::new()
        } else {
            readable(&output.stderr)
        };
        self.log.push(LogEntry {
            display: display.clone(),
            exit_code: output.status.code(),
            stderr: stderr.clone(),
            duration,
            background: mode == Mode::Background,
            dry_run: false,
            at: unix_now(),
        });
        if output.status.code().is_some_and(|c| ok.contains(&c)) {
            Ok(output.stdout)
        } else {
            Err(GitError::Failed {
                command: display,
                code: output.status.code(),
                stderr,
            })
        }
    }

    /// As [`Runner::run_with_input`], but reads at most `max` bytes of stdout and then stops the
    /// program: the second value is `true` when it was stopped early. Used to read a blob's
    /// header and its first bytes (`git cat-file --batch`) without holding a whole large file in
    /// memory. Logged like every other command; a program stopped early is not an error.
    pub fn run_head<I, S>(
        &self,
        args: I,
        mode: Mode,
        input: &[u8],
        max: usize,
    ) -> Result<(Vec<u8>, bool), GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        use std::io::{Read, Write};
        let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
        let mut cmd = self.command(&args, mode);
        cmd.stdin(Stdio::piped());
        let display = display_command(&self.program, &args);
        let started = Instant::now();
        let spawn_error = |e: std::io::Error| {
            self.log.push(LogEntry {
                display: display.clone(),
                exit_code: None,
                stderr: e.to_string(),
                duration: started.elapsed(),
                background: mode == Mode::Background,
                dry_run: false,
                at: unix_now(),
            });
            GitError::Spawn {
                program: self.program.clone(),
                source: e,
            }
        };
        let mut child = cmd.spawn().map_err(spawn_error)?;
        let mut stdin = child.stdin.take().expect("stdin was piped");
        let bytes = input.to_vec();
        // Written on a thread, and stdin closed after, so the program sees the end of its input.
        let writer = std::thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
        });
        let mut err = child.stderr.take().expect("stderr was piped");
        let err_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = err.read_to_end(&mut buf);
            buf
        });
        let mut out = child.stdout.take().expect("stdout was piped");
        let mut stdout = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        let mut stopped = false;
        loop {
            match out.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let room = max - stdout.len();
                    stdout.extend_from_slice(&buf[..n.min(room)]);
                    if stdout.len() >= max {
                        stopped = true;
                        let _ = child.kill();
                        break;
                    }
                }
            }
        }
        drop(out);
        let status = child.wait();
        let _ = writer.join();
        let stderr_bytes = err_thread.join().unwrap_or_default();
        let stderr = readable(&stderr_bytes);
        let code = status.as_ref().ok().and_then(|s| s.code());
        self.log.push(LogEntry {
            display: display.clone(),
            exit_code: code,
            stderr: stderr.clone(),
            duration: started.elapsed(),
            background: mode == Mode::Background,
            dry_run: false,
            at: unix_now(),
        });
        if stopped || code == Some(0) {
            Ok((stdout, stopped))
        } else {
            Err(GitError::Failed {
                command: display,
                code,
                stderr,
            })
        }
    }

    /// Runs a long command (fetch, pull, push, clone), keeping `progress` up to date with the last
    /// line git wrote to stderr (its `--progress` output) and killing the process when
    /// `progress.cancel()` is called. Logged like every other command.
    pub fn run_streaming<I, S>(
        &self,
        args: I,
        mode: Mode,
        progress: &Progress,
    ) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        use std::io::Read;
        let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
        if self.skip(&args, mode) {
            return Ok(Vec::new());
        }
        let mut cmd = self.command(&args, mode);
        cmd.stdin(Stdio::null());
        let display = display_command(&self.program, &args);
        let started = Instant::now();
        let spawn_err = |e: std::io::Error| {
            self.log.push(LogEntry {
                display: display.clone(),
                exit_code: None,
                stderr: e.to_string(),
                duration: started.elapsed(),
                background: mode == Mode::Background,
                dry_run: false,
                at: unix_now(),
            });
            GitError::Spawn {
                program: self.program.clone(),
                source: e,
            }
        };
        let mut child = cmd.spawn().map_err(spawn_err)?;
        let mut out = child.stdout.take().expect("stdout was piped");
        let mut err = child.stderr.take().expect("stderr was piped");
        let out_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = out.read_to_end(&mut buf);
            buf
        });
        let lines = progress.clone();
        let err_thread = std::thread::spawn(move || {
            let mut all = Vec::new();
            let mut chunk = [0u8; 4096];
            while let Ok(n) = err.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                all.extend_from_slice(&chunk[..n]);
                lines.set_text(String::from_utf8_lossy(&all).into_owned());
                if let Some(line) = last_progress_line(&all) {
                    lines.set_line(line);
                }
            }
            all
        });
        let mut cancelled = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => {}
                Err(e) => break Err(e),
            }
            if progress.is_cancelled() && !cancelled {
                cancelled = true;
                let _ = child.kill();
            }
            std::thread::sleep(Duration::from_millis(30));
        };
        let stdout = out_thread.join().unwrap_or_default();
        let stderr_bytes = err_thread.join().unwrap_or_default();
        let status = status.map_err(spawn_err)?;
        let mut stderr = readable(&stderr_bytes);
        if cancelled {
            stderr = format!("{stderr}\n(cancelled)").trim_start().to_string();
        }
        self.log.push(LogEntry {
            display: display.clone(),
            exit_code: status.code(),
            stderr: stderr.clone(),
            duration: started.elapsed(),
            background: mode == Mode::Background,
            dry_run: false,
            at: unix_now(),
        });
        if cancelled {
            return Err(GitError::Cancelled);
        }
        if status.success() {
            Ok(stdout)
        } else {
            Err(GitError::Failed {
                command: display,
                code: status.code(),
                stderr: self.both(&stdout, stderr),
            })
        }
    }

    /// Runs a program that answers a request: `input` goes on stdin, each line of stdout is handed
    /// to `on_line` as it arrives, and `progress.cancel()` kills it. Used for the AI provider
    /// (`ai::claude`), whose input is the user's content: the log records the argument vector and
    /// `[stdin: N bytes]`, never the input or the output. Not skipped by a dry run (it writes
    /// nothing); the caller decides.
    pub fn run_piped<I, S>(
        &self,
        args: I,
        input: &[u8],
        on_line: &mut dyn FnMut(&str),
        progress: &Progress,
    ) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        use std::io::{BufRead, Read, Write};
        let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
        let mut cmd = self.command(&args, Mode::User);
        cmd.stdin(Stdio::piped());
        let display = format!(
            "{} [stdin: {} bytes]",
            display_command(&self.program, &args),
            input.len()
        );
        let started = Instant::now();
        let log_spawn = |e: std::io::Error| {
            self.log.push(LogEntry {
                display: display.clone(),
                exit_code: None,
                stderr: e.to_string(),
                duration: started.elapsed(),
                background: false,
                dry_run: false,
                at: unix_now(),
            });
            GitError::Spawn {
                program: self.program.clone(),
                source: e,
            }
        };
        let mut child = cmd.spawn().map_err(log_spawn)?;
        let mut stdin = child.stdin.take().expect("stdin was piped");
        let bytes = input.to_vec();
        let writer = std::thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
        });
        let out = child.stdout.take().expect("stdout was piped");
        let mut err = child.stderr.take().expect("stderr was piped");
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let out_thread = std::thread::spawn(move || {
            let mut reader = std::io::BufReader::new(out);
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                if tx.send(std::mem::take(&mut line)).is_err() {
                    break;
                }
            }
        });
        let err_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = err.read_to_end(&mut buf);
            buf
        });
        let mut stdout = Vec::new();
        let mut cancelled = false;
        let status = loop {
            while let Ok(line) = rx.try_recv() {
                stdout.extend_from_slice(line.as_bytes());
                on_line(line.trim_end_matches(['\r', '\n']));
            }
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => {}
                Err(e) => break Err(e),
            }
            if progress.is_cancelled() && !cancelled {
                cancelled = true;
                let _ = child.kill();
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        if !cancelled {
            // The rest of stdout, written just before the exit.
            let _ = out_thread.join();
            for line in rx.try_iter() {
                stdout.extend_from_slice(line.as_bytes());
                on_line(line.trim_end_matches(['\r', '\n']));
            }
        }
        let _ = writer.join();
        let stderr_bytes = if cancelled {
            Vec::new()
        } else {
            err_thread.join().unwrap_or_default()
        };
        let status = status.map_err(log_spawn)?;
        let mut stderr = readable(&stderr_bytes);
        if cancelled {
            stderr = "(cancelled)".to_string();
        }
        self.log.push(LogEntry {
            display: display.clone(),
            exit_code: status.code(),
            stderr: self.logged(&stderr),
            duration: started.elapsed(),
            background: false,
            dry_run: false,
            at: unix_now(),
        });
        if cancelled {
            return Err(GitError::Cancelled);
        }
        if status.success() {
            Ok(stdout)
        } else {
            Err(GitError::Failed {
                command: display,
                code: status.code(),
                stderr,
            })
        }
    }

    /// As [`Runner::run_accepting_async`], feeding `input` on stdin.
    pub async fn run_accepting_with_input_async<I, S>(
        &self,
        args: I,
        mode: Mode,
        input: Option<&[u8]>,
        ok: &[i32],
    ) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.run_inner_async(args, mode, input, ok, false).await
    }

    /// Logs a program that could not start and turns it into the error.
    #[cfg(not(test))]
    fn spawn_failed(
        &self,
        display: &str,
        mode: Mode,
        started: Instant,
        e: std::io::Error,
    ) -> GitError {
        self.log.push(LogEntry {
            display: display.to_string(),
            exit_code: None,
            stderr: e.to_string(),
            duration: started.elapsed(),
            background: mode == Mode::Background,
            dry_run: false,
            at: unix_now(),
        });
        GitError::Spawn {
            program: self.program.clone(),
            source: e,
        }
    }

    /// The async child for a streaming form: every pipe set, killed when dropped.
    #[cfg(not(test))]
    fn async_command(&self, args: &[OsString], mode: Mode, stdin: bool) -> smol::process::Command {
        let mut cmd = smol::process::Command::from(self.command(args, mode));
        cmd.stdin(if stdin { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        cmd
    }

    /// As [`Runner::run_head`], awaited.
    #[cfg(test)]
    pub async fn run_head_async<I, S>(
        &self,
        args: I,
        mode: Mode,
        input: &[u8],
        max: usize,
    ) -> Result<(Vec<u8>, bool), GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.run_head(args, mode, input, max)
    }

    /// As [`Runner::run_head`], awaited: reads at most `max` bytes of stdout, then kills the
    /// program. The calling thread is free while it runs.
    #[cfg(not(test))]
    pub async fn run_head_async<I, S>(
        &self,
        args: I,
        mode: Mode,
        input: &[u8],
        max: usize,
    ) -> Result<(Vec<u8>, bool), GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        use smol::io::{AsyncReadExt, AsyncWriteExt};
        let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
        let display = display_command(&self.program, &args);
        let started = Instant::now();
        let mut child = self
            .async_command(&args, mode, true)
            .spawn()
            .map_err(|e| self.spawn_failed(&display, mode, started, e))?;
        let mut stdin = child.stdin.take().expect("stdin was piped");
        let mut out = child.stdout.take().expect("stdout was piped");
        let mut err = child.stderr.take().expect("stderr was piped");
        let write = async move {
            let _ = stdin.write_all(input).await;
            let _ = stdin.close().await;
        };
        let read_err = async move {
            let mut buf = Vec::new();
            let _ = err.read_to_end(&mut buf).await;
            buf
        };
        let read_out = async {
            let mut stdout = Vec::new();
            let mut buf = vec![0u8; 64 * 1024];
            let mut stopped = false;
            loop {
                match out.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let room = max - stdout.len();
                        stdout.extend_from_slice(&buf[..n.min(room)]);
                        if stdout.len() >= max {
                            stopped = true;
                            let _ = child.kill();
                            break;
                        }
                    }
                }
            }
            drop(out);
            (stdout, stopped)
        };
        let (((stdout, stopped), stderr_bytes), _) =
            smol::future::zip(smol::future::zip(read_out, read_err), write).await;
        let status = child.status().await;
        let stderr = readable(&stderr_bytes);
        let code = status.as_ref().ok().and_then(|s| s.code());
        self.log.push(LogEntry {
            display: display.clone(),
            exit_code: code,
            stderr: stderr.clone(),
            duration: started.elapsed(),
            background: mode == Mode::Background,
            dry_run: false,
            at: unix_now(),
        });
        if stopped || code == Some(0) {
            Ok((stdout, stopped))
        } else {
            Err(GitError::Failed {
                command: display,
                code,
                stderr,
            })
        }
    }

    /// As [`Runner::run_streaming`], awaited.
    #[cfg(test)]
    pub async fn run_streaming_async<I, S>(
        &self,
        args: I,
        mode: Mode,
        progress: &Progress,
    ) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.run_streaming(args, mode, progress)
    }

    /// As [`Runner::run_streaming`], awaited: `progress` follows git's stderr as it arrives and
    /// `progress.cancel()` kills the program. The calling thread is free while it runs.
    #[cfg(not(test))]
    pub async fn run_streaming_async<I, S>(
        &self,
        args: I,
        mode: Mode,
        progress: &Progress,
    ) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        use smol::io::AsyncReadExt;
        let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
        if self.skip(&args, mode) {
            return Ok(Vec::new());
        }
        let display = display_command(&self.program, &args);
        let started = Instant::now();
        let mut child = self
            .async_command(&args, mode, false)
            .spawn()
            .map_err(|e| self.spawn_failed(&display, mode, started, e))?;
        let mut out = child.stdout.take().expect("stdout was piped");
        let mut err = child.stderr.take().expect("stderr was piped");
        let lines = progress.clone();
        let work = async move {
            let read_out = async {
                let mut buf = Vec::new();
                let _ = out.read_to_end(&mut buf).await;
                buf
            };
            let read_err = async {
                let mut all = Vec::new();
                let mut chunk = [0u8; 4096];
                while let Ok(n) = err.read(&mut chunk).await {
                    if n == 0 {
                        break;
                    }
                    all.extend_from_slice(&chunk[..n]);
                    lines.set_text(String::from_utf8_lossy(&all).into_owned());
                    if let Some(line) = last_progress_line(&all) {
                        lines.set_line(line);
                    }
                }
                all
            };
            let (stdout, stderr) = smol::future::zip(read_out, read_err).await;
            // `child` moves in here: dropping this future on cancel kills the program.
            let status = child.status().await;
            Some((stdout, stderr, status))
        };
        let cancel = async {
            while !progress.is_cancelled() {
                smol::Timer::after(Duration::from_millis(30)).await;
            }
            None
        };
        let Some((stdout, stderr_bytes, status)) = smol::future::or(work, cancel).await else {
            let stderr = format!("{}\n(cancelled)", progress.text().trim_end())
                .trim_start()
                .to_string();
            self.log.push(LogEntry {
                display,
                exit_code: None,
                stderr,
                duration: started.elapsed(),
                background: mode == Mode::Background,
                dry_run: false,
                at: unix_now(),
            });
            return Err(GitError::Cancelled);
        };
        let status = status.map_err(|e| self.spawn_failed(&display, mode, started, e))?;
        let stderr = readable(&stderr_bytes);
        self.log.push(LogEntry {
            display: display.clone(),
            exit_code: status.code(),
            stderr: stderr.clone(),
            duration: started.elapsed(),
            background: mode == Mode::Background,
            dry_run: false,
            at: unix_now(),
        });
        if status.success() {
            Ok(stdout)
        } else {
            Err(GitError::Failed {
                command: display,
                code: status.code(),
                stderr: self.both(&stdout, stderr),
            })
        }
    }

    /// As [`Runner::run_piped`], awaited.
    #[cfg(test)]
    pub async fn run_piped_async<I, S>(
        &self,
        args: I,
        input: &[u8],
        on_line: &mut (dyn FnMut(&str) + Send),
        progress: &Progress,
    ) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.run_piped(args, input, on_line, progress)
    }

    /// As [`Runner::run_piped`], awaited: each line of stdout goes to `on_line` as it arrives
    /// and `progress.cancel()` kills the program. The calling thread is free while it runs.
    #[cfg(not(test))]
    pub async fn run_piped_async<I, S>(
        &self,
        args: I,
        input: &[u8],
        on_line: &mut (dyn FnMut(&str) + Send),
        progress: &Progress,
    ) -> Result<Vec<u8>, GitError>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        use smol::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
        let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
        let display = format!(
            "{} [stdin: {} bytes]",
            display_command(&self.program, &args),
            input.len()
        );
        let started = Instant::now();
        let mut child = self
            .async_command(&args, Mode::User, true)
            .spawn()
            .map_err(|e| self.spawn_failed(&display, Mode::User, started, e))?;
        let mut stdin = child.stdin.take().expect("stdin was piped");
        let out = child.stdout.take().expect("stdout was piped");
        let mut err = child.stderr.take().expect("stderr was piped");
        let work = async move {
            let write = async move {
                let _ = stdin.write_all(input).await;
                let _ = stdin.close().await;
            };
            let read_out = async {
                let mut stdout = Vec::new();
                let mut reader = smol::io::BufReader::new(out);
                let mut line = String::new();
                while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                    stdout.extend_from_slice(line.as_bytes());
                    on_line(line.trim_end_matches(['\r', '\n']));
                    line.clear();
                }
                stdout
            };
            let read_err = async {
                let mut buf = Vec::new();
                let _ = err.read_to_end(&mut buf).await;
                buf
            };
            let ((stdout, stderr), _) =
                smol::future::zip(smol::future::zip(read_out, read_err), write).await;
            // `child` moves in here: dropping this future on cancel kills the program.
            let status = child.status().await;
            Some((stdout, stderr, status))
        };
        let cancel = async {
            while !progress.is_cancelled() {
                smol::Timer::after(Duration::from_millis(20)).await;
            }
            None
        };
        let Some((stdout, stderr_bytes, status)) = smol::future::or(work, cancel).await else {
            self.log.push(LogEntry {
                display,
                exit_code: None,
                stderr: "(cancelled)".to_string(),
                duration: started.elapsed(),
                background: false,
                dry_run: false,
                at: unix_now(),
            });
            return Err(GitError::Cancelled);
        };
        let status = status.map_err(|e| self.spawn_failed(&display, Mode::User, started, e))?;
        let stderr = readable(&stderr_bytes);
        self.log.push(LogEntry {
            display: display.clone(),
            exit_code: status.code(),
            stderr: self.logged(&stderr),
            duration: started.elapsed(),
            background: false,
            dry_run: false,
            at: unix_now(),
        });
        if status.success() {
            Ok(stdout)
        } else {
            Err(GitError::Failed {
                command: display,
                code: status.code(),
                stderr,
            })
        }
    }

    /// In a dry run, records a user command instead of running it.
    fn skip(&self, args: &[OsString], mode: Mode) -> bool {
        if !self.dry_run || mode != Mode::User {
            return false;
        }
        self.log.push(LogEntry {
            display: display_command(&self.program, args),
            exit_code: None,
            stderr: String::new(),
            duration: Duration::ZERO,
            background: false,
            dry_run: true,
            at: unix_now(),
        });
        true
    }

    fn command(&self, args: &[OsString], mode: Mode) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.current_dir(&self.dir)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Parsed output must not be translated.
            .env("LC_ALL", "C")
            .env("LANG", "C");
        // The folder says which repository is meant. The app may be started from a git hook or a
        // shell that has these set, and git would follow them to another repository instead.
        for name in REPO_VARS {
            cmd.env_remove(name);
        }
        #[cfg(test)]
        cmd.env(CEILING, ceiling());
        cmd.envs(self.env.iter().map(|(k, v)| (k, v)));
        if mode == Mode::Background {
            // Never take index.lock behind the user's own git, and never block on a prompt: git's or
            // gh's own, a window of Git Credential Manager, or ssh's askpass program.
            cmd.env("GIT_OPTIONAL_LOCKS", "0")
                .env("GIT_TERMINAL_PROMPT", "0")
                .env("GCM_INTERACTIVE", "never")
                .env("GIT_ASKPASS", "")
                .env("SSH_ASKPASS_REQUIRE", "never")
                .env("GH_PROMPT_DISABLED", "1");
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd
    }
}

#[cfg(test)]
mod tests;
