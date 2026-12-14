//! The app's own settings and recent repositories, as TOML in the OS config directory. Nothing secret is
//! ever stored here: credentials stay with git and gh.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const MAX_RECENT: usize = 12;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Path to `git`; `None` means `git` on `PATH`.
    pub git_path: Option<PathBuf>,
    /// Path to `gh`; `None` means `gh` on `PATH`.
    pub gh_path: Option<PathBuf>,
    /// Turn off author pictures (fetched from GitHub or Gravatar; Gravatar is sent a hash of the
    /// author's email).
    pub no_avatars: bool,
    /// `theme = "dark"` (the default) or `"light"`.
    pub theme: ThemeChoice,
    /// Most recent first.
    pub recent: Vec<PathBuf>,
    /// How Pull integrates the upstream: `"ff-if-possible"` (default), `"ff-only"` or `"rebase"`.
    pub pull_mode: crate::git::branch_ops::PullMode,
    /// Minutes between background fetches of every remote; `0` (the default) turns it off.
    pub fetch_interval_minutes: u32,
}

/// Overrides the settings folder, so a test run or an agent's run of the app never touches the user's real
/// settings and recent list.
pub const CONFIG_DIR_ENV: &str = "RUSTYGIT_CONFIG_DIR";
/// Overrides the cache folder (author pictures), for the same reason.
pub const CACHE_DIR_ENV: &str = "RUSTYGIT_CACHE_DIR";

/// An override from the environment wins over the OS default; an empty value counts as unset.
pub fn dir_with_override(
    value: Option<std::ffi::OsString>,
    default: impl FnOnce() -> Option<PathBuf>,
) -> Option<PathBuf> {
    match value {
        Some(v) if !v.is_empty() => Some(PathBuf::from(v)),
        _ => default(),
    }
}

/// The settings folder: `RUSTYGIT_CONFIG_DIR`, else the OS config dir. Read once per run.
pub fn config_dir() -> Option<PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        dir_with_override(std::env::var_os(CONFIG_DIR_ENV), || {
            directories::ProjectDirs::from("", "", "RustyGit").map(|d| d.config_dir().to_path_buf())
        })
    })
    .clone()
}

/// The cache folder: `RUSTYGIT_CACHE_DIR`, else the OS cache dir. Read once per run.
pub fn cache_dir() -> Option<PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        dir_with_override(std::env::var_os(CACHE_DIR_ENV), || {
            directories::ProjectDirs::from("", "", "RustyGit").map(|d| d.cache_dir().to_path_buf())
        })
    })
    .clone()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    Dark,
    Light,
}

impl Settings {
    pub fn git(&self) -> PathBuf {
        self.git_path
            .clone()
            .unwrap_or_else(|| PathBuf::from("git"))
    }

    pub fn gh(&self) -> PathBuf {
        self.gh_path.clone().unwrap_or_else(|| PathBuf::from("gh"))
    }

    /// Moves `repo` to the front of the recent list.
    pub fn touch_recent(&mut self, repo: &Path) {
        self.recent.retain(|p| p != repo);
        self.recent.insert(0, repo.to_path_buf());
        self.recent.truncate(MAX_RECENT);
    }

    pub fn file() -> Option<PathBuf> {
        config_dir().map(|d| d.join("settings.toml"))
    }

    pub fn load() -> Self {
        Self::file()
            .map(|f| Self::load_from(&f))
            .unwrap_or_default()
    }

    /// A missing or unreadable file gives defaults; a broken file is logged, never fatal.
    pub fn load_from(file: &Path) -> Self {
        match std::fs::read_to_string(file) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                tracing::warn!("ignoring unreadable settings {}: {e}", file.display());
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        if let Some(f) = Self::file()
            && let Err(e) = self.save_to(&f)
        {
            tracing::warn!("could not save settings to {}: {e}", f.display());
        }
    }

    pub fn save_to(&self, file: &Path) -> anyhow::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Write then rename, so a crash mid-write never leaves a truncated file.
        let tmp = file.with_extension("toml.tmp");
        std::fs::write(&tmp, toml::to_string_pretty(self)?)?;
        std::fs::rename(tmp, file)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_list_dedupes_and_caps() {
        let mut s = Settings::default();
        for i in 0..20 {
            s.touch_recent(Path::new(&format!("/r{i}")));
        }
        s.touch_recent(Path::new("/r5"));
        assert_eq!(s.recent.len(), MAX_RECENT);
        assert_eq!(s.recent[0], PathBuf::from("/r5"));
        assert_eq!(
            s.recent
                .iter()
                .filter(|p| p.as_path() == Path::new("/r5"))
                .count(),
            1
        );
    }

    #[test]
    fn env_override_wins_and_empty_is_unset() {
        let default = || Some(PathBuf::from("/os/default"));
        assert_eq!(
            dir_with_override(Some("/scratch/cfg".into()), default),
            Some(PathBuf::from("/scratch/cfg"))
        );
        assert_eq!(
            dir_with_override(Some("".into()), default),
            Some(PathBuf::from("/os/default"))
        );
        assert_eq!(
            dir_with_override(None, default),
            Some(PathBuf::from("/os/default"))
        );
        assert_eq!(dir_with_override(None, || None), None);
    }

    #[test]
    fn theme_defaults_to_dark_and_reads_light() {
        assert_eq!(Settings::default().theme, ThemeChoice::Dark);
        let s: Settings = toml::from_str("theme = \"light\"").unwrap();
        assert_eq!(s.theme, ThemeChoice::Light);
    }

    #[test]
    fn round_trips_and_survives_garbage() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("sub/settings.toml");
        let mut s = Settings::default();
        s.touch_recent(Path::new("/a b"));
        s.git_path = Some("/opt/git".into());
        s.theme = ThemeChoice::Light;
        s.save_to(&f).unwrap();
        assert_eq!(Settings::load_from(&f), s);
        std::fs::write(&f, "this is = = not toml").unwrap();
        assert_eq!(Settings::load_from(&f), Settings::default());
        assert_eq!(
            Settings::load_from(&tmp.path().join("missing")),
            Settings::default()
        );
    }
}
