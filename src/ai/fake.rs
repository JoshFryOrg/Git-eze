//! A stand-in `claude` (or `codex`) for tests (like `FakeGh` and `FakeJosh`): records its arguments, the
//! `CLAUDE*` environment and stdin, and answers with a chosen fixture. It never calls a model.
//!
//! - `--version` prints a version.
//! - `auth ...` and `login ...` print `status.out` and exits with `status.code` (default 0).
//! - anything else saves stdin, sleeps `sleep` seconds if set, prints `reply.out` and exits with
//!   `exit.code` (default 0).

use std::path::PathBuf;

pub struct FakeClaude {
    pub dir: tempfile::TempDir,
    pub program: PathBuf,
}

impl FakeClaude {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        let program = {
            let p = dir.path().join("claude.cmd");
            std::fs::write(
                &p,
                "@echo off\r\n\
                 set D=%~dp0\r\n\
                 >>\"%D%args.txt\" echo %*\r\n\
                 if \"%1\"==\"--version\" (\r\n\
                   echo 2.1.346 ^(Claude Code^)\r\n\
                   exit /b 0\r\n\
                 )\r\n\
                 if \"%1\"==\"login\" goto :status\r\n\
                 if \"%1\"==\"auth\" goto :status\r\n\
                 goto :call\r\n\
                 :status\r\n\
                   if exist \"%D%status.out\" type \"%D%status.out\"\r\n\
                   if exist \"%D%status.err\" type \"%D%status.err\" 1>&2\r\n\
                   set C=0\r\n\
                   if exist \"%D%status.code\" set /p C=<\"%D%status.code\"\r\n\
                   goto :end_status\r\n\
                 :call\r\n\
                 set >\"%D%env.txt\"\r\n\
                 more >\"%D%stdin.txt\"\r\n\
                 if exist \"%D%sleep\" (\r\n\
                   set /p S=<\"%D%sleep\"\r\n\
                   call ping -n %%S%% 127.0.0.1 >nul\r\n\
                 )\r\n\
                 if exist \"%D%call.err\" type \"%D%call.err\" 1>&2\r\n\
                 if exist \"%D%reply.out\" type \"%D%reply.out\"\r\n\
                 set C=0\r\n\
                 if exist \"%D%exit.code\" set /p C=<\"%D%exit.code\"\r\n\
                 exit /b %C%\r\n\
                 :end_status\r\n\
                 exit /b %C%\r\n",
            )
            .unwrap();
            p
        };
        #[cfg(unix)]
        let program = {
            let p = dir.path().join("claude");
            std::fs::write(
                &p,
                "#!/bin/sh\n\
                 d=$(dirname \"$0\")\n\
                 echo \"$*\" >> \"$d/args.txt\"\n\
                 if [ \"$1\" = --version ]; then echo '2.1.346 (Claude Code)'; exit 0; fi\n\
                 if [ \"$1\" = auth ] || [ \"$1\" = login ]; then\n\
                   [ -f \"$d/status.out\" ] && cat \"$d/status.out\"\n\
                   [ -f \"$d/status.err\" ] && cat \"$d/status.err\" >&2\n\
                   exit $(cat \"$d/status.code\" 2>/dev/null || echo 0)\n\
                 fi\n\
                 env > \"$d/env.txt\"\n\
                 cat > \"$d/stdin.txt\"\n\
                 [ -f \"$d/sleep\" ] && sleep $(cat \"$d/sleep\")\n\
                 [ -f \"$d/call.err\" ] && cat \"$d/call.err\" >&2\n\
                 [ -f \"$d/reply.out\" ] && cat \"$d/reply.out\"\n\
                 exit $(cat \"$d/exit.code\" 2>/dev/null || echo 0)\n",
            )
            .unwrap();
            crate::git::repo::testutil::make_executable(&p);
            p
        };
        Self { dir, program }
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.dir.path().join(name), text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }

    /// The `stream-json` lines the next call prints.
    pub fn reply(&self, lines: &str) {
        self.write("reply.out", lines);
    }

    pub fn exit_code(&self, code: i32) {
        self.write("exit.code", &code.to_string());
    }

    /// Wait this long before answering (for timeout and cancel).
    pub fn sleep_secs(&self, secs: u32) {
        // ping -n N waits N-1 seconds.
        let n = if cfg!(windows) { secs + 1 } else { secs };
        self.write("sleep", &n.to_string());
    }

    /// What `auth status` prints and its exit code.
    pub fn status(&self, json: &str, code: i32) {
        self.write("status.out", json);
        self.write("status.code", &code.to_string());
    }

    /// What a call prints to stderr.
    pub fn call_error(&self, text: &str) {
        self.write("call.err", text);
    }

    /// What the status prints to stderr.
    pub fn status_error(&self, text: &str) {
        self.write("status.err", text);
    }

    /// Every call's arguments, one line each.
    pub fn args(&self) -> String {
        self.read("args.txt")
    }

    /// The last call's stdin.
    pub fn stdin(&self) -> String {
        self.read("stdin.txt")
    }

    /// The last call's environment.
    pub fn env(&self) -> String {
        self.read("env.txt")
    }
}
