//! Claude accounts of the app's own (D5): each a config folder, `<data>/ai-accounts/claude/<n>`,
//! handed to `claude` as `CLAUDE_CONFIG_DIR`. The user signs it in with `claude auth login` in a
//! terminal the app opens; the app only ever reads `claude auth status`.

use std::path::{Path, PathBuf};

use crate::ai::{Profile, ProviderKind};
use crate::git::{CommandLog, GitError};

pub const ACCOUNTS_DIR: &str = "ai-accounts";

/// The folder holding a provider's accounts.
pub fn base(data_dir: &Path, provider: ProviderKind) -> PathBuf {
    data_dir.join(ACCOUNTS_DIR).join(provider.id())
}

/// A fresh, unused folder for one more account, numbered from 1 (the user's own Claude config
/// is the unnumbered default).
pub fn next_dir(data_dir: &Path, provider: ProviderKind) -> PathBuf {
    let b = base(data_dir, provider);
    (1u32..)
        .map(|n| b.join(n.to_string()))
        .find(|p| !p.exists())
        .expect("a free number")
}

/// A profile for an account folder, named after its number.
pub fn profile_for_dir(dir: &Path) -> Profile {
    let n = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Profile {
        id: format!("claude-{n}"),
        name: format!("Claude {n}"),
        account_dir: Some(dir.to_path_buf()),
        ..Profile::default()
    }
}

/// Makes the next account folder and opens a terminal running `claude auth login` in it.
/// Returns the folder, to add as a profile; the sign-in finishes in the terminal.
pub fn add(program: &Path, data_dir: &Path, log: &CommandLog) -> Result<PathBuf, GitError> {
    let dir = next_dir(data_dir, ProviderKind::Claude);
    std::fs::create_dir_all(&dir).map_err(|e| GitError::Other(e.to_string()))?;
    let mut argv = vec![program.to_string_lossy().into_owned()];
    argv.extend(crate::ai::claude::args::login(false));
    // Bridged until the AI calls are async (plans/async.md, A5).
    smol::block_on(crate::forge::github::accounts::start_in_terminal_env(
        &argv,
        &[("CLAUDE_CONFIG_DIR".into(), dir.as_os_str().to_owned())],
        log,
    ))?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_numbered_under_the_data_folder() {
        let t = tempfile::tempdir().unwrap();
        let one = next_dir(t.path(), ProviderKind::Claude);
        assert_eq!(one, t.path().join("ai-accounts").join("claude").join("1"));
        std::fs::create_dir_all(&one).unwrap();
        assert!(next_dir(t.path(), ProviderKind::Claude).ends_with("2"));
        let p = profile_for_dir(&one);
        assert_eq!(p.id, "claude-1");
        assert_eq!(p.account_dir.as_deref(), Some(one.as_path()));
    }
}
