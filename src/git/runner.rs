//! Runs the user's own `git` binary. Every call is an argument vector (never a shell string) and is
//! recorded in the [`CommandLog`].

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::GitError;

/// One finished command, as shown in the command log panel.
#[derive(Clone, Debug)]
pub struct LogEntry {
    /// The command line as the user could paste it into a terminal.
    pub display: String,
    pub exit_code: Option<i32>,
    pub stderr: String,
    pub duration: Duration,
    /// Started by the app on its own (refresh, graph), rather than by a user action.
    pub background: bool,
    /// Not run: a dry run recorded it instead ([`Runner::dry_run`]).
    pub dry_run: bool,
    /// When it finished, in Unix seconds (the undo timeline orders by it).
    pub at: i64,
}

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

/// Now, in Unix seconds.
fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Shared, append-only list of every command the app ran.
#[derive(Clone, Default)]
pub struct CommandLog {
    inner: Arc<Mutex<Vec<LogEntry>>>,
}

impl CommandLog {
    pub fn push(&self, entry: LogEntry) {
        // One line per command at debug level, with how long it took, so idle activity can be counted and a
        // refresh timed from a log file (`RUST_LOG=git_eze::cmd=debug GIT_EZE_LOG_FILE=...`).
        tracing::debug!(
            target: "git_eze::cmd",
            background = entry.background,
            ms = entry.duration.as_millis() as u64,
            "{}",
            entry.display
        );
        if let Ok(mut log) = self.inner.lock() {
            log.push(entry);
        }
    }

    pub fn snapshot(&self) -> Vec<LogEntry> {
        self.inner.lock().map(|l| l.clone()).unwrap_or_default()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.inner.lock().map(|l| l.len()).unwrap_or(0)
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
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
}

impl Runner {
    pub fn new(program: impl Into<PathBuf>, dir: impl Into<PathBuf>, log: CommandLog) -> Self {
        Self {
            program: program.into(),
            dir: dir.into(),
            log,
            env: Vec::new(),
            dry_run: false,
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
        self.run_accepting_inner(args, mode, input, ok, false)
    }

    /// Credential-helper output is secret: discard stderr before logging or returning errors.
    pub fn credential_fill(&self, input: &[u8]) -> Result<Vec<u8>, GitError> {
        self.run_accepting_inner(
            [
                "-c",
                "core.askPass=",
                "-c",
                "credential.interactive=false",
                "credential",
                "fill",
            ],
            Mode::Background,
            Some(input),
            &[0],
            true,
        )
    }

    fn run_accepting_inner<I, S>(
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
        // One code path: the blocking form waits on the async one (the command line, tests).
        smol::block_on(self.run_inner_async(args, mode, input, ok, sensitive))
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
            String::from_utf8_lossy(&output.stderr)
                .trim_end()
                .to_string()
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
        let stderr = String::from_utf8_lossy(&stderr_bytes)
            .trim_end()
            .to_string();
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
        let mut stderr = String::from_utf8_lossy(&stderr_bytes)
            .trim_end()
            .to_string();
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
                stderr,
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
        let mut stderr = String::from_utf8_lossy(&stderr_bytes)
            .trim_end()
            .to_string();
        if cancelled {
            stderr = "(cancelled)".to_string();
        }
        self.log.push(LogEntry {
            display: display.clone(),
            exit_code: status.code(),
            stderr: stderr.clone(),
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

    /// As [`Runner::credential_fill`], awaited.
    pub async fn credential_fill_async(&self, input: &[u8]) -> Result<Vec<u8>, GitError> {
        self.run_inner_async(
            [
                "-c",
                "core.askPass=",
                "-c",
                "credential.interactive=false",
                "credential",
                "fill",
            ],
            Mode::Background,
            Some(input),
            &[0],
            true,
        )
        .await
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
        let stderr = String::from_utf8_lossy(&stderr_bytes)
            .trim_end()
            .to_string();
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
        let stderr = String::from_utf8_lossy(&stderr_bytes)
            .trim_end()
            .to_string();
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
                stderr,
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
        let stderr = String::from_utf8_lossy(&stderr_bytes)
            .trim_end()
            .to_string();
        self.log.push(LogEntry {
            display: display.clone(),
            exit_code: status.code(),
            stderr: stderr.clone(),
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
            .env("LANG", "C")
            .envs(self.env.iter().map(|(k, v)| (k, v)));
        if mode == Mode::Background {
            // Never take index.lock behind the user's own git, and never block on a prompt (git's
            // or gh's).
            cmd.env("GIT_OPTIONAL_LOCKS", "0")
                .env("GIT_TERMINAL_PROMPT", "0")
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

/// What a long command is doing now, shared between the thread running it and the UI.
#[derive(Clone, Default)]
pub struct Progress {
    inner: Arc<(Mutex<String>, std::sync::atomic::AtomicBool)>,
    /// Everything written to stderr so far (gh's browser sign-in prints its one-time code there).
    text: Arc<Mutex<String>>,
}

impl Progress {
    pub fn line(&self) -> String {
        self.inner.0.lock().map(|l| l.clone()).unwrap_or_default()
    }
    /// Everything the command has written to stderr so far.
    pub fn text(&self) -> String {
        self.text.lock().map(|t| t.clone()).unwrap_or_default()
    }
    fn set_text(&self, text: String) {
        if let Ok(mut t) = self.text.lock() {
            *t = text;
        }
    }
    fn set_line(&self, line: String) {
        if let Ok(mut l) = self.inner.0.lock() {
            *l = line;
        }
    }
    /// Asks the running command to stop (it is killed).
    pub fn cancel(&self) {
        self.inner
            .1
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.inner.1.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// The last non-empty line of git's stderr so far. Progress meters redraw with `\r`, so both
/// `\r` and `\n` end a line; a trailing partial line counts once it has text.
pub fn last_progress_line(bytes: &[u8]) -> Option<String> {
    String::from_utf8_lossy(bytes)
        .split(['\r', '\n'])
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .map(str::to_string)
}

/// Quotes a command for display so it can be pasted into a POSIX shell.
pub fn display_command(program: &Path, args: &[OsString]) -> String {
    let name = program
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut out = name;
    for a in args {
        out.push(' ');
        out.push_str(&shell_quote(&a.to_string_lossy()));
    }
    out
}

fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:@%+,".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_dry_run_records_user_commands_and_still_runs_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let mut r = super::Runner::new("git", tmp.path(), super::CommandLog::default());
        r.dry_run = true;
        // A user command is recorded, not run (an init would make a .git folder).
        assert!(r.run(["init", "-q"], super::Mode::User).unwrap().is_empty());
        assert!(!tmp.path().join(".git").exists());
        // A read still runs.
        assert!(
            !r.run(["--version"], super::Mode::Background)
                .unwrap()
                .is_empty()
        );
        let log = r.log.snapshot();
        assert!(log[0].dry_run && log[0].exit_code.is_none());
        assert!(!log[1].dry_run && log[1].exit_code == Some(0));
    }

    use super::*;

    #[test]
    fn quotes_only_when_needed() {
        let args: Vec<OsString> = ["log", "--format=%H", "a b", "it's"]
            .iter()
            .map(OsString::from)
            .collect();
        assert_eq!(
            display_command(Path::new("/usr/bin/git"), &args),
            r"git log --format=%H 'a b' 'it'\''s'"
        );
    }

    #[test]
    fn progress_line_is_the_last_redraw() {
        let err = b"Cloning into 'x'...\nReceiving objects:  10% (1/10)\rReceiving objects: 100% (10/10), done.\r\n";
        assert_eq!(
            last_progress_line(err).as_deref(),
            Some("Receiving objects: 100% (10/10), done.")
        );
        assert_eq!(last_progress_line(b"\r\n"), None);
    }

    #[test]
    fn streams_and_cancels() {
        let log = CommandLog::default();
        let r = Runner::new("git", std::env::temp_dir(), log.clone());
        let p = Progress::default();
        assert!(r.run_streaming(["--version"], Mode::Background, &p).is_ok());
        let p = Progress::default();
        p.cancel();
        // `git var -l`-style quick commands may finish before the kill; either way it is logged.
        let res = r.run_streaming(["--version"], Mode::Background, &p);
        assert!(res.is_ok() || matches!(res, Err(GitError::Cancelled)));
        assert_eq!(log.len(), 2);
    }

    #[test]
    fn records_failures_in_the_log() {
        let log = CommandLog::default();
        let r = Runner::new("git", std::env::temp_dir(), log.clone());
        let err = r
            .run(["definitely-not-a-git-command"], Mode::Background)
            .unwrap_err();
        assert!(matches!(err, GitError::Failed { .. }));
        assert_eq!(log.len(), 1);
        assert_ne!(log.snapshot()[0].exit_code, Some(0));
    }
}
