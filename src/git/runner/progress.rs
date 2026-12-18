//! A long command's progress line and cancel flag, and how a command is shown in the log.

use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, Mutex};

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
    pub(super) fn set_text(&self, text: String) {
        if let Ok(mut t) = self.text.lock() {
            *t = text;
        }
    }
    pub(super) fn set_line(&self, line: String) {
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
