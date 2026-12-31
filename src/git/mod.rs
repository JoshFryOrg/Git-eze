//! Everything Git, done by running the user's own `git` binary and parsing its machine formats.

/// Tests call the async git functions one at a time: `repo.status().wait()` runs the future to its end on the
/// calling thread. Test code only; the app awaits them.
#[cfg(test)]
pub trait Wait: std::future::Future + Sized {
    fn wait(self) -> Self::Output {
        smol::block_on(self)
    }
}
#[cfg(test)]
impl<F: std::future::Future> Wait for F {}

pub mod backup;
pub mod bisect;
pub mod blame;
pub mod blob;
pub mod branch_ops;
pub mod compare;
pub mod conflict;
pub mod credentials;
pub mod diff;
pub mod discarded;
pub mod file_history;
pub mod history;
pub mod hooks;
pub mod large;
pub mod lfs;
pub mod log;
pub mod oid;
pub mod ops;
pub mod other_branch;
pub mod patch;
pub mod preview;
pub mod problem;
pub mod pulls;
pub mod push_config;
pub mod rebase;
pub mod reflog;
pub mod refs;
pub mod repo;
pub mod risky;
pub mod runner;
pub mod saved_login;
pub mod search;
pub mod signing;
pub mod split_commits;
pub mod stack;
pub mod stash;
pub mod status;
pub mod submodule;
pub mod switch;
pub mod tidy;
pub mod timeline;
pub mod trailers;
pub mod why;
pub mod worktree;

use std::path::PathBuf;

pub use oid::ObjectFormat;
pub use runner::{CommandLog, Mode, Runner};

/// Oldest git whose machine formats the parsers are written against.
pub const MIN_VERSION: (u32, u32) = (2, 35);

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("could not start {program:?}: {source}")]
    Spawn {
        program: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("`{command}` failed ({}): {stderr}", code.map_or("killed".to_string(), |c| format!("exit {c}")))]
    Failed {
        command: String,
        code: Option<i32>,
        stderr: String,
    },
    #[error("could not read {what} output: {detail}")]
    Parse { what: &'static str, detail: String },
    #[error("cancelled")]
    Cancelled,
    #[error("{0}")]
    Other(String),
}

/// Reads `git version 2.56.0.windows.2` (and vendor variants) into `(major, minor)`.
pub fn parse_version(out: &str) -> Option<(u32, u32)> {
    let v = out.trim().strip_prefix("git version ")?;
    let mut parts = v.split(|c: char| !c.is_ascii_digit());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_versions() {
        assert_eq!(
            parse_version("git version 2.56.0.windows.2\n"),
            Some((2, 56))
        );
        assert_eq!(
            parse_version("git version 2.39.5 (Apple Git-154)"),
            Some((2, 39))
        );
        assert_eq!(parse_version("nonsense"), None);
    }
}
