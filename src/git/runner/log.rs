//! The command log: every command the app ran, for the log panel and the undo timeline.

use std::sync::{Arc, Mutex};
use std::time::Duration;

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

/// Now, in Unix seconds.
pub(crate) fn unix_now() -> i64 {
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
