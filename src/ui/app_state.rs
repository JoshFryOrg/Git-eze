//! What every window shares: the settings, which views show which repository (one file watcher
//! per repository, so a change made in one window reaches every window showing it), the open
//! windows and the session file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

use super::shell::{Landed, Shell, from_screen};
use super::tab::{Moved, Tab};
use crate::app::hub::{self, Hub};
use crate::app::session::{self, Session, WindowSession};
use crate::app::settings::{Settings, ThemeChoice};
use crate::app::tab_drag::{Place, Target};

pub struct AppState {
    pub settings: Settings,
    /// What `settings.toml` held when this app last read or wrote it: the base of the merge
    /// that keeps an outside edit (the command line) from being clobbered (`settings::merge`).
    settings_base: Settings,
    /// Watches the settings folder for outside edits.
    _settings_watch: Option<(notify::RecommendedWatcher, Task<()>)>,
    hub: Hub<WeakEntity<Tab>>,
    watchers: HashMap<String, (notify::RecommendedWatcher, Task<()>)>,
    /// Every open window's root view, in the order the windows were opened.
    shells: Vec<(AnyWindowHandle, WeakEntity<Shell>)>,
    /// The windows closed last, for the session.
    closed: session::Closed,
    /// The theme's own fonts and size, for "default" in settings and for scaling.
    base_font: (SharedString, SharedString, Pixels),
    /// The last update check (phase 13c) and whether one is running.
    pub updates: Option<crate::updates::Report>,
    pub update_checking: bool,
    /// Where the startup check's commands are logged.
    pub update_log: crate::git::CommandLog,
    /// Every signed-in GitHub account across gh config folders (phase 13e), read at start and
    /// again on request; `None` until the first read lands.
    pub gh_accounts: Option<Vec<crate::forge::github::accounts::Account>>,
    pub gh_accounts_reading: bool,
    /// Every signed-in account of the other providers (GitLab, ...), read with `gh_accounts`.
    pub forge_accounts: Option<Vec<crate::forge::github::accounts::Account>>,
    /// The hosts and organisations (`forge::accounts::account_key`) `forge_accounts` was read for.
    pub forge_accounts_asked: Vec<String>,
    /// This start is the first launch: no repository given, no session to restore and the
    /// welcome never finished. The first empty tab takes it and shows the welcome (phase 18c).
    pub first_launch: bool,
    /// Repositories whose backups older than 30 days were removed this run (`git::backup`).
    pub backups_pruned: std::collections::HashSet<PathBuf>,
    /// The repositories found in `Settings::repos_folder`, and the folder they were found in.
    folder_repos: Option<(PathBuf, Vec<PathBuf>)>,
    /// Counts windows coming to the front ([`next_front`]).
    fronts: u64,
}

impl Global for AppState {}

pub fn init(cx: &mut App) {
    // Account folders made before accounts per provider move to `forge-accounts/github` first.
    crate::forge::accounts::migrate_at_start();
    let settings = Settings::load();
    crate::app::i18n::start(settings.language.as_deref());
    let t = Theme::global(cx);
    let base_font = (
        t.font_family.clone(),
        t.mono_font_family.clone(),
        t.font_size,
    );
    let settings_watch = watch_settings(cx);
    cx.set_global(AppState {
        settings_base: settings.clone(),
        _settings_watch: settings_watch,
        settings,
        hub: Hub::default(),
        watchers: HashMap::new(),
        shells: Vec::new(),
        closed: Default::default(),
        base_font,
        updates: None,
        update_checking: false,
        update_log: Default::default(),
        gh_accounts: None,
        gh_accounts_reading: false,
        forge_accounts: None,
        forge_accounts_asked: Vec::new(),
        first_launch: false,
        backups_pruned: Default::default(),
        folder_repos: None,
        fronts: 0,
    });
    scan_repos_folder(cx);
    read_gh_accounts(cx);
    apply_appearance(cx);
    // At most once a day, and never when turned off in settings.
    if !settings_ref_no_check(cx)
        && let Some(f) = crate::updates::stamp_file()
        && crate::updates::check_due(crate::updates::read_stamp(&f), crate::updates::now_secs())
    {
        let log = cx.global::<AppState>().update_log.clone();
        check_updates(log, cx);
    }
    // Closing the last window quits, except on macOS where apps stay running.
    cx.on_window_closed(|cx, _| {
        if cfg!(not(target_os = "macos")) && cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
}

fn settings_ref_no_check(cx: &App) -> bool {
    settings(cx).no_update_check
}

/// Checks every program for updates off the UI thread (logged in `log`), stores the report and
/// redraws every window (the toolbar badge). The stamp file records the check.
pub fn check_updates(log: crate::git::CommandLog, cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    if state.update_checking {
        return;
    }
    state.update_checking = true;
    let (git, gh) = (state.settings.git(), state.settings.gh());
    let ai = state.settings.ai.clone();
    cx.spawn(async move |cx| {
        // Finding josh and the AI programs looks through folders on disk: the background pool. The checks
        // themselves run programs and are awaited.
        let (josh, claude, codex) = cx
            .background_spawn(async move {
                (
                    crate::josh::locate(),
                    crate::ai::locate::claude(ai.claude_path.as_deref()),
                    crate::ai::locate::codex(ai.codex_path.as_deref()),
                )
            })
            .await;
        let report = async move {
            let data = crate::app::settings::data_dir();
            let acct = crate::updates::account_dir(&gh, &log, data.as_deref()).await;
            let r = crate::updates::check(
                crate::updates::Programs {
                    git: &git,
                    gh: &gh,
                    josh: josh.as_deref(),
                    claude: claude.as_deref(),
                    codex: codex.as_deref(),
                },
                &log,
                acct.as_deref(),
            )
            .await;
            if let Some(f) = crate::updates::stamp_file() {
                crate::updates::write_stamp(&f, crate::updates::now_secs());
            }
            r
        }
        .await;
        cx.update(|cx| {
            let state = cx.global_mut::<AppState>();
            state.updates = Some(report);
            state.update_checking = false;
            cx.refresh_windows();
        });
    })
    .detach();
}

/// Reads every signed-in account (GitHub's across gh config folders, and every other provider's)
/// off the UI thread, for the account switcher in each window's top bar.
pub fn read_gh_accounts(cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    if state.gh_accounts_reading {
        return;
    }
    state.gh_accounts_reading = true;
    let (settings, log) = (state.settings.clone(), state.update_log.clone());
    let views: Vec<WeakEntity<Tab>> = {
        let hub = &cx.global::<AppState>().hub;
        hub.paths().flat_map(|p| hub.views(p)).collect()
    };
    let remotes: Vec<crate::forge::RemoteForge> = views
        .iter()
        .filter_map(|v| v.upgrade())
        .filter_map(|e| e.read(cx).origin_remote())
        .collect();
    let mut asked = crate::forge::accounts::account_keys(&remotes, crate::forge::ForgeKind::GitLab);
    asked.extend(crate::forge::gitlab::account_hosts(&settings.forge_hosts));
    asked.extend(crate::forge::accounts::account_keys(
        &remotes,
        crate::forge::ForgeKind::AzureDevOps,
    ));
    asked.extend(crate::forge::accounts::account_keys(
        &remotes,
        crate::forge::ForgeKind::Gitea,
    ));
    asked.extend(crate::forge::gitea::account_hosts(&settings.forge_hosts));
    cx.spawn(async move |cx| {
        let (list, others) = async move {
            let data = crate::app::settings::data_dir();
            (
                crate::forge::github::accounts::list(&settings.gh(), &log, data.as_deref()).await,
                crate::forge::accounts::list_others(&settings, &log, data.as_deref(), &remotes)
                    .await,
            )
        }
        .await;
        cx.update(|cx| {
            let state = cx.global_mut::<AppState>();
            state.gh_accounts = Some(list);
            state.forge_accounts = Some(others);
            state.forge_accounts_asked = asked;
            state.gh_accounts_reading = false;
            cx.refresh_windows();
        });
    })
    .detach();
}

/// Whether the accounts for `remote`'s provider host (or organisation) have not been read yet:
/// a repository opened on a new one reads the accounts again.
pub fn accounts_unasked(remote: &crate::forge::RemoteForge, cx: &App) -> bool {
    let state = cx.global::<AppState>();
    match crate::forge::accounts::account_key(remote) {
        Some(k) => !state.gh_accounts_reading && !state.forge_accounts_asked.contains(&k),
        None => false,
    }
}

pub fn settings(cx: &App) -> &Settings {
    &cx.global::<AppState>().settings
}

/// Changes the settings, saves them (write then rename) and applies theme and fonts everywhere.
pub fn update_settings(cx: &mut App, f: impl FnOnce(&mut Settings)) {
    let state = cx.global_mut::<AppState>();
    f(&mut state.settings);
    // Merge with the file first: another program may have written it since the watcher last
    // ran, and its change must survive this save.
    if let Some(theirs) = Settings::file().and_then(|f| Settings::read_file(&f))
        && theirs != state.settings_base
    {
        state.settings =
            crate::app::settings::merge(&state.settings_base, &state.settings, &theirs);
    }
    state.settings.save();
    state.settings_base = state.settings.clone();
    apply_appearance(cx);
    cx.refresh_windows();
}

/// Watches the settings folder; an outside change to `settings.toml` (the command line's
/// `settings set`, `theme set`, `repo pin`) is merged in and applied in every window at once.
fn watch_settings(cx: &mut App) -> Option<(notify::RecommendedWatcher, Task<()>)> {
    use notify::{RecursiveMode, Watcher};
    let file = Settings::file()?;
    let dir = file.parent()?.to_path_buf();
    std::fs::create_dir_all(&dir).ok()?;
    let (tx, rx) = mpsc::channel::<()>();
    let name = file.file_name()?.to_os_string();
    let mut watcher = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| {
        if let Ok(ev) = ev
            && !matches!(ev.kind, notify::EventKind::Access(_))
            && ev
                .paths
                .iter()
                .any(|p| p.file_name() == Some(name.as_os_str()))
        {
            let _ = tx.send(());
        }
    })
    .map_err(|e| tracing::warn!("settings watching unavailable: {e}"))
    .ok()?;
    if let Err(e) = watcher.watch(&dir, RecursiveMode::NonRecursive) {
        tracing::warn!("could not watch {}: {e}", dir.display());
        return None;
    }
    let task = cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let mut changed = false;
            while rx.try_recv().is_ok() {
                changed = true;
            }
            if changed {
                let file = file.clone();
                cx.update(|cx| settings_file_changed(&file, cx));
            }
        }
    });
    Some((watcher, task))
}

fn settings_file_changed(file: &std::path::Path, cx: &mut App) {
    let Some(theirs) = Settings::read_file(file) else {
        return;
    };
    let state = cx.global::<AppState>();
    // The app's own save comes back here too: nothing new.
    if theirs == state.settings_base {
        return;
    }
    let merged = crate::app::settings::merge(&state.settings_base, &state.settings, &theirs);
    let state = cx.global_mut::<AppState>();
    state.settings_base = theirs;
    if merged != state.settings {
        state.settings = merged;
        apply_appearance(cx);
        cx.refresh_windows();
    }
}

/// The app's own themes (`assets/themes/git-eze.json`, made by `generate.py` there, which checks
/// text contrast against WCAG AA).
pub const THEMES: &str = include_str!("../../assets/themes/git-eze.json");

/// The theme mode the settings ask for (following the OS when set to).
pub fn wanted_mode(choice: ThemeChoice, os: WindowAppearance) -> ThemeMode {
    match choice {
        ThemeChoice::Dark | ThemeChoice::Midnight => ThemeMode::Dark,
        ThemeChoice::Light | ThemeChoice::Paper => ThemeMode::Light,
        ThemeChoice::System => match os {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
            _ => ThemeMode::Light,
        },
    }
}

/// The name of the theme in `THEMES` the settings ask for.
pub fn theme_name(choice: ThemeChoice, os: WindowAppearance) -> &'static str {
    match choice {
        ThemeChoice::Midnight => "Midnight",
        ThemeChoice::Paper => "Paper",
        other => match wanted_mode(other, os) {
            ThemeMode::Dark => "Git-eze Dark",
            ThemeMode::Light => "Git-eze Light",
        },
    }
}

/// Applies theme, fonts and interface scale from the settings.
pub fn apply_appearance(cx: &mut App) {
    use gpui_kit::component::theme::ThemeRegistry;
    let state = cx.global::<AppState>();
    let s = state.settings.clone();
    let (ui, mono, size) = state.base_font.clone();
    let name = theme_name(s.theme, cx.window_appearance());
    if !ThemeRegistry::global(cx).themes().contains_key(name)
        && let Err(e) = ThemeRegistry::global_mut(cx).load_themes_from_str(THEMES)
    {
        tracing::warn!("could not load the app's themes: {e}");
    }
    let config = ThemeRegistry::global(cx).themes().get(name).cloned();
    match config {
        Some(config) => {
            if Theme::global(cx).theme_name() != name {
                Theme::update(cx, |t| t.apply_config(&config));
            }
        }
        None => {
            let mode = wanted_mode(s.theme, cx.window_appearance());
            if Theme::global(cx).mode != mode {
                Theme::change(mode, None, cx);
            }
        }
    }
    Theme::update(cx, |t| {
        t.font_family = s.ui_font.clone().map_or(ui.clone(), SharedString::from);
        t.mono_font_family = s.mono_font.clone().map_or(mono.clone(), SharedString::from);
        t.font_size = size * (s.scale() as f32 / 100.);
        super::zoom::set(s.scale());
        // Every scrollable area shows its scrollbar while it overflows (maintainer, 2026-12-15).
        t.scrollbar_mode = gpui_kit::component::scroll::ScrollbarMode::Always;
    });
}

// Repositories shared across windows

/// Registers `view` as showing the repository at `root`; the first view starts its watcher.
pub fn acquire_repo(root: &Path, view: WeakEntity<Tab>, cx: &mut App) {
    let first = cx.global_mut::<AppState>().hub.acquire(root, view);
    if first && let Some(w) = start_watch(root.to_path_buf(), cx) {
        cx.global_mut::<AppState>()
            .watchers
            .insert(hub::key(root), w);
    }
}

/// Unregisters a view; the last view of a repository stops its watcher.
pub fn release_repo(root: &Path, view: EntityId, cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    if state.hub.release(root, |v| v.entity_id() == view) {
        state.watchers.remove(&hub::key(root));
    }
}

/// Another view already showing the repository at `root`, if any.
pub fn open_view(root: &Path, except: EntityId, cx: &App) -> Option<WeakEntity<Tab>> {
    cx.global::<AppState>()
        .hub
        .views(root)
        .into_iter()
        .find(|v| v.entity_id() != except && v.upgrade().is_some())
}

/// Every repository open in any tab or window.
pub fn open_repos(cx: &App) -> Vec<PathBuf> {
    cx.global::<AppState>()
        .hub
        .paths()
        .map(Path::to_path_buf)
        .collect()
}

/// The repositories in the user's repositories folder, as last found; `None` without a folder or
/// before the first look at it.
pub fn folder_repos(cx: &App) -> Option<&[PathBuf]> {
    let state = cx.global::<AppState>();
    let (at, found) = state.folder_repos.as_ref()?;
    (state.settings.repos_folder.as_ref() == Some(at)).then_some(found.as_slice())
}

/// Looks through the repositories folder again, off the UI thread, and redraws when done.
pub fn scan_repos_folder(cx: &mut App) {
    let Some(folder) = settings(cx).repos_folder.clone() else {
        return;
    };
    cx.spawn(async move |cx| {
        let at = folder.clone();
        let found = cx
            .background_spawn(async move { crate::app::repos_folder::find(&at) })
            .await;
        cx.update(|cx| {
            cx.global_mut::<AppState>().folder_repos = Some((folder, found));
            cx.refresh_windows();
        });
    })
    .detach();
}

/// Sets the repositories folder (`None` for no folder) and looks through it.
pub fn set_repos_folder(folder: Option<PathBuf>, cx: &mut App) {
    update_settings(cx, |s| s.repos_folder = folder);
    scan_repos_folder(cx);
}

/// Asks for the repositories folder with the system's picker.
pub fn choose_repos_folder(cx: &mut App) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(crate::ui::strings::REPOS_FOLDER_PROMPT.into()),
    });
    cx.spawn(async move |cx| {
        if let Ok(Ok(Some(paths))) = picked.await
            && let Some(path) = paths.into_iter().next()
        {
            cx.update(|cx| set_repos_folder(Some(path), cx));
        }
    })
    .detach();
}

/// Whether a tab on `root`, but for `except` (one being updated cannot be read), has edits in its
/// editor that are not saved.
pub fn unsaved_edits(root: &Path, except: Option<EntityId>, cx: &App) -> bool {
    cx.global::<AppState>()
        .hub
        .views(root)
        .into_iter()
        .filter(|v| Some(v.entity_id()) != except)
        .filter_map(|v| v.upgrade())
        .any(|t| t.read(cx).editor_dirty())
}

/// Tells every view of `root` but `except` that the repository changed (a write in one window).
pub fn repo_changed(root: PathBuf, except: Option<EntityId>, cx: &mut App) {
    let views = cx.global::<AppState>().hub.views(&root);
    for v in views {
        if Some(v.entity_id()) != except {
            let _ = v.update(cx, |w, cx| w.refresh_soon_local(cx));
        }
    }
}

/// Watches the work tree and git dir; changes `WatchFilter` finds interesting (not ignored build
/// output, not git's object store) are debounced into one refresh of every view.
fn start_watch(root: PathBuf, cx: &mut App) -> Option<(notify::RecommendedWatcher, Task<()>)> {
    use notify::{RecursiveMode, Watcher};
    let (tx, rx) = mpsc::channel::<()>();
    let mut filter = crate::app::watch_filter::WatchFilter::new(&root);
    let mut watcher = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| {
        if let Ok(ev) = ev
            && !matches!(ev.kind, notify::EventKind::Access(_))
            && ev.paths.iter().any(|p| filter.is_interesting(p))
        {
            let _ = tx.send(());
        }
    })
    .map_err(|e| tracing::warn!("file watching unavailable: {e}"))
    .ok()?;
    if let Err(e) = watcher.watch(&root, RecursiveMode::Recursive) {
        tracing::warn!("could not watch {}: {e}", root.display());
        return None;
    }
    let task = cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let mut changed = false;
            while rx.try_recv().is_ok() {
                changed = true;
            }
            if changed {
                let root = root.clone();
                cx.update(|cx| repo_changed(root, None, cx));
            }
        }
    });
    Some((watcher, task))
}

// Windows and the session

/// Opens a window with one tab per folder (a welcome tab when none).
pub fn open_window(win: WindowSession, cx: &mut App) {
    open(win, None, Box::new(|_| {}), cx)
}

/// Opens a window for a tab moved out of another one; `landed` runs once it is open.
pub fn open_window_with(
    moved: Moved,
    bounds: Option<session::Bounds>,
    landed: Landed,
    cx: &mut App,
) {
    let win = WindowSession {
        bounds,
        ..Default::default()
    };
    open(win, Some(moved), landed, cx)
}

fn open(win: WindowSession, moved: Option<Moved>, landed: Landed, cx: &mut App) {
    let displays = cx.displays();
    let screens: Vec<_> = displays
        .iter()
        .map(|d| session_bounds(d.bounds()))
        .collect();
    let mut display_id = None;
    let window_bounds = match win.bounds {
        Some(b) => {
            // Without its screen named, a window saved or dropped on a second one opens on the
            // first instead.
            let b = b.on_a_screen(&screens).map_or(b, |(ix, b)| {
                display_id = Some(displays[ix].id());
                b
            });
            let bounds = Bounds::new(point(px(b.x), px(b.y)), size(px(b.width), px(b.height)));
            if win.maximized {
                WindowBounds::Maximized(bounds)
            } else {
                WindowBounds::Windowed(bounds)
            }
        }
        None => WindowBounds::centered(None, size(px(1280.), px(800.)), cx),
    };
    let options = WindowOptions {
        window_bounds: Some(window_bounds),
        display_id,
        // The window bar is ours (`gpui_kit::component::TitleBar` in the shell).
        titlebar: Some(TitlebarOptions {
            title: Some(super::strings::APP_NAME.into()),
            ..gpui_kit::component::TitleBar::title_bar_options()
        }),
        window_min_size: Some(size(
            px(super::layout::MIN_WINDOW.0),
            px(super::layout::MIN_WINDOW.1),
        )),
        ..Default::default()
    };
    let task = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| Shell::new(win.tabs, win.active, moved, window, cx))
    });
    cx.spawn(async move |cx| {
        if let Ok((handle, shell)) = task.await {
            cx.update(|cx| {
                cx.global_mut::<AppState>()
                    .shells
                    .push((handle, shell.downgrade()));
                landed(cx);
                save_session(cx);
            });
        }
    })
    .detach();
}

/// The windows to open at start: the last session (when the setting allows), with the folder
/// given on the command line in front, else one welcome window. `alone` is false when another
/// copy of the app is running: the session is that one's, and only the folder opens here.
pub fn open_initial(initial: Option<PathBuf>, alone: bool, cx: &mut App) {
    let last = Session::load();
    // The welcome shows only when there is no repository and no session at all, not merely
    // when restoring is turned off.
    let first = initial.is_none() && last.windows.is_empty() && !settings(cx).welcome_done;
    let session = if alone && settings(cx).restore_session {
        last
    } else {
        Session::default()
    };
    let session = match initial {
        Some(folder) => session.with_folder(folder),
        None => session,
    };
    if session.windows.is_empty() {
        cx.global_mut::<AppState>().first_launch = first;
        open_window(WindowSession::default(), cx);
    }
    for w in session.windows {
        open_window(w, cx);
    }
}

/// Takes the first-launch mark: true once, for the first empty tab of the first start.
pub fn take_first_launch(cx: &mut App) -> bool {
    std::mem::take(&mut cx.global_mut::<AppState>().first_launch)
}

/// Every open window's handle and root view, in opening order (the control channel).
pub fn shells(cx: &App) -> Vec<(AnyWindowHandle, WeakEntity<Shell>)> {
    cx.global::<AppState>().shells.clone()
}

/// The other windows, for "Move tab to" menus: (handle, title).
pub fn other_windows(this: AnyWindowHandle, cx: &App) -> Vec<(AnyWindowHandle, String)> {
    cx.global::<AppState>()
        .shells
        .iter()
        .filter(|(h, _)| *h != this)
        .filter_map(|(h, s)| Some((*h, s.upgrade()?.read(cx).title(cx))))
        .collect()
}

/// Adds a tab for `path` (a welcome tab when `None`) to the window `handle` and brings it forward.
pub fn add_tab_to(handle: AnyWindowHandle, path: Option<PathBuf>, cx: &mut App) {
    let shell = cx
        .global::<AppState>()
        .shells
        .iter()
        .find(|(h, _)| *h == handle)
        .map(|(_, s)| s.clone());
    if let Some(shell) = shell {
        let _ = handle.update(cx, |_, window, cx| {
            window.activate_window();
            let _ = shell.update(cx, |s, cx| s.add_tab(path, window, cx));
        });
    }
}

/// Gives the window `handle` a tab moved from another one, at place `slot`, and brings it forward.
pub fn move_tab_to(handle: AnyWindowHandle, moved: Moved, slot: usize, cx: &mut App) {
    let shell = shells(cx).into_iter().find(|(h, _)| *h == handle);
    if let Some(shell) = shell.and_then(|(_, s)| s.upgrade()) {
        let _ = handle.update(cx, |_, window, cx| {
            window.activate_window();
            shell.update(cx, |s, cx| s.take_in(moved, slot, window, cx));
        });
    }
}

/// The next place in the order windows came to the front.
pub fn next_front(cx: &mut App) -> u64 {
    let state = cx.global_mut::<AppState>();
    state.fronts += 1;
    state.fronts
}

/// Wayland tells no window where it is on the screen, so a tab cannot be aimed at another one.
fn windows_know_their_place() -> bool {
    !cfg!(target_os = "linux") || std::env::var_os("WAYLAND_DISPLAY").is_none()
}

/// Every window's place on the screen, front to back. The asking window gives its `own` (its
/// view is in use).
pub fn places(
    own: Place<AnyWindowHandle>,
    front: u64,
    cx: &mut App,
) -> Vec<Place<AnyWindowHandle>> {
    let mut all = vec![(front, own)];
    if windows_know_their_place() {
        for (handle, shell) in shells(cx) {
            if handle != own.id
                && let Some(shell) = shell.upgrade()
                && let Ok(p) = handle.update(cx, |_, window, cx| {
                    let s = shell.read(cx);
                    (s.front, s.place(handle, window))
                })
            {
                all.push(p);
            }
        }
    }
    all.sort_by_key(|(front, _)| std::cmp::Reverse(*front));
    all.into_iter().map(|(_, p)| p).collect()
}

/// Marks where a tab dragged from `source` would land at the screen point `at`, in the window
/// it is over, and clears the mark everywhere else. Returns the place among that window's tabs.
pub fn show_landing(
    source: AnyWindowHandle,
    target: Target<AnyWindowHandle>,
    at: (f32, f32),
    cx: &mut App,
) -> Option<usize> {
    let mut slot = None;
    for (handle, shell) in shells(cx) {
        let Some(shell) = shell.upgrade().filter(|_| handle != source) else {
            continue;
        };
        let _ = handle.update(cx, |_, window, cx| {
            let x = (target == Target::Bar(handle)).then(|| from_screen(window, at).x);
            slot = shell.update(cx, |s, cx| s.show_landing(x, cx)).or(slot);
        });
    }
    slot
}

/// Closes every tab, in every window, that shows the repository at `root`: its folder is gone
/// (a removed worktree), and a tab left on it could only show "could not start git".
///
/// `moving` is a tab already on its way to another folder, which stays; so does one with edits
/// in its editor that are not saved, so they still can be.
pub fn close_repo_tabs(root: &Path, moving: Option<EntityId>, cx: &mut App) {
    let shells = cx.global::<AppState>().shells.clone();
    for (handle, shell) in shells {
        let Some(shell) = shell.upgrade() else {
            continue;
        };
        let _ = handle.update(cx, |_, window, cx| {
            shell.update(cx, |s, cx| s.close_repo(root, moving, window, cx));
        });
    }
}

/// Brings forward the window and tab showing `view`. False when it is not in any window.
pub fn focus_view(view: &WeakEntity<Tab>, cx: &mut App) -> bool {
    let shells = cx.global::<AppState>().shells.clone();
    for (handle, shell) in shells {
        let Some(shell) = shell.upgrade() else {
            continue;
        };
        let Some(ix) = shell.read(cx).index_of(view.entity_id()) else {
            continue;
        };
        let _ = handle.update(cx, |_, window, cx| {
            window.activate_window();
            shell.update(cx, |s, cx| s.activate(ix, window, cx));
        });
        return true;
    }
    false
}

/// A window is closing: it leaves the session, unless it is one of the last ones closed together
/// (`session::Closed`), which the next start reopens.
pub fn window_closing(handle: AnyWindowHandle, cx: &mut App) {
    let now = cx.background_executor().now();
    let shells = &mut cx.global_mut::<AppState>().shells;
    let Some(ix) = shells.iter().position(|(h, _)| *h == handle) else {
        return;
    };
    let (_, shell) = shells.remove(ix);
    if let Some(shell) = shell.upgrade() {
        let window = shell.read(cx).session(cx);
        let open = open_sessions(cx);
        cx.global_mut::<AppState>().closed.close(window, &open, now);
    }
    save_session(cx);
}

/// Quits with every window in the session, each asked first about what quitting would lose.
pub fn quit(cx: &mut App) {
    let windows = shells(cx);
    quit_after(windows, cx);
}

fn quit_after(mut windows: Vec<(AnyWindowHandle, WeakEntity<Shell>)>, cx: &mut App) {
    while let Some((handle, shell)) = windows.pop() {
        let Some(shell) = shell.upgrade() else {
            continue;
        };
        let _ = handle.update(cx, |_, window, cx| {
            shell.update(cx, |s, cx| {
                s.before_quit(window, cx, Box::new(move |cx| quit_after(windows, cx)))
            });
        });
        return;
    }
    save_session(cx);
    cx.quit();
}

fn open_sessions(cx: &App) -> Vec<WindowSession> {
    let shells = &cx.global::<AppState>().shells;
    shells
        .iter()
        .filter_map(|(_, s)| Some(s.upgrade()?.read(cx).session(cx)))
        .collect()
}

/// Writes every window's position, size and tabs.
pub fn save_session(cx: &mut App) {
    let open = open_sessions(cx);
    cx.global_mut::<AppState>().closed.session(open).save();
    // The words typed in those tabs go with them.
    crate::ui::tab::save_drafts(cx);
}

pub fn session_bounds(b: Bounds<Pixels>) -> session::Bounds {
    session::Bounds {
        x: f32::from(b.origin.x),
        y: f32::from(b.origin.y),
        width: f32::from(b.size.width),
        height: f32::from(b.size.height),
    }
}

#[cfg(test)]
mod tests {
    use super::wanted_mode;
    use crate::app::settings::ThemeChoice;
    use gpui_kit::WindowAppearance;
    use gpui_kit::component::ThemeMode;

    #[test]
    fn follow_the_os_picks_its_mode() {
        assert_eq!(
            wanted_mode(ThemeChoice::System, WindowAppearance::Light),
            ThemeMode::Light
        );
        assert_eq!(
            wanted_mode(ThemeChoice::System, WindowAppearance::VibrantDark),
            ThemeMode::Dark
        );
        assert_eq!(
            wanted_mode(ThemeChoice::Dark, WindowAppearance::Light),
            ThemeMode::Dark
        );
    }
}
