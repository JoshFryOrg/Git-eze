//! Every action the app offers, with its shortcuts: one table that binds the keys, fills the
//! command palette and the shortcut sheet, so the three never disagree.

use gpui_kit::*;

use super::strings as s;

/// The platform's main shortcut modifier.
#[cfg(target_os = "macos")]
macro_rules! MOD {
    () => {
        "cmd"
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! MOD {
    () => {
        "ctrl"
    };
}

actions!(
    git_eze,
    [
        OpenRepo,
        Refresh,
        ToggleLog,
        SelectNext,
        SelectPrev,
        StopAutoScroll,
        CommitStaged,
        StageAllAndCommit,
        StageAll,
        UnstageAll,
        Undo,
        Redo,
        OpenSearch,
        SearchNext,
        SearchPrev,
        CloseSearch,
        NewTab,
        CloseTab,
        NextTab,
        PrevTab,
        NewWindow,
        MoveTabToNewWindow,
        SwitchRepo,
        CommandPalette,
        ShortcutSheet,
        GoBack,
        GoForward,
        FocusGraph,
        FocusFiles,
        FocusDiff,
        FileNext,
        FilePrev,
        OpenFile,
        CloseDiff,
        FindInDiff,
        NextHunk,
        PrevHunk,
        ToggleIgnoreWhitespace,
        CopyDiffLines,
        ToggleWholeFile,
        CycleWordHighlight,
        EditFile,
        SaveFile,
        BackToDiff,
        OpenInEditor,
        OpenSettings,
        SettingsSearch,
        SettingsNextGroup,
        SettingsPrevGroup,
        OpenUpdates,
        ShowWelcome,
        SwitchAccount,
        SignIn,
        ToggleTheme,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        Fetch,
        Pull,
        Push,
        NewBranch,
        Stash,
        PopStash,
        ToggleFirstParent,
        ToggleMergesOnly,
        CollapseSections,
        ToggleSidebar,
        ExpandSections,
        CollapseFolders,
        ExpandFolders,
        PrFilterAssigned,
        PrFilterReviewRequested,
        PrFilterAll,
    ]
);

/// One action: what the palette and the sheet call it, its keys (none is fine: it is still in
/// the palette) and the key context it is bound in.
pub struct Command {
    pub label: &'static str,
    pub keys: &'static [&'static str],
    pub context: Option<&'static str>,
    pub action: fn() -> Box<dyn Action>,
}

macro_rules! cmd {
    ($label:expr, $action:ident, [$($k:expr),*], $ctx:expr) => {
        Command {
            label: $label,
            keys: &[$($k),*],
            context: $ctx,
            action: || Box::new($action),
        }
    };
}

/// Every command, in the order the shortcut sheet lists them.
pub fn commands() -> Vec<Command> {
    const G: Option<&str> = Some("Graph");
    const F: Option<&str> = Some("Files");
    const D: Option<&str> = Some("Diff");
    vec![
        cmd!(
            s::CMD_PALETTE,
            CommandPalette,
            [concat!(MOD!(), "-shift-p"), concat!(MOD!(), "-p")],
            None
        ),
        cmd!(
            s::CMD_SHORTCUTS,
            ShortcutSheet,
            ["f1", concat!(MOD!(), "-/")],
            None
        ),
        cmd!(s::OPEN_REPO, OpenRepo, [concat!(MOD!(), "-o")], None),
        cmd!(
            s::CMD_SWITCH_REPO,
            SwitchRepo,
            [concat!(MOD!(), "-shift-o")],
            None
        ),
        cmd!(s::CMD_NEW_TAB, NewTab, [concat!(MOD!(), "-t")], None),
        cmd!(s::CMD_CLOSE_TAB, CloseTab, [concat!(MOD!(), "-w")], None),
        cmd!(s::CMD_NEXT_TAB, NextTab, ["ctrl-tab"], None),
        cmd!(s::CMD_PREV_TAB, PrevTab, ["ctrl-shift-tab"], None),
        cmd!(
            s::CMD_NEW_WINDOW,
            NewWindow,
            [concat!(MOD!(), "-shift-n")],
            None
        ),
        cmd!(s::TAB_MOVE_NEW_WINDOW, MoveTabToNewWindow, [], None),
        cmd!(s::REFRESH, Refresh, ["f5", concat!(MOD!(), "-r")], None),
        cmd!(s::CMD_TOGGLE_LOG, ToggleLog, [concat!(MOD!(), "-`")], None),
        cmd!(s::CMD_SETTINGS, OpenSettings, [concat!(MOD!(), "-,")], None),
        cmd!(
            s::CMD_SETTINGS_SEARCH,
            SettingsSearch,
            [concat!(MOD!(), "-f")],
            Some("Settings")
        ),
        cmd!(
            s::CMD_SETTINGS_NEXT,
            SettingsNextGroup,
            ["alt-down", "ctrl-pagedown"],
            Some("Settings")
        ),
        cmd!(
            s::CMD_SETTINGS_PREV,
            SettingsPrevGroup,
            ["alt-up", "ctrl-pageup"],
            Some("Settings")
        ),
        cmd!(s::CMD_UPDATES, OpenUpdates, [], None),
        cmd!(s::CMD_SHOW_WELCOME, ShowWelcome, [], None),
        cmd!(s::CMD_SWITCH_ACCOUNT, SwitchAccount, [], None),
        cmd!(s::CMD_SIGN_IN, SignIn, [], None),
        cmd!(s::CMD_TOGGLE_THEME, ToggleTheme, [], None),
        cmd!(
            s::CMD_ZOOM_IN,
            ZoomIn,
            [concat!(MOD!(), "-="), concat!(MOD!(), "-shift-=")],
            None
        ),
        cmd!(
            s::CMD_ZOOM_OUT,
            ZoomOut,
            [concat!(MOD!(), "--"), concat!(MOD!(), "-shift-_")],
            None
        ),
        cmd!(s::CMD_ZOOM_RESET, ZoomReset, [concat!(MOD!(), "-0")], None),
        cmd!(
            s::CMD_FOCUS_GRAPH,
            FocusGraph,
            [concat!(MOD!(), "-1")],
            None
        ),
        cmd!(
            s::CMD_FOCUS_FILES,
            FocusFiles,
            [concat!(MOD!(), "-2")],
            None
        ),
        cmd!(s::CMD_FOCUS_DIFF, FocusDiff, [concat!(MOD!(), "-3")], None),
        cmd!(s::CMD_BACK, GoBack, ["alt-left"], None),
        cmd!(s::CMD_FORWARD, GoForward, ["alt-right"], None),
        cmd!(s::CMD_NEXT_COMMIT, SelectNext, ["down", "j"], G),
        cmd!(s::CMD_PREV_COMMIT, SelectPrev, ["up", "k"], G),
        cmd!(s::CMD_NEXT_FILE, FileNext, ["down", "j"], F),
        cmd!(s::CMD_PREV_FILE, FilePrev, ["up", "k"], F),
        cmd!(s::CMD_OPEN_FILE, OpenFile, ["enter"], F),
        cmd!(s::CMD_CLOSE_DIFF, CloseDiff, ["escape"], D),
        cmd!(s::CMD_FIND_IN_DIFF, FindInDiff, [concat!(MOD!(), "-f")], D),
        cmd!(s::CMD_NEXT_HUNK, NextHunk, ["f7"], D),
        cmd!(s::CMD_PREV_HUNK, PrevHunk, ["shift-f7"], D),
        cmd!(
            s::CMD_COPY_DIFF_LINES,
            CopyDiffLines,
            [concat!(MOD!(), "-c")],
            D
        ),
        cmd!(s::CMD_IGNORE_WHITESPACE, ToggleIgnoreWhitespace, [], None),
        cmd!(s::DIFF_WHOLE_FILE, ToggleWholeFile, [], None),
        cmd!(s::CMD_WORD_HIGHLIGHT, CycleWordHighlight, [], None),
        cmd!(s::CMD_EDIT_FILE, EditFile, [concat!(MOD!(), "-e")], D),
        cmd!(
            s::CMD_SAVE_FILE,
            SaveFile,
            [concat!(MOD!(), "-s")],
            Some("FileEditor")
        ),
        cmd!(s::CMD_BACK_TO_DIFF, BackToDiff, [], Some("FileEditor")),
        cmd!(s::CMD_OPEN_IN_EDITOR, OpenInEditor, [], None),
        cmd!(s::CMD_SEARCH, OpenSearch, [concat!(MOD!(), "-f")], None),
        cmd!(s::CMD_SEARCH_NEXT, SearchNext, ["f3"], None),
        cmd!(s::CMD_SEARCH_PREV, SearchPrev, ["shift-f3"], None),
        cmd!(
            s::CMD_CLOSE_SEARCH,
            CloseSearch,
            ["escape"],
            Some("SearchBar")
        ),
        // In the window's context, not everywhere: a binding with no context outranks every deeper
        // one, so it took Escape from an open menu.
        cmd!(
            s::CMD_STOP_AUTOSCROLL,
            StopAutoScroll,
            ["escape"],
            Some("Workspace")
        ),
        cmd!(
            s::CMD_COMMIT,
            CommitStaged,
            [concat!(MOD!(), "-enter")],
            None
        ),
        cmd!(
            s::CMD_STAGE_AND_COMMIT,
            StageAllAndCommit,
            [concat!(MOD!(), "-shift-enter")],
            None
        ),
        cmd!(s::STAGE_ALL, StageAll, [concat!(MOD!(), "-shift-s")], None),
        cmd!(
            s::UNSTAGE_ALL,
            UnstageAll,
            [concat!(MOD!(), "-shift-u")],
            None
        ),
        cmd!(s::UNDO, Undo, [concat!(MOD!(), "-z")], None),
        cmd!(
            s::REDO,
            Redo,
            [concat!(MOD!(), "-shift-z"), concat!(MOD!(), "-y")],
            None
        ),
        cmd!(s::CMD_FETCH, Fetch, [], None),
        cmd!(s::CMD_PULL, Pull, [], None),
        cmd!(s::CMD_PUSH, Push, [], None),
        cmd!(s::CMD_NEW_BRANCH, NewBranch, [], None),
        cmd!(s::STASH, Stash, [], None),
        cmd!(s::POP, PopStash, [], None),
        cmd!(s::WALK_FIRST_PARENT, ToggleFirstParent, [], None),
        cmd!(s::WALK_MERGES_ONLY, ToggleMergesOnly, [], None),
        cmd!(
            s::CMD_TOGGLE_SIDEBAR,
            ToggleSidebar,
            [concat!(MOD!(), "-b")],
            None
        ),
        cmd!(s::CMD_COLLAPSE_SECTIONS, CollapseSections, [], None),
        cmd!(s::CMD_EXPAND_SECTIONS, ExpandSections, [], None),
        cmd!(s::CMD_COLLAPSE_FOLDERS, CollapseFolders, ["left"], F),
        cmd!(s::CMD_EXPAND_FOLDERS, ExpandFolders, ["right"], F),
        cmd!(s::CMD_PR_ASSIGNED, PrFilterAssigned, [], None),
        cmd!(s::CMD_PR_REVIEW, PrFilterReviewRequested, [], None),
        cmd!(s::CMD_PR_ALL, PrFilterAll, [], None),
    ]
}

/// Binds every command's keys.
pub fn bind(cx: &mut App) {
    let mut bindings = Vec::new();
    for c in commands() {
        let predicate = c.context.map(|ctx| {
            KeyBindingContextPredicate::parse(ctx)
                .expect("valid key context")
                .into()
        });
        for k in c.keys {
            match KeyBinding::load(k, (c.action)(), predicate.clone(), false, None, cx) {
                Ok(b) => bindings.push(b),
                Err(e) => tracing::warn!("bad key binding {k}: {e:?}"),
            }
        }
    }
    // A window-wide key does nothing while a menu has the keyboard (F1 opened the shortcut sheet
    // beneath an open menu): a later `NoAction` in the menu's context outranks it.
    for c in commands().iter().filter(|c| c.context.is_none()) {
        for k in c.keys {
            match KeyBinding::load(k, Box::new(NoAction), Some(menu_context()), false, None, cx) {
                Ok(b) => bindings.push(b),
                Err(e) => tracing::warn!("bad key binding {k}: {e:?}"),
            }
        }
    }
    cx.bind_keys(bindings);
}

/// gpui-kit's menu key context.
fn menu_context() -> std::rc::Rc<KeyBindingContextPredicate> {
    KeyBindingContextPredicate::parse("PopupMenu")
        .expect("valid key context")
        .into()
}

/// A key as the user reads it: `ctrl-shift-p` becomes `Ctrl+Shift+P`.
pub fn pretty(keys: &str) -> String {
    // A trailing `-` is the minus key itself (`ctrl--`).
    let (body, minus) = match keys.strip_suffix("--") {
        Some(b) => (b, true),
        None => (keys, false),
    };
    let mut parts: Vec<String> = body
        .split('-')
        .filter(|p| !p.is_empty())
        .map(|p| match p {
            "ctrl" => "Ctrl".into(),
            "cmd" => "Cmd".into(),
            "shift" => "Shift".into(),
            "alt" => "Alt".into(),
            "enter" => "Enter".into(),
            "escape" => "Esc".into(),
            "tab" => "Tab".into(),
            "left" => "←".into(),
            "right" => "→".into(),
            "up" => "↑".into(),
            "down" => "↓".into(),
            "pagedown" => "PgDn".into(),
            "pageup" => "PgUp".into(),
            other => other.to_uppercase(),
        })
        .collect();
    if minus {
        parts.push("-".into());
    }
    parts.join("+")
}

/// The keys of a command as shown beside it, e.g. `F1 / Ctrl+/`.
pub fn shown_keys(c: &Command) -> String {
    c.keys
        .iter()
        .map(|k| pretty(k))
        .collect::<Vec<_>>()
        .join(" / ")
}

#[cfg(test)]
mod tests {
    use super::{commands, pretty};

    #[test]
    fn no_key_is_bound_twice_in_one_context() {
        let mut seen = std::collections::HashSet::new();
        for c in commands() {
            for k in c.keys {
                assert!(
                    seen.insert((k.to_string(), c.context)),
                    "{k} in {:?} is bound twice",
                    c.context
                );
            }
        }
        // The rebase editor's own keys live in the "Rebase" context only.
        assert!(commands().iter().all(|c| c.context != Some("Rebase")));
    }

    #[test]
    fn every_command_has_a_label_and_distinct_labels() {
        let mut labels = std::collections::HashSet::new();
        for c in commands() {
            assert!(!c.label.is_empty());
            assert!(labels.insert(c.label), "{} listed twice", c.label);
        }
    }

    #[test]
    fn keys_read_as_people_write_them() {
        assert_eq!(pretty("ctrl-shift-p"), "Ctrl+Shift+P");
        assert_eq!(pretty("ctrl--"), "Ctrl+-");
        assert_eq!(pretty("alt-left"), "Alt+←");
        assert_eq!(pretty("f1"), "F1");
        assert_eq!(pretty("ctrl-/"), "Ctrl+/");
    }
}
