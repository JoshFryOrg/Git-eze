//! The app's own settings and recent repositories, as TOML in the OS config directory. Nothing secret is
//! ever stored here: credentials stay with git and gh.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const MAX_RECENT: usize = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    /// Repositories pinned to the top of the welcome screen and the repository switcher.
    pub pinned: Vec<PathBuf>,
    /// The interface font; `None` keeps the theme's own.
    pub ui_font: Option<String>,
    /// The font for diffs and code; `None` keeps the theme's own.
    pub mono_font: Option<String>,
    /// Interface scale in percent (the base text size), 100 by default.
    pub ui_scale: u32,
    /// The base branch "Start a pull request" suggests; `None` means the repository's default.
    pub default_pr_base: Option<String>,
    /// Also walk refs other tools keep outside branches, remote branches and tags (off by
    /// default: they fill the graph with unrelated commits).
    pub show_private_refs: bool,
    /// Reopen the windows and tabs of the last session at start (on by default).
    pub restore_session: bool,
    /// Turn off the daily check for new versions of RustyGit, git, gh and josh (phase 13c).
    pub no_update_check: bool,
    /// When on, switching tabs or opening a repository also switches the account the user's
    /// terminals use (`gh auth switch` in their own gh config) to that repository's account, when
    /// it is signed in there (phase 13e). Off by default.
    pub terminals_follow_account: bool,
    /// Choices remembered for each repository, by its folder ([`Settings::repo`]).
    pub repos: std::collections::BTreeMap<String, RepoPrefs>,
    /// Panel widths and graph columns, as the user last dragged and chose them.
    pub layout: LayoutPrefs,
    /// Write git's commit-graph cache by itself when a large repository's history loads slowly
    /// (on by default; `git commit-graph write --reachable` only adds files under
    /// `objects/info`).
    pub auto_commit_graph: bool,
    /// The first-launch welcome (open a repository, sign in, pick a theme) was finished or
    /// skipped, so it never shows by itself again (phase 18c).
    pub welcome_done: bool,
}

/// A column of the commit graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GraphColumn {
    Refs,
    Graph,
    Message,
    Author,
    Date,
    Sha,
}

impl GraphColumn {
    /// Every column, left to right.
    pub const ALL: [GraphColumn; 6] = [
        GraphColumn::Refs,
        GraphColumn::Graph,
        GraphColumn::Message,
        GraphColumn::Author,
        GraphColumn::Date,
        GraphColumn::Sha,
    ];
}

/// Panel widths and graph columns (`[layout]` in settings).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutPrefs {
    pub sidebar_width: f32,
    pub detail_width: f32,
    /// Columns the user hid (the message column is always shown).
    pub hidden_columns: Vec<GraphColumn>,
    pub refs_width: f32,
    pub author_width: f32,
    pub date_width: f32,
    /// The graph column's width as the user dragged it; 0 sizes it to the lanes.
    pub graph_width: f32,
    pub sha_width: f32,
    /// The left panel is folded to a rail of icons (also forced on a narrow window).
    pub sidebar_folded: bool,
}

impl Default for LayoutPrefs {
    fn default() -> Self {
        Self {
            sidebar_width: 240.,
            detail_width: 320.,
            hidden_columns: Vec::new(),
            refs_width: 170.,
            author_width: 110.,
            date_width: 100.,
            graph_width: 0.,
            sha_width: 72.,
            sidebar_folded: false,
        }
    }
}

/// What the app remembers about one repository.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RepoPrefs {
    /// Which pull requests the left panel lists (D8).
    pub pr_filter: crate::app::github_state::PrFilter,
    /// The full ref (`refs/heads/main`) whose first-parent line keeps the graph's leftmost lane
    /// ("Pin to left", D9).
    pub pinned_branch: Option<String>,
    /// The GitHub account gh uses for this repository (D15); `None` is gh's own active account.
    pub gh_account: Option<GhAccount>,
    /// Left panel sections the user closed (`local`, `remote`, `tags`, ...).
    pub collapsed: Vec<String>,
    /// The graph table's column widths in this repository, once the user resized one.
    pub columns: Option<ColumnWidths>,
    /// The whitespace differences diffs leave out ("Ignore whitespace" and its More menu).
    pub diff_whitespace: crate::git::diff::Whitespace,
}

/// The graph table's resizable column widths, remembered per repository.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColumnWidths {
    pub refs: f32,
    pub author: f32,
    pub date: f32,
    pub graph: f32,
    pub sha: f32,
}

impl LayoutPrefs {
    /// The column widths in these prefs.
    pub fn columns(&self) -> ColumnWidths {
        ColumnWidths {
            refs: self.refs_width,
            author: self.author_width,
            date: self.date_width,
            graph: self.graph_width,
            sha: self.sha_width,
        }
    }

    /// These prefs with `c`'s column widths.
    pub fn with_columns(mut self, c: ColumnWidths) -> Self {
        self.refs_width = c.refs;
        self.author_width = c.author;
        self.date_width = c.date;
        self.graph_width = c.graph;
        self.sha_width = c.sha;
        self
    }
}

/// A GitHub account chosen for one repository: its login (shown) and the gh config folder it is
/// signed in to (`None` for the user's own gh config). Never a token.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GhAccount {
    pub login: String,
    pub config_dir: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            git_path: None,
            gh_path: None,
            no_avatars: false,
            theme: ThemeChoice::default(),
            recent: Vec::new(),
            pull_mode: Default::default(),
            fetch_interval_minutes: 0,
            pinned: Vec::new(),
            ui_font: None,
            mono_font: None,
            ui_scale: DEFAULT_SCALE,
            default_pr_base: None,
            show_private_refs: false,
            restore_session: true,
            no_update_check: false,
            terminals_follow_account: false,
            repos: Default::default(),
            layout: LayoutPrefs::default(),
            auto_commit_graph: true,
            welcome_done: false,
        }
    }
}

/// The interface scale bounds, in percent.
pub const DEFAULT_SCALE: u32 = 100;
pub const MIN_SCALE: u32 = 50;
pub const MAX_SCALE: u32 = 300;

/// Overrides the settings folder, so a test run or an agent's run of the app never touches the user's real
/// settings and recent list.
pub const CONFIG_DIR_ENV: &str = "RUSTYGIT_CONFIG_DIR";
/// Overrides the cache folder (author pictures), for the same reason.
pub const CACHE_DIR_ENV: &str = "RUSTYGIT_CACHE_DIR";

/// Overrides the data folder (the josh program the app installs, folder views), for the same
/// reason.
pub const DATA_DIR_ENV: &str = "RUSTYGIT_DATA_DIR";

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

/// The data folder: `RUSTYGIT_DATA_DIR`, else the OS local data dir. Holds what must survive a
/// cache clean: programs the app installed (`tools/`) and folder views (`josh-views/`), which can
/// carry commits not yet written back. Read once per run.
pub fn data_dir() -> Option<PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        dir_with_override(std::env::var_os(DATA_DIR_ENV), || {
            directories::ProjectDirs::from("", "", "RustyGit")
                .map(|d| d.data_local_dir().to_path_buf())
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
    /// A deep blue dark theme.
    Midnight,
    /// A warm, paper-coloured light theme.
    Paper,
    /// Follow the operating system's light or dark appearance (Dark or Light).
    System,
}

impl ThemeChoice {
    /// Every choice, in the order the settings page and the cycle command use.
    pub const ALL: [ThemeChoice; 5] = [
        ThemeChoice::Dark,
        ThemeChoice::Light,
        ThemeChoice::Midnight,
        ThemeChoice::Paper,
        ThemeChoice::System,
    ];

    /// The next choice in [`Self::ALL`], wrapping round.
    pub fn next(self) -> ThemeChoice {
        let i = Self::ALL.iter().position(|c| *c == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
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

    /// The interface scale, kept within bounds whatever the file says.
    pub fn scale(&self) -> u32 {
        self.ui_scale.clamp(MIN_SCALE, MAX_SCALE)
    }

    /// Pins or unpins a repository.
    pub fn toggle_pin(&mut self, repo: &Path) {
        if let Some(i) = self.pinned.iter().position(|p| p == repo) {
            self.pinned.remove(i);
        } else {
            self.pinned.push(repo.to_path_buf());
        }
    }

    /// What is remembered for `repo` (defaults when nothing is).
    pub fn repo(&self, repo: &Path) -> RepoPrefs {
        self.repos.get(&repo_key(repo)).cloned().unwrap_or_default()
    }

    /// Changes what is remembered for `repo`; an entry back at its defaults is dropped.
    pub fn update_repo(&mut self, repo: &Path, f: impl FnOnce(&mut RepoPrefs)) {
        let key = repo_key(repo);
        let mut prefs = self.repos.remove(&key).unwrap_or_default();
        f(&mut prefs);
        if prefs != RepoPrefs::default() {
            self.repos.insert(key, prefs);
        }
    }

    /// Recent repositories that are not pinned, most recent first.
    pub fn unpinned_recent(&self) -> impl Iterator<Item = &PathBuf> {
        self.recent.iter().filter(|p| !self.pinned.contains(p))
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

fn repo_key(repo: &Path) -> String {
    repo.to_string_lossy().into_owned()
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
    fn old_settings_files_still_load() {
        // A file written before phase 13: none of the new keys, every old one.
        let old = r#"
git_path = "/usr/bin/git"
no_avatars = true
theme = "light"
recent = ["/a", "/b"]
pull_mode = "rebase"
fetch_interval_minutes = 5
"#;
        let s: Settings = toml::from_str(old).unwrap();
        assert_eq!(s.git_path, Some(PathBuf::from("/usr/bin/git")));
        assert!(s.no_avatars);
        assert_eq!(s.theme, ThemeChoice::Light);
        assert_eq!(s.recent.len(), 2);
        assert_eq!(s.fetch_interval_minutes, 5);
        assert_eq!(s.ui_scale, DEFAULT_SCALE);
        assert!(s.restore_session);
        assert!(s.pinned.is_empty());
        assert!(!s.show_private_refs);
        assert!(!s.no_update_check, "update checks are on unless turned off");
        assert!(
            !s.terminals_follow_account,
            "terminals are left alone unless turned on"
        );
        // A phase 1 file with only the recent list.
        let s: Settings = toml::from_str("recent = []").unwrap();
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn new_fields_round_trip_and_scale_is_bounded() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("settings.toml");
        let mut s = Settings {
            theme: ThemeChoice::System,
            ui_font: Some("Inter".into()),
            mono_font: Some("JetBrains Mono".into()),
            ui_scale: 125,
            default_pr_base: Some("develop".into()),
            show_private_refs: true,
            restore_session: false,
            ..Default::default()
        };
        s.toggle_pin(Path::new("/p"));
        s.touch_recent(Path::new("/p"));
        s.touch_recent(Path::new("/q"));
        s.save_to(&f).unwrap();
        let back = Settings::load_from(&f);
        assert_eq!(back, s);
        assert_eq!(
            back.unpinned_recent().collect::<Vec<_>>(),
            [Path::new("/q")]
        );
        s.toggle_pin(Path::new("/p"));
        assert!(s.pinned.is_empty());
        s.ui_scale = 5;
        assert_eq!(s.scale(), MIN_SCALE);
        s.ui_scale = 900;
        assert_eq!(s.scale(), MAX_SCALE);
        assert!(!tmp.path().join("settings.toml.tmp").exists());
    }

    #[test]
    fn repo_choices_round_trip_and_defaults_are_dropped() {
        use crate::app::github_state::PrFilter;
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("settings.toml");
        let mut s = Settings::default();
        let (a, b) = (Path::new("C:\\repos\\a b"), Path::new("/r/b"));
        s.update_repo(a, |p| p.pr_filter = PrFilter::Assigned);
        s.update_repo(b, |p| p.pinned_branch = Some("refs/heads/main".into()));
        s.save_to(&f).unwrap();
        let back = Settings::load_from(&f);
        assert_eq!(back, s);
        assert_eq!(back.repo(a).pr_filter, PrFilter::Assigned);
        assert_eq!(
            back.repo(b).pinned_branch.as_deref(),
            Some("refs/heads/main")
        );
        assert_eq!(back.repo(Path::new("/other")), RepoPrefs::default());
        s.update_repo(a, |p| p.pr_filter = PrFilter::All);
        assert_eq!(s.repos.len(), 1);
    }

    #[test]
    fn a_repo_account_round_trips_and_old_entries_load() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("settings.toml");
        let mut s = Settings::default();
        let a = Path::new("/r/a");
        s.update_repo(a, |p| {
            p.gh_account = Some(GhAccount {
                login: "work".into(),
                config_dir: Some("/data/gh-accounts/1".into()),
            })
        });
        s.save_to(&f).unwrap();
        assert_eq!(Settings::load_from(&f), s);
        let old: Settings =
            toml::from_str("[repos.\"/r/b\"]\npinned_branch = \"refs/heads/x\"\n").unwrap();
        assert_eq!(old.repo(Path::new("/r/b")).gh_account, None);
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
