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
            *t = hide_passwords(&text);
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
        .map(hide_passwords)
}

/// `text` with the password of every address in it (`https://name:password@host`) replaced by
/// `***`: what the log, an error or a progress line may show. A long name alone is a token.
pub fn hide_passwords(text: &str) -> String {
    /// No service's user name is this long; the shortest tokens are longer.
    const TOKEN: usize = 32;
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("://") {
        let (before, after) = rest.split_at(i + 3);
        out.push_str(before);
        let host_end = after
            .find(|c: char| c == '/' || c == '\\' || c == '\'' || c == '"' || c.is_whitespace())
            .unwrap_or(after.len());
        match after[..host_end].rfind('@') {
            Some(at) => {
                match after[..at].split_once(':') {
                    Some((name, _)) => {
                        out.push_str(name);
                        out.push_str(":***");
                    }
                    None if at >= TOKEN => out.push_str("***"),
                    None => out.push_str(&after[..at]),
                }
                rest = &after[at..];
            }
            None => rest = after,
        }
    }
    out.push_str(rest);
    out
}

/// A program's stderr as text for the log and for errors.
pub(super) fn readable(stderr: &[u8]) -> String {
    hide_passwords(String::from_utf8_lossy(stderr).trim_end())
}

/// Quotes a command for display so it can be pasted into a POSIX shell. A password in an
/// address is not shown.
pub fn display_command(program: &Path, args: &[OsString]) -> String {
    let name = program
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut out = name;
    for a in args {
        out.push(' ');
        out.push_str(&shell_quote(&hide_passwords(&a.to_string_lossy())));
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
