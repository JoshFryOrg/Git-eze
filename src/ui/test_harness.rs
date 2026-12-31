//! Headless windows for UI tests (gpui-kit's `test-support`, dev-only): opens the real app
//! window, with its real `Shell` and `Tab`s, on gpui's test platform, so a test draws the real
//! screens and drives them with `gpui_kit::test::TestWindowExt` (click, scroll, press).
//!
//! Settings, cache and data are a throwaway folder per test process (`app::settings::os_dir`
//! in a test build), and the settings file is written before the app reads it, so the update
//! check never runs and author pictures stay off. The traps are in the
//! `git-eze-gate-and-structure` skill.

use std::path::PathBuf;

use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext, Window};

use super::app_state;
use super::shell::Shell;
use super::tab::Tab;
use crate::app::session::WindowSession;
use crate::app::settings::{Settings, ThemeChoice};

/// Select all in a text box: Cmd+A on macOS, Ctrl+A elsewhere.
pub const SELECT_ALL: &str = if cfg!(target_os = "macos") {
    "cmd-a"
} else {
    "ctrl-a"
};

/// One open app window.
pub(crate) struct Harness {
    pub handle: AnyWindowHandle,
    pub shell: Entity<Shell>,
    /// UI tests in one process share the settings file, and the app saves its settings (theme
    /// included) on every change: one window at a time, or one test's theme leaks into another.
    _one_at_a_time: std::sync::MutexGuard<'static, ()>,
}

static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Starts the app as `main` does (gpui-kit, key bindings, the app state) with `theme`, and opens
/// one window with a tab per folder (a welcome tab when none). Waits until every read the tabs
/// started has landed.
pub(crate) fn open(cx: &mut TestAppContext, tabs: Vec<PathBuf>, theme: ThemeChoice) -> Harness {
    // A failed test poisons the lock; the next one still runs.
    let guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    // Written before `app_state::init` reads it: the theme, no update check (it would ask gh
    // for releases), no author pictures (network), no session restore and the welcome done.
    let shared = Settings {
        theme,
        no_update_check: true,
        no_avatars: true,
        background_fetch_minutes: 0,
        restore_session: false,
        welcome_done: true,
        ..Settings::default()
    };
    shared.save();
    cx.update(|cx| {
        gpui_kit::init(cx);
        super::tab::bind_keys(cx);
        app_state::init(cx);
        app_state::open_window(
            WindowSession {
                tabs,
                ..Default::default()
            },
            cx,
        );
    });
    cx.run_until_parked();
    let (handle, shell) = cx.update(|cx| {
        let (handle, shell) = app_state::shells(cx)
            .into_iter()
            .next()
            .expect("the window opened");
        (handle, shell.upgrade().expect("the window's shell"))
    });
    let h = Harness {
        handle,
        shell,
        _one_at_a_time: guard,
    };
    h.frame(cx);
    h
}

impl Harness {
    /// Runs `f` inside the window (a frame drawn first, so queries see the current state).
    pub fn with<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut Window, &mut gpui_kit::App) -> R,
    ) -> R {
        cx.update_window(self.handle, |_, window, cx| {
            gpui_kit::test::TestWindowExt::render_frame(window, cx);
            f(window, cx)
        })
        .expect("the window is open")
    }

    /// Draws a frame (layout and paint of every element: a panic in a view shows here).
    pub fn frame(&self, cx: &mut TestAppContext) {
        self.with(cx, |_, _| ());
    }

    /// The tab at `ix`.
    pub fn tab(&self, cx: &mut TestAppContext, ix: usize) -> Entity<Tab> {
        cx.update(|cx| self.shell.read(cx).tab(ix).expect("a tab at that index"))
    }

    /// How many tabs the window shows.
    pub fn tab_count(&self, cx: &mut TestAppContext) -> usize {
        cx.update(|cx| self.shell.read(cx).tab_list(cx).len())
    }

    /// Lets every queued task, background read and deferred effect finish, then draws.
    pub fn settle(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        self.frame(cx);
    }
}
