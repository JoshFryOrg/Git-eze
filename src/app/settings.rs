//! The app's own settings and recent repositories, as TOML in the OS config directory. Nothing secret is
//! ever stored here: credentials stay with git and gh.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const MAX_RECENT: usize = 50;
/// How often the tab in front looks for new commits (maintainer, 2026-12-31: on, and oftener than
/// every 10 minutes).
pub const DEFAULT_FETCH_MINUTES: u32 = 2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Path to `git`; `None` means `git` on `PATH`.
    pub git_path: Option<PathBuf>,
    /// Path to `gh`; `None` means `gh` on `PATH`.
    pub gh_path: Option<PathBuf>,
    /// Path to `glab` (GitLab); `None` means `glab` on `PATH`.
    pub glab_path: Option<PathBuf>,
    /// Path to `az` (Azure DevOps, with its `azure-devops` extension); `None` means `az` on `PATH`.
    pub az_path: Option<PathBuf>,
    /// Path to `tea` (Gitea and Forgejo); `None` means `tea` on `PATH`.
    pub tea_path: Option<PathBuf>,
    /// Turn off author pictures (fetched from GitHub or Gravatar; Gravatar is sent a hash of the
    /// author's email).
    pub no_avatars: bool,
    /// The language of the app's words, as a code (`en`); unset follows the system's. `en-XA` is a
    /// made-up one for testing (`app::i18n::PSEUDO`).
    pub language: Option<String>,
    /// Turn off pictures in pull request and issue descriptions and comments (fetched through
    /// the provider's own program, `gh` or `glab`; D1). Off, they stay links.
    pub no_body_pictures: bool,
    /// The Git-eze version whose banner the user put off with "Later"; a newer one asks again.
    pub update_later: Option<String>,
    /// `theme = "dark"` (the default) or `"light"`.
    pub theme: ThemeChoice,
    /// Most recent first.
    pub recent: Vec<PathBuf>,
    /// The folder the user keeps repositories in: every one inside is listed on the empty window
    /// and in the switcher (`app::repos_folder`). `None` until chosen.
    pub repos_folder: Option<PathBuf>,
    /// How Pull integrates the upstream: `"ff-if-possible"` (default), `"ff-only"` or `"rebase"`.
    pub pull_mode: crate::git::branch_ops::PullMode,
    /// Minutes between background fetches of the tab in front ([`DEFAULT_FETCH_MINUTES`] unless
    /// chosen); `0` turns them off.
    pub background_fetch_minutes: u32,
    /// Its name until 0.1.16, when it was off unless chosen. Every settings file holds it, so its
    /// `0` never says whether the user chose that; only a number is carried over ([`Self::migrated`]).
    #[serde(skip_serializing)]
    pub fetch_interval_minutes: Option<u32>,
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
    /// Turn off the daily check for new versions of Git-eze, git, gh and josh (phase 13c).
    pub no_update_check: bool,
    /// When on, switching tabs or opening a repository also switches the account the user's
    /// terminals use (`gh auth switch` in their own gh config) to that repository's account, when
    /// it is signed in there (phase 13e). Off by default.
    pub terminals_follow_account: bool,
    /// The shell the built-in terminal starts; `None` picks one of those on this computer
    /// (`terminal::shell::found`).
    pub terminal_shell: Option<PathBuf>,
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
    /// Diffs show the old and new side by side ("Split") instead of one column ("Unified").
    pub diff_split: bool,
    /// After a pull, update the submodules it moved or brought (`git::submodule::left_behind`).
    pub update_submodules: bool,
    /// File lists run from Z to A instead of A to Z.
    pub files_descending: bool,
    /// Long lines in a diff wrap instead of scrolling sideways.
    pub diff_wrap: bool,
    /// Draw invisible and unusual characters (zero-width, odd spaces, direction controls,
    /// look-alike letters) as small outlined boxes in diffs, blame and file views (N2k). On by
    /// default.
    pub show_unusual_chars: bool,
    /// Also show notifications (a review asked of you, a failed check, a merge) as the
    /// system's own notifications, besides the bell (N3b). Off by default.
    pub os_notifications: bool,
    /// Workspaces (N3e): named sets of repositories opened together, by name.
    #[serde(rename = "workspaces")]
    pub repo_sets: std::collections::BTreeMap<String, Vec<PathBuf>>,
    /// AI assistance: the switch, profiles and the default (plan `ai-assist`).
    pub ai: crate::ai::AiSettings,
    /// Which provider backend a self-hosted host uses (`[forge_hosts] "ghe.corp" = "github"`);
    /// known hosts such as github.com need no entry (plan `forges`, F1).
    pub forge_hosts: std::collections::BTreeMap<String, crate::forge::ForgeKind>,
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
    /// Every column once: those in `order` first, in that order, then the rest as in [`ALL`].
    ///
    /// [`ALL`]: GraphColumn::ALL
    pub fn ordered(order: &[GraphColumn]) -> Vec<GraphColumn> {
        let mut out: Vec<GraphColumn> = Vec::new();
        for c in order.iter().chain(GraphColumn::ALL.iter()) {
            if !out.contains(c) {
                out.push(*c);
            }
        }
        out
    }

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
    /// The columns' order left to right; empty (or partial) falls back to `GraphColumn::ALL`'s
    /// order (`GraphColumn::ordered`). Set by applying a saved view.
    pub column_order: Vec<GraphColumn>,
    pub refs_width: f32,
    pub author_width: f32,
    pub date_width: f32,
    /// The graph column's width as the user dragged it; 0 sizes it to the lanes.
    pub graph_width: f32,
    pub sha_width: f32,
    /// The left panel is folded to a rail of icons (also forced on a narrow window).
    pub sidebar_folded: bool,
    /// The built-in terminal's height.
    pub terminal_height: f32,
}

impl Default for LayoutPrefs {
    fn default() -> Self {
        Self {
            sidebar_width: 240.,
            detail_width: 320.,
            hidden_columns: Vec::new(),
            column_order: Vec::new(),
            refs_width: 170.,
            author_width: 110.,
            date_width: 100.,
            graph_width: 0.,
            sha_width: 72.,
            sidebar_folded: false,
            terminal_height: 260.,
        }
    }
}

/// What the app remembers about one repository.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RepoPrefs {
    /// The name the app shows for this repository instead of its folder's
    /// ([`Settings::repo_name`]).
    pub alias: Option<String>,
    /// Which pull requests the left panel lists (D8).
    pub pr_filter: crate::app::github_state::PrFilter,
    /// The full ref (`refs/heads/main`) whose first-parent line keeps the graph's leftmost lane
    /// ("Pin to left", D9).
    pub pinned_branch: Option<String>,
    /// The GitHub account gh uses for this repository (D15); `None` is gh's own active account.
    pub gh_account: Option<GhAccount>,
    /// Committing straight to the main branch is how this repository is worked on: not asked.
    pub main_commits_ok: bool,
    /// Merged branches the user chose not to tidy up, as `<branch> <commit>`.
    pub tidy_dismissed: Vec<String>,
    /// The optional GitHub sign-in offer after a successful git push was shown.
    pub push_signin_offered: bool,
    /// Left panel sections the user closed (`local`, `remote`, `tags`, ...).
    pub collapsed: Vec<String>,
    /// The graph table's column widths in this repository, once the user resized one.
    pub columns: Option<ColumnWidths>,
    /// The whitespace differences diffs leave out ("Ignore whitespace" and its More menu).
    pub diff_whitespace: crate::git::diff::Whitespace,
    /// AI for this repository: off, or a profile other than the default.
    pub ai: crate::ai::RepoAi,
    /// Legacy stack metadata, retained until repository-local git config migration succeeds.
    pub stacks: Vec<crate::git::stack::Stack>,
    /// Saved graph views (N2f), by name.
    pub views: Vec<crate::app::views::SavedView>,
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
            glab_path: None,
            az_path: None,
            tea_path: None,
            no_avatars: false,
            language: None,
            no_body_pictures: false,
            update_later: None,
            theme: ThemeChoice::default(),
            recent: Vec::new(),
            repos_folder: None,
            pull_mode: Default::default(),
            background_fetch_minutes: DEFAULT_FETCH_MINUTES,
            fetch_interval_minutes: None,
            pinned: Vec::new(),
            ui_font: None,
            mono_font: None,
            ui_scale: DEFAULT_SCALE,
            default_pr_base: None,
            show_private_refs: false,
            restore_session: true,
            no_update_check: false,
            terminals_follow_account: false,
            terminal_shell: None,
            repos: Default::default(),
            layout: LayoutPrefs::default(),
            auto_commit_graph: true,
            welcome_done: false,
            diff_split: false,
            update_submodules: true,
            files_descending: false,
            diff_wrap: false,
            show_unusual_chars: true,
            os_notifications: false,
            repo_sets: Default::default(),
            ai: Default::default(),
            forge_hosts: Default::default(),
        }
    }
}

/// The interface scale bounds, in percent.
pub const DEFAULT_SCALE: u32 = 100;
pub const MIN_SCALE: u32 = 50;
pub const MAX_SCALE: u32 = 300;

/// Overrides the settings folder, so a test run or an agent's run of the app never touches the user's real
/// settings and recent list.
pub const CONFIG_DIR_ENV: &str = "GIT_EZE_CONFIG_DIR";
/// Overrides the cache folder (author pictures), for the same reason.
pub const CACHE_DIR_ENV: &str = "GIT_EZE_CACHE_DIR";

/// Overrides the data folder (the josh program the app installs, folder views), for the same
/// reason.
pub const DATA_DIR_ENV: &str = "GIT_EZE_DATA_DIR";

/// The app's folder name in the OS config, cache and data folders.
const APP_DIR: &str = "Git-eze";

/// The variable `name`; an empty value counts as unset.
pub fn env_var(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).filter(|v| !v.is_empty())
}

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

/// The OS folder `pick` chooses for the app. In a test build, a throwaway folder per process instead:
/// tests never read or write the user's folders (the UI harness opens real windows, which read
/// and write the settings and the session).
fn os_dir(pick: fn(&directories::ProjectDirs) -> &Path) -> Option<PathBuf> {
    let new = pick(&directories::ProjectDirs::from("", "", APP_DIR)?).to_path_buf();
    #[cfg(test)]
    {
        static BASE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        let base = BASE.get_or_init(|| tempfile::tempdir().expect("temp dir").keep());
        // The last two parts tell config, cache and data apart on every OS.
        let tail: PathBuf = new
            .iter()
            .rev()
            .take(2)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        Some(base.join(tail))
    }
    #[cfg(not(test))]
    {
        Some(new)
    }
}

/// The settings folder: `GIT_EZE_CONFIG_DIR`, else the OS config dir.
/// Read once per run.
pub fn config_dir() -> Option<PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        dir_with_override(env_var(CONFIG_DIR_ENV), || {
            os_dir(directories::ProjectDirs::config_dir)
        })
    })
    .clone()
}

/// The cache folder: `GIT_EZE_CACHE_DIR`, else the OS cache dir. Read
/// once per run.
pub fn cache_dir() -> Option<PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        dir_with_override(env_var(CACHE_DIR_ENV), || {
            os_dir(directories::ProjectDirs::cache_dir)
        })
    })
    .clone()
}

/// The data folder: `GIT_EZE_DATA_DIR`, else the OS local data dir.
/// Holds what must survive a cache clean: programs the app installed (`tools/`) and folder views
/// (`josh-views/`), which can carry commits not yet written back. Read once per run.
pub fn data_dir() -> Option<PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        dir_with_override(env_var(DATA_DIR_ENV), || {
            os_dir(directories::ProjectDirs::data_local_dir)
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

    /// The CLI for a forge backend (`gh` for GitHub); plain git runs nothing.
    pub fn forge_program(&self, kind: crate::forge::ForgeKind) -> PathBuf {
        match kind {
            crate::forge::ForgeKind::GitHub => self.gh(),
            crate::forge::ForgeKind::GitLab => self
                .glab_path
                .clone()
                .unwrap_or_else(|| PathBuf::from("glab")),
            crate::forge::ForgeKind::AzureDevOps => {
                self.az_path.clone().unwrap_or_else(|| PathBuf::from("az"))
            }
            crate::forge::ForgeKind::Gitea => self
                .tea_path
                .clone()
                .unwrap_or_else(|| PathBuf::from("tea")),
            crate::forge::ForgeKind::Bitbucket | crate::forge::ForgeKind::Plain => self.git(),
        }
    }

    /// Any program path set by hand (Settings, Advanced, Programs, behind Details).
    pub fn custom_programs(&self) -> bool {
        self.git_path.is_some()
            || self.gh_path.is_some()
            || self.glab_path.is_some()
            || self.az_path.is_some()
            || self.tea_path.is_some()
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

    /// The name to show for `repo`: its alias, else its folder's name.
    pub fn repo_name(&self, repo: &Path) -> String {
        self.repos
            .get(&repo_key(repo))
            .and_then(|p| p.alias.as_deref())
            .and_then(clean_alias)
            .unwrap_or_else(|| folder_name(repo))
    }

    /// Names `repo` in the app only (its folder and remotes keep theirs). An empty name, or the
    /// folder's own, takes the alias off. Says whether anything changed.
    pub fn set_alias(&mut self, repo: &Path, name: &str) -> bool {
        let alias = clean_alias(name).filter(|n| *n != folder_name(repo));
        let changed = self.repo(repo).alias != alias;
        if changed {
            self.update_repo(repo, |p| p.alias = alias);
        }
        changed
    }

    /// Recent repositories that are not pinned, most recent first.
    pub fn unpinned_recent(&self) -> impl Iterator<Item = &PathBuf> {
        self.recent.iter().filter(|p| !self.pinned.contains(p))
    }

    /// Takes `repo` off the recent and pinned lists (a moved or deleted folder).
    pub fn forget_recent(&mut self, repo: &Path) {
        self.recent.retain(|p| p != repo);
        self.pinned.retain(|p| p != repo);
    }

    /// Moves `repo` to the front of the recent list.
    pub fn touch_recent(&mut self, repo: &Path) {
        self.recent.retain(|p| p != repo);
        self.recent.insert(0, repo.to_path_buf());
        self.recent.truncate(MAX_RECENT);
    }

    /// Drops `repo` from the recent and pinned lists (its folder is gone: a removed worktree).
    /// Paths compare by component, so `C:/a/b` and `C:\\a\\b` are the same folder.
    pub fn forget_repo(&mut self, repo: &Path) {
        let same = |p: &PathBuf| p.components().eq(repo.components());
        self.recent.retain(|p| !same(p));
        self.pinned.retain(|p| !same(p));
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
            Ok(text) => toml::from_str(&text)
                .map(Self::migrated)
                .unwrap_or_else(|e| {
                    tracing::warn!("ignoring unreadable settings {}: {e}", file.display());
                    Self::default()
                }),
            Err(_) => Self::default(),
        }
    }

    /// The file's settings, or `None` when it is missing or cannot be read (so a merge never
    /// takes "everything at its default" from a file that is not there).
    pub fn read_file(file: &Path) -> Option<Self> {
        toml::from_str(&std::fs::read_to_string(file).ok()?)
            .ok()
            .map(Self::migrated)
    }

    /// Takes over what an older version kept under another name.
    fn migrated(mut self) -> Self {
        if let Some(minutes) = self.fetch_interval_minutes.take().filter(|m| *m > 0) {
            self.background_fetch_minutes = minutes;
        }
        self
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

/// Three-way merge of settings, leaf by leaf: where `theirs` (the file, changed by another
/// program such as the command line) differs from `base` (what this app last read or wrote),
/// theirs wins; everywhere else `ours` (the app's own copy) stays. So an outside edit is not
/// clobbered by the app's next save, and the app's own changes are not lost to a stale file.
pub fn merge(base: &Settings, ours: &Settings, theirs: &Settings) -> Settings {
    fn go(base: &serde_json::Value, ours: &mut serde_json::Value, theirs: &serde_json::Value) {
        use serde_json::Value;
        if let (Value::Object(b), Value::Object(o), Value::Object(t)) = (base, &mut *ours, theirs) {
            let null = Value::Null;
            let keys: Vec<String> = t.keys().chain(b.keys()).cloned().collect();
            for k in keys {
                let (bv, tv) = (b.get(&k).unwrap_or(&null), t.get(&k).unwrap_or(&null));
                let ov = o.entry(k).or_insert(Value::Null);
                go(bv, ov, tv);
            }
        } else if base != theirs {
            *ours = theirs.clone();
        }
    }
    let (Ok(b), Ok(mut o), Ok(t)) = (
        serde_json::to_value(base),
        serde_json::to_value(ours),
        serde_json::to_value(theirs),
    ) else {
        return ours.clone();
    };
    go(&b, &mut o, &t);
    serde_json::from_value(o).unwrap_or_else(|_| ours.clone())
}

fn repo_key(repo: &Path) -> String {
    repo.to_string_lossy().into_owned()
}

/// `repo`'s folder name, or its whole path when it has none (a drive's root).
fn folder_name(repo: &Path) -> String {
    repo.file_name()
        .map_or_else(|| repo_key(repo), |n| n.to_string_lossy().into_owned())
}

/// A typed alias on one line with single spaces; `None` when nothing is left.
fn clean_alias(name: &str) -> Option<String> {
    let words: Vec<&str> = name
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_alias_names_a_repo_until_it_is_taken_off() {
        use super::*;
        let mut s = Settings::default();
        let (repo, other) = (Path::new("C:/w/api"), Path::new("C:/old/api"));
        assert_eq!(s.repo_name(repo), "api");
        assert!(s.set_alias(repo, "  Billing \n API "));
        assert!(!s.set_alias(repo, "Billing API"), "already that");
        assert_eq!(s.repo_name(repo), "Billing API");
        assert_eq!(s.repo_name(other), "api", "only that folder");
        let mut back: Settings = toml::from_str(&toml::to_string_pretty(&s).unwrap()).unwrap();
        assert_eq!(back.repo_name(repo), "Billing API", "kept in the file");
        for off in ["", "  ", "api"] {
            back.set_alias(repo, "Billing API");
            assert!(back.set_alias(repo, off));
            assert_eq!(back.repo_name(repo), "api");
            assert!(back.repos.is_empty());
        }
    }

    #[test]
    fn a_forgotten_repo_leaves_recent_and_pinned() {
        use super::*;
        let mut s = Settings {
            recent: vec![PathBuf::from("C:/w/side"), PathBuf::from("C:/w/main")],
            pinned: vec![PathBuf::from("C:/w/side")],
            ..Default::default()
        };
        s.forget_repo(Path::new("C:/w/side/"));
        assert_eq!(s.recent, [PathBuf::from("C:/w/main")]);
        assert!(s.pinned.is_empty());
    }

    #[test]
    fn provider_per_host_reads_and_writes_as_toml() {
        use super::*;
        let s: Settings =
            toml::from_str("[forge_hosts]\n\"ghe.corp\" = \"github\"\n\"git.corp\" = \"plain\"\n")
                .unwrap();
        assert_eq!(
            s.forge_hosts.get("ghe.corp"),
            Some(&crate::forge::ForgeKind::GitHub)
        );
        let back: Settings = toml::from_str(&toml::to_string_pretty(&s).unwrap()).unwrap();
        assert_eq!(back.forge_hosts, s.forge_hosts);
        assert!(Settings::default().forge_hosts.is_empty());
    }

    #[test]
    fn an_outside_edit_survives_the_apps_next_save() {
        use super::*;
        let base = Settings::default();
        // The command line changed the theme and pinned a repository in the file...
        let mut theirs = base.clone();
        theirs.theme = ThemeChoice::Light;
        theirs.pinned.push(PathBuf::from("/cli"));
        // ...while the app changed the scale and one repository's choices.
        let mut ours = base.clone();
        ours.ui_scale = 125;
        ours.update_repo(Path::new("/r"), |p| {
            p.pinned_branch = Some("refs/heads/main".into())
        });
        let merged = merge(&base, &ours, &theirs);
        assert_eq!(merged.theme, ThemeChoice::Light);
        assert_eq!(merged.pinned, vec![PathBuf::from("/cli")]);
        assert_eq!(merged.ui_scale, 125);
        assert_eq!(
            merged.repo(Path::new("/r")).pinned_branch.as_deref(),
            Some("refs/heads/main")
        );
        // Both changed one key: the file (the later, outside write) wins.
        let mut ours2 = ours.clone();
        ours2.theme = ThemeChoice::Paper;
        assert_eq!(merge(&base, &ours2, &theirs).theme, ThemeChoice::Light);
        // A key set back to None in the file is taken too.
        let mut base3 = base.clone();
        base3.ui_font = Some("Inter".into());
        let ours3 = base3.clone();
        assert_eq!(merge(&base3, &ours3, &base).ui_font, None);
    }

    #[test]
    fn a_merged_save_through_the_file_keeps_the_outside_edit() {
        use super::*;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.toml");
        let base = Settings::default();
        base.save_to(&file).unwrap();
        // Another program writes the file.
        let mut outside = Settings::load_from(&file);
        outside.no_avatars = true;
        outside.save_to(&file).unwrap();
        // The app saves its own change, merging with what is on disk.
        let mut ours = base.clone();
        ours.diff_split = true;
        let merged = merge(&base, &ours, &Settings::load_from(&file));
        merged.save_to(&file).unwrap();
        let back = Settings::load_from(&file);
        assert!(back.no_avatars && back.diff_split);
    }

    use super::*;

    #[test]
    fn recent_list_dedupes_and_caps() {
        let mut s = Settings::default();
        for i in 0..MAX_RECENT + 8 {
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
        assert_eq!(s.clone().migrated().background_fetch_minutes, 5);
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
    fn background_fetching_comes_on_and_a_chosen_number_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("settings.toml");
        for (text, minutes) in [
            ("fetch_interval_minutes = 0", DEFAULT_FETCH_MINUTES),
            ("fetch_interval_minutes = 15", 15),
            ("background_fetch_minutes = 0", 0),
        ] {
            std::fs::write(&f, text).unwrap();
            let s = Settings::load_from(&f);
            assert_eq!(s.background_fetch_minutes, minutes, "{text}");
            s.save_to(&f).unwrap();
            assert_eq!(Settings::read_file(&f), Some(s), "{text}");
        }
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
            show_unusual_chars: false,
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
