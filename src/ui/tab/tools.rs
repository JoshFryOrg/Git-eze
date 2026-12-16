//! Working without the mouse and setting the app up: the command palette and repository
//! switcher, the shortcut sheet, back and forward, moving between graph, files and diff, the
//! diff's Find bar, whole-file and word-highlight switches, image diffs, browsing a commit's
//! files, opening repositories in tabs and windows, and the settings page.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::component::input::{Input, InputEvent, InputState};

use super::*;
use crate::app::palette;
use crate::app::session::WindowSession;
use crate::app::settings::{MAX_SCALE, MIN_SCALE};
use crate::ui::keymap;
use crate::ui::zoom::px;

/// More context than any file has: the diff then holds the whole file.
const WHOLE_FILE_CONTEXT: u32 = 1_000_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PaletteKind {
    Commands,
    Repos,
    /// The GitHub account switcher (phase 13e).
    Accounts,
    /// A conventional commit type for the summary (N2g).
    CommitTypes,
    /// A saved graph view (N2f).
    Views,
}

pub(super) struct Palette {
    kind: PaletteKind,
    state: Entity<CommandState>,
    query: String,
}

/// Where a repository opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Here,
    NewTab,
    NewWindow,
}

/// What opening a repository or worktree does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Opening {
    /// Another tab or window shows it already: bring that forward.
    Focus,
    /// This tab shows it already.
    Nothing,
    Open(Target),
}

/// Opening a repository or worktree goes to the tab or window already showing it, else where the
/// user asked.
pub(super) fn opening(open_elsewhere: bool, shown_here: bool, target: Target) -> Opening {
    if open_elsewhere {
        Opening::Focus
    } else if shown_here {
        Opening::Nothing
    } else {
        Opening::Open(target)
    }
}

/// The Find bar over a diff.
pub(super) struct DiffFind {
    input: Entity<InputState>,
    match_case: bool,
    pub(super) matches: Vec<(super::diff_view::LineAt, std::ops::Range<usize>)>,
    pub(super) current: usize,
    _sub: Subscription,
}

/// One side of an image diff: a revision's copy (`rev:path`, `:path` for the index) or the file
/// in the work tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ImageSide {
    Rev(String),
    WorkTree,
}

/// Where the old and new copies of an image come from, for a diff.
pub(super) fn image_sides(source: &PatchSource) -> (Option<ImageSide>, Option<ImageSide>) {
    use ImageSide::*;
    match source {
        PatchSource::Commit { id, file } => (
            (file.status != 'A').then(|| Rev(format!("{id}^"))),
            (file.status != 'D').then(|| Rev(id.clone())),
        ),
        PatchSource::Unstaged { .. } => (Some(Rev(String::new())), Some(WorkTree)),
        PatchSource::Staged { .. } => (Some(Rev("HEAD".into())), Some(Rev(String::new()))),
        PatchSource::Untracked { .. } => (None, Some(WorkTree)),
        PatchSource::Compare { id, .. } => (Some(Rev(id.clone())), Some(WorkTree)),
        PatchSource::Range { base, head, file } => (
            (file.status != 'A').then(|| Rev(base.clone())),
            (file.status != 'D').then(|| Rev(head.clone())),
        ),
        PatchSource::Between { from, to, file } => (
            (file.status != 'A').then(|| Rev(from.clone())),
            (file.status != 'D').then(|| Rev(to.clone())),
        ),
        PatchSource::Blob { rev, .. } => (None, Some(Rev(rev.clone()))),
    }
}

/// Reads one side of an image into `dir` (named by a hash of its bytes) for display.
pub(super) fn load_image_side(
    repo: &Repo,
    side: &ImageSide,
    path: &str,
    dir: &std::path::Path,
) -> Result<PathBuf, String> {
    use sha2::{Digest, Sha256};
    let bytes = match side {
        ImageSide::WorkTree => std::fs::read(repo.root.join(path)).map_err(|e| e.to_string())?,
        ImageSide::Rev(rev) => repo.blob_at(rev, path).map_err(|e| e.to_string())?,
    };
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let ext = std::path::Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let hash: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let file = dir.join(format!("{hash}.{ext}"));
    if !file.exists() {
        std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
    }
    Ok(file)
}

actions!(git_eze_tools, [CloseSheet]);

/// The shortcut sheet's rows that match `query` (by name or by key), in the table's order.
fn sheet_matches(query: &str, cmds: &[keymap::Command]) -> Vec<usize> {
    if query.trim().is_empty() {
        return (0..cmds.len()).collect();
    }
    let texts: Vec<String> = cmds
        .iter()
        .map(|c| format!("{} {}", c.label, keymap::shown_keys(c)))
        .collect();
    let mut hits = palette::rank(query.trim(), texts.iter().map(String::as_str));
    hits.sort_unstable();
    hits
}

pub(super) fn bind_tool_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", CloseSheet, Some("Sheet"))]);
}

impl Tab {
    // ---- Palette and switcher ---------------------------------------------------------------

    pub(super) fn open_palette(
        &mut self,
        kind: PaletteKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = cx.new(|cx| CommandState::new(window, cx));
        state.update(cx, |s, cx| s.focus(window, cx));
        // Again once it is drawn: a press that opened it (the repository name) may still move
        // the focus on its way up, and the search field must have the keys so Enter works.
        let again = state.clone();
        window.defer(cx, move |w, cx| again.update(cx, |s, cx| s.focus(w, cx)));
        self.palette = Some(Palette {
            kind,
            state,
            query: String::new(),
        });
        self.sheet = false;
        cx.notify();
    }

    pub(super) fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// The repositories the switcher offers: open ones, pinned, then recent, each once.
    fn switcher_repos(&self, cx: &App) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        let open = app_state::open_repos(cx);
        for p in open
            .into_iter()
            .chain(self.settings.pinned.iter().cloned())
            .chain(self.settings.recent.iter().cloned())
        {
            let k = crate::app::hub::key(&p);
            if !out.iter().any(|o| crate::app::hub::key(o) == k) {
                out.push(p);
            }
        }
        out
    }

    fn render_palette(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ai = self.ai_available(cx);
        let p = self.palette.as_ref()?;
        let theme = cx.theme().clone();
        let weak = cx.entity().downgrade();
        let (w1, w2, w3) = (weak.clone(), weak.clone(), weak.clone());
        let mut command = Command::new(&p.state)
            .filterable(false)
            .max_h(px(420.))
            .on_query(move |q, _, cx| {
                let q = q.to_string();
                let _ = w1.update(cx, |t, cx| {
                    if let Some(p) = t.palette.as_mut() {
                        p.query = q;
                    }
                    cx.notify();
                });
            })
            .on_cancel(move |w, cx| {
                let _ = w2.update(cx, |t, cx| t.close_palette(w, cx));
            });
        match p.kind {
            PaletteKind::Commands => {
                let commands: Vec<_> = keymap::commands()
                    .into_iter()
                    .filter(|c| in_palette(c.id, ai))
                    .collect();
                // N2e: with nothing typed yet, the next steps for this repository come first.
                if p.query.is_empty() {
                    for sug in self.suggestions() {
                        if let Some(c) = commands.iter().find(|c| c.id == sug.command_id()) {
                            command = command.item(
                                CommandItem::new()
                                    .label(format!("{} {}", s::SUGGESTED, c.label))
                                    .action((c.action)()),
                            );
                        }
                    }
                }
                for i in palette::rank(&p.query, commands.iter().map(|c| c.label)) {
                    command = command.item(
                        CommandItem::new()
                            .label(commands[i].label)
                            .action((commands[i].action)()),
                    );
                }
                // The item's action is dispatched by the component; then the palette closes.
                command =
                    command
                        .placeholder(s::PALETTE_PLACEHOLDER)
                        .on_confirm(move |_, w, cx| {
                            let _ = w3.update(cx, |t, cx| t.close_palette(w, cx));
                        });
            }
            PaletteKind::Repos => {
                let repos = self.switcher_repos(cx);
                let labels: Vec<String> = repos.iter().map(|p| p.display().to_string()).collect();
                let order = palette::rank(&p.query, labels.iter().map(String::as_str));
                let picked: Vec<PathBuf> = order.iter().map(|&i| repos[i].clone()).collect();
                for &i in &order {
                    let name = repos[i]
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| labels[i].clone());
                    command =
                        command.item(CommandItem::new().label(format!("{name}  ·  {}", labels[i])));
                }
                // Always last: a new repository instead of an existing one.
                command = command.item(CommandItem::new().label(s::NEW_REPO_MENU));
                command =
                    command
                        .placeholder(s::SWITCH_PLACEHOLDER)
                        .on_confirm(move |ix, w, cx| {
                            let Some(path) = picked.get(ix.row).cloned() else {
                                let _ = w3.update(cx, |t, cx| {
                                    t.close_palette(w, cx);
                                    t.new_repo_dialog(w, cx);
                                });
                                return;
                            };
                            let _ = w3.update(cx, |t, cx| {
                                t.close_palette(w, cx);
                                let target = if t.repo.is_some() {
                                    Target::NewTab
                                } else {
                                    Target::Here
                                };
                                t.open_repo_in(path, target, w, cx);
                            });
                        });
            }
            PaletteKind::Views => {
                let names: Vec<String> = self.saved_views().into_iter().map(|v| v.name).collect();
                let order = palette::rank(&p.query, names.iter().map(String::as_str));
                let picked: Vec<String> = order.iter().map(|&i| names[i].clone()).collect();
                for &i in &order {
                    command = command.item(CommandItem::new().label(names[i].clone()));
                }
                command = command
                    .placeholder(s::VIEW_PLACEHOLDER)
                    .on_confirm(move |ix, w, cx| {
                        let Some(name) = picked.get(ix.row).cloned() else {
                            return;
                        };
                        let _ = w3.update(cx, |t, cx| {
                            t.close_palette(w, cx);
                            t.apply_view(&name, cx);
                        });
                    });
            }
            PaletteKind::CommitTypes => {
                let types = crate::app::commit_help::TYPES;
                let labels: Vec<String> = types.iter().map(|(t, w)| format!("{t}: {w}")).collect();
                let order = palette::rank(&p.query, labels.iter().map(String::as_str));
                let picked: Vec<&'static str> = order.iter().map(|&i| types[i].0).collect();
                for &i in &order {
                    command = command.item(CommandItem::new().label(labels[i].clone()));
                }
                command =
                    command
                        .placeholder(s::COMMIT_TYPE_PLACEHOLDER)
                        .on_confirm(move |ix, w, cx| {
                            let Some(ty) = picked.get(ix.row).copied() else {
                                return;
                            };
                            let _ = w3.update(cx, |t, cx| {
                                t.close_palette(w, cx);
                                t.set_commit_type(ty, w, cx);
                            });
                        });
            }
            PaletteKind::Accounts => {
                use crate::forge::github::accounts::SwitcherEntry;
                let entries = self.switcher_entries(cx);
                let labels: Vec<String> = entries
                    .iter()
                    .map(|e| match e {
                        SwitcherEntry::Account { account, current } => {
                            // Each account says which provider it signs in to.
                            let mut l = format!(
                                "@{}  {}",
                                account.login,
                                super::github::forge_name(account.kind)
                            );
                            if account.config_dir.is_none() {
                                l = format!("{l}  {}", s::ACCT_YOUR_GH);
                            }
                            if *current {
                                l = format!("{l}  {}", s::ACCT_CURRENT);
                            }
                            l
                        }
                        SwitcherEntry::Add => s::ACCT_ADD.to_string(),
                        SwitcherEntry::AddOff => {
                            format!("{}  {}", s::ACCT_ADD, s::ACCT_ONE_PER_HOST)
                        }
                    })
                    .collect();
                let order = palette::rank(&p.query, labels.iter().map(String::as_str));
                let picked: Vec<SwitcherEntry> =
                    order.iter().map(|&i| entries[i].clone()).collect();
                for &i in &order {
                    let label = labels[i].clone();
                    let item = if entries[i] == SwitcherEntry::AddOff {
                        // Greyed, the reason in the label.
                        let muted = theme.muted_foreground;
                        CommandItem::new()
                            .label(label.clone())
                            .child(move |_, _| div().text_color(muted).child(label.clone()))
                    } else {
                        CommandItem::new().label(label)
                    };
                    command = command.item(item);
                }
                command =
                    command
                        .placeholder(s::ACCT_SWITCH_PLACEHOLDER)
                        .on_confirm(move |ix, w, cx| {
                            let Some(e) = picked.get(ix.row).cloned() else {
                                return;
                            };
                            let _ = w3.update(cx, |t, cx| {
                                t.close_palette(w, cx);
                                match e {
                                    SwitcherEntry::Account { account, .. } => {
                                        t.switch_account(account, cx)
                                    }
                                    SwitcherEntry::Add => t.open_sign_in(None, w, cx),
                                    // Greyed: one sign-in per host (the label says why).
                                    SwitcherEntry::AddOff => {}
                                }
                            });
                        });
            }
        }
        let close = weak.clone();
        Some(
            deferred(crate::ui::modal::backdrop(
                "palette-backdrop",
                window,
                cx,
                px(48.),
                div()
                    .id("palette")
                    .w(px(560.))
                    .max_w_full()
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .radius_overlay()
                    .shadow_lg()
                    .occlude()
                    .child(command),
                move |w, cx| {
                    let _ = close.update(cx, |t, cx| t.close_palette(w, cx));
                },
            ))
            .with_priority(2)
            .into_any_element(),
        )
    }

    // ---- Shortcut sheet ----------------------------------------------------------------------

    fn render_sheet(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.sheet {
            return None;
        }
        let theme = cx.theme().clone();
        let query = self
            .sheet_query
            .as_ref()
            .map(|q| q.read(cx).value().to_string())
            .unwrap_or_default();
        let all: Vec<_> = keymap::commands()
            .into_iter()
            .filter(|c| !c.keys.is_empty())
            .collect();
        let shown = sheet_matches(&query, &all);
        let empty = shown.is_empty();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (area, group) in keymap::by_area(&all, &shown) {
            rows.push(
                div()
                    .pt_3()
                    .pb_1()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child(area.label())
                    .into_any_element(),
            );
            for i in group {
                let c = &all[i];
                rows.push(
                    div()
                        .flex()
                        .gap_3()
                        .py_1()
                        .child(clip(("sheet-label", i), c.label.to_string()).flex_1())
                        .child(
                            div()
                                .flex_none()
                                .text_color(theme.muted_foreground)
                                .child(keymap::shown_keys(c)),
                        )
                        .into_any_element(),
                );
            }
        }
        let close = cx.entity().downgrade();
        Some(
            deferred(crate::ui::modal::backdrop(
                "sheet-backdrop",
                window,
                cx,
                px(48.),
                div()
                    .id("sheet")
                    .key_context("Sheet")
                    .track_focus(&self.sheet_focus)
                    .on_action(cx.listener(|this, _: &CloseSheet, w, cx| this.toggle_sheet(w, cx)))
                    // Esc closes it even while the search box has the keys (the box
                    // would otherwise take the Esc for itself).
                    .capture_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                        if e.keystroke.key == "escape" {
                            cx.stop_propagation();
                            this.toggle_sheet(w, cx);
                        }
                    }))
                    .w(px(560.))
                    .max_w_full()
                    .max_h(px(560.))
                    .overflow_y_scrollbar()
                    .p_3()
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .radius_overlay()
                    .shadow_lg()
                    .occlude()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .pb_2()
                            .child(
                                div()
                                    .flex_1()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(s::CMD_SHORTCUTS),
                            )
                            .child(crate::ui::toolbar::pointer(
                                crate::ui::button::secondary(
                                    "sheet-close",
                                    crate::ui::button::Size::Regular,
                                )
                                .label(s::CLOSE)
                                .on_click(cx.listener(|this, _, w, cx| this.toggle_sheet(w, cx))),
                                true,
                            )),
                    )
                    .children(
                        self.sheet_query
                            .as_ref()
                            .map(|q| div().pb_2().child(Input::new(q))),
                    )
                    .when(empty, |d| {
                        d.child(crate::ui::pattern::empty(s::SHEET_NONE, cx))
                    })
                    .children(rows),
                move |w, cx| {
                    let _ = close.update(cx, |t, cx| t.toggle_sheet(w, cx));
                },
            ))
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// The palette and the sheet, drawn over the workspace.
    pub(super) fn render_overlays(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        [
            self.render_palette(window, cx),
            self.render_sheet(window, cx),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub(super) fn toggle_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sheet = !self.sheet;
        self.palette = None;
        if self.sheet {
            let q = cx.new(|cx| InputState::new(window, cx).placeholder(s::SHEET_SEARCH));
            cx.subscribe(&q, |_, _, _: &InputEvent, cx| cx.notify())
                .detach();
            q.update(cx, |i, cx| i.focus(window, cx));
            self.sheet_query = Some(q);
        } else {
            self.sheet_query = None;
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    // ---- Back and forward, and moving between panes -----------------------------------------

    /// Records a selected commit for back and forward.
    pub(super) fn record_visit(&mut self, id: String) {
        if !self.navigating {
            self.nav.visit(id);
        }
    }

    pub(super) fn go(&mut self, forward: bool, cx: &mut Context<Self>) {
        let id = if forward {
            self.nav.forward()
        } else {
            self.nav.back()
        };
        if let Some(id) = id {
            self.navigating = true;
            self.jump_to_commit(id, true, cx);
            self.navigating = false;
        }
    }

    pub(super) fn focus_pane(&mut self, pane: u8, window: &mut Window, cx: &mut Context<Self>) {
        let handle = match pane {
            0 => self.graph_focus.clone(),
            1 => self.files_focus.clone(),
            _ => self.diff_focus.clone(),
        };
        window.focus(&handle, cx);
        // Moving to the files with no diff open opens the first one.
        if pane == 1 && self.diff_open.is_none() {
            self.step_file(0, cx);
        }
        cx.notify();
    }

    /// The files the right pane lists now, in order.
    fn visible_sources(&self) -> Vec<PatchSource> {
        let Some(state) = self.repo.as_ref() else {
            return Vec::new();
        };
        match state.selected_commit() {
            Some(c) => match (&state.compare, &state.commit_files) {
                (Some((cid, files)), _) if *cid == c.id => files
                    .iter()
                    .map(|f| PatchSource::Compare {
                        id: c.id.clone(),
                        file: f.clone(),
                    })
                    .collect(),
                (_, Some((cid, files))) if *cid == c.id => files
                    .iter()
                    .map(|f| PatchSource::Commit {
                        id: c.id.clone(),
                        file: f.clone(),
                    })
                    .collect(),
                _ => Vec::new(),
            },
            None => {
                let Some(st) = state.status.as_ref() else {
                    return Vec::new();
                };
                let unstaged = st.unstaged().map(|f| {
                    if matches!(f.state, FileState::Untracked) {
                        PatchSource::Untracked {
                            path: f.path.clone(),
                        }
                    } else {
                        PatchSource::Unstaged {
                            path: f.path.clone(),
                        }
                    }
                });
                let staged = st.staged().map(|f| PatchSource::Staged {
                    path: f.path.clone(),
                });
                unstaged.chain(staged).collect()
            }
        }
    }

    /// Opens the next (`1`), previous (`-1`) or current (`0`) file of the right pane.
    pub(super) fn step_file(&mut self, delta: isize, cx: &mut Context<Self>) {
        let list = self.visible_sources();
        if list.is_empty() {
            return;
        }
        let at = self
            .diff_open
            .as_ref()
            .and_then(|o| list.iter().position(|s| s == o));
        let next = match at {
            None => 0,
            Some(i) => (i as isize + delta).clamp(0, list.len() as isize - 1) as usize,
        };
        if at != Some(next) {
            self.open_diff(list[next].clone(), cx);
        }
    }

    // ---- Diff tools --------------------------------------------------------------------------

    pub(super) fn patch_context(&self) -> Option<u32> {
        self.whole_file.then_some(WHOLE_FILE_CONTEXT)
    }

    pub(super) fn toggle_whole_file(&mut self, cx: &mut Context<Self>) {
        self.whole_file = !self.whole_file;
        if let Some(src) = self.diff_open.clone() {
            self.diff_open = None;
            self.open_diff(src, cx);
        }
        cx.notify();
    }

    pub(super) fn open_diff_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.diff_open.is_none() {
            return;
        }
        if self.diff_find.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(s::FIND_IN_DIFF));
            let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| match ev {
                InputEvent::Change => this.update_diff_find(cx),
                InputEvent::PressEnter { shift, .. } => {
                    this.diff_find_step(if *shift { -1 } else { 1 }, cx)
                }
                _ => {}
            });
            self.diff_find = Some(DiffFind {
                input,
                match_case: false,
                matches: Vec::new(),
                current: 0,
                _sub: sub,
            });
        }
        if let Some(f) = &self.diff_find {
            f.input.update(cx, |i, cx| i.focus(window, cx));
        }
        cx.notify();
    }

    /// Finds the text again in the diff's lines (after typing, or a new patch).
    pub(super) fn update_diff_find(&mut self, cx: &mut Context<Self>) {
        let Some(f) = self.diff_find.as_ref() else {
            return;
        };
        let query = f.input.read(cx).value().to_string();
        let case = f.match_case;
        let mut matches = Vec::new();
        if let Some(rows) = &self.diff_rows {
            for c in rows.lines() {
                for r in crate::app::find::find_all(&c.text, &query, case) {
                    matches.push((c.at, r));
                }
            }
        }
        if let Some(f) = self.diff_find.as_mut() {
            f.matches = matches;
            f.current = 0;
        }
        self.diff_find_step(0, cx);
    }

    fn diff_find_step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(f) = self.diff_find.as_mut() else {
            return;
        };
        if f.matches.is_empty() {
            cx.notify();
            return;
        }
        let n = f.matches.len() as isize;
        f.current = (f.current as isize + delta).rem_euclid(n) as usize;
        let at = f.matches[f.current].0;
        self.scroll_diff_to(at);
        cx.notify();
    }

    pub(super) fn close_diff_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.diff_find.take().is_some() {
            window.focus(&self.diff_focus, cx);
            cx.notify();
        }
    }

    pub(super) fn render_diff_find(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let f = self.diff_find.as_ref()?;
        let theme = cx.theme().clone();
        let count = if f.matches.is_empty() {
            s::NO_MATCHES.to_string()
        } else {
            format!("{} {} {}", f.current + 1, s::MATCHES_OF, f.matches.len())
        };
        Some(
            div()
                .key_context("DiffFind")
                .on_action(cx.listener(|this, _: &CloseSearch, w, cx| this.close_diff_find(w, cx)))
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(theme.border)
                .child(div().flex_1().min_w(px(120.)).child(Input::new(&f.input)))
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::choice(
                        "find-case",
                        f.match_case,
                        crate::ui::button::Size::Regular,
                    )
                    .label(s::MATCH_CASE)
                    .tooltip(s::MATCH_CASE_TIP)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(f) = this.diff_find.as_mut() {
                            f.match_case = !f.match_case;
                        }
                        this.update_diff_find(cx);
                    })),
                    true,
                ))
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::secondary("find-prev", crate::ui::button::Size::Regular)
                        .label("↑")
                        .tooltip(s::FIND_PREV)
                        .on_click(cx.listener(|this, _, _, cx| this.diff_find_step(-1, cx))),
                    true,
                ))
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::secondary("find-next", crate::ui::button::Size::Regular)
                        .label("↓")
                        .tooltip(s::FIND_NEXT)
                        .on_click(cx.listener(|this, _, _, cx| this.diff_find_step(1, cx))),
                    true,
                ))
                .child(
                    clip("find-count", count)
                        .flex_shrink(1.)
                        .max_w(px(160.))
                        .text_xs()
                        .text_color(theme.muted_foreground),
                )
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::secondary("find-close", crate::ui::button::Size::Regular)
                        .label("×")
                        .tooltip(s::CLOSE)
                        .on_click(cx.listener(|this, _, w, cx| this.close_diff_find(w, cx))),
                    true,
                ))
                .into_any_element(),
        )
    }

    // ---- Opening repositories in tabs and windows -------------------------------------------

    /// Opens a repository here, in a new tab or in a new window; when it is already open
    /// anywhere, that tab is brought forward instead.
    pub(super) fn open_repo_in(
        &mut self,
        path: PathBuf,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let other = app_state::open_view(&path, self.id, cx);
        let k = crate::app::hub::key(&path);
        let here = self.root().is_some_and(|r| crate::app::hub::key(&r) == k);
        let target = match opening(other.is_some(), here, target) {
            Opening::Focus => {
                if let Some(other) = other {
                    cx.defer(move |cx| {
                        app_state::focus_view(&other, cx);
                    });
                }
                return;
            }
            Opening::Nothing => return,
            Opening::Open(t) => t,
        };
        match target {
            Target::Here => self.open(path, cx),
            Target::NewTab => {
                let handle = window.window_handle();
                cx.defer(move |cx| app_state::add_tab_to(handle, Some(path), cx));
            }
            Target::NewWindow => cx.defer(move |cx| {
                app_state::open_window(
                    WindowSession {
                        tabs: vec![path],
                        ..Default::default()
                    },
                    cx,
                )
            }),
        }
    }

    // ---- Browse a commit's files ------------------------------------------------------------

    pub(super) fn browse_at(&mut self, rev: String, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        self.close_diff(cx);
        self.pr_view = None;
        self.explore = Some(explore::Explore::Browse {
            rev: rev.clone(),
            files: None,
        });
        cx.spawn(async move |this, cx| {
            let files = {
                let rev = rev.clone();
                cx.background_spawn(async move { repo.tree_files(&rev) })
                    .await
                    .map_err(|e| e.to_string())
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(explore::Explore::Browse { rev: r, files: f }) = this.explore.as_mut()
                    && *r == rev
                {
                    *f = Some(files);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
}

/// The zoom's controls: −, the percentage, + and Reset. Used on the settings page and in the
/// toolbar's zoom pill; `id` keeps their element ids apart.
pub(crate) fn scale_controls(scale: u32, id: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(crate::ui::toolbar::pointer(
            crate::ui::button::secondary((id, 0usize), crate::ui::button::Size::Regular)
                .label("−")
                .tooltip(s::CMD_ZOOM_OUT)
                .disabled(scale <= MIN_SCALE)
                .on_click(|_, _, cx| zoom(cx, false)),
            scale > MIN_SCALE,
        ))
        .child(div().w(px(56.)).text_center().child(format!("{scale}%")))
        .child(crate::ui::toolbar::pointer(
            crate::ui::button::secondary((id, 1usize), crate::ui::button::Size::Regular)
                .label("+")
                .tooltip(s::CMD_ZOOM_IN)
                .disabled(scale >= MAX_SCALE)
                .on_click(|_, _, cx| zoom(cx, true)),
            scale < MAX_SCALE,
        ))
        .child(crate::ui::toolbar::pointer(
            crate::ui::button::secondary((id, 2usize), crate::ui::button::Size::Regular)
                .label(s::SET_RESET)
                .on_click(|_, _, cx| {
                    app_state::update_settings(cx, |s| {
                        s.ui_scale = crate::app::settings::DEFAULT_SCALE
                    })
                }),
            true,
        ))
}

/// Moves the zoom one step up or down the list (`zoom::STEPS`).
pub(crate) fn zoom(cx: &mut App, up: bool) {
    app_state::update_settings(cx, |s| {
        s.ui_scale = crate::ui::zoom::step(s.scale(), up).clamp(MIN_SCALE, MAX_SCALE)
    });
}

/// The next theme: dark, light, midnight, paper, follow the OS.
pub(super) fn cycle_theme(cx: &mut App) {
    app_state::update_settings(cx, |s| s.theme = s.theme.next());
}

/// Whether the palette lists the command `id`: never itself (it is already open), and the AI
/// commands only when AI is available here (D8).
fn in_palette(id: &str, ai: bool) -> bool {
    id != "command-palette" && (ai || !id.starts_with("ai-"))
}

#[cfg(test)]
mod tests {
    use super::{ImageSide, image_sides, load_image_side};

    #[test]
    fn the_palette_does_not_list_itself() {
        assert!(!super::in_palette("command-palette", true));
        assert!(super::in_palette("refresh", false));
        assert!(!super::in_palette("ai-review", false));
        assert!(super::in_palette("ai-review", true));
    }
    use crate::git::diff::{ChangedFile, PatchSource};
    use crate::git::repo::testutil;

    #[test]
    fn the_sheet_search_keeps_table_order_and_matches_names_and_keys() {
        let all: Vec<_> = crate::ui::keymap::commands()
            .into_iter()
            .filter(|c| !c.keys.is_empty())
            .collect();
        assert_eq!(super::sheet_matches("", &all).len(), all.len());
        let hits = super::sheet_matches("refresh", &all);
        assert!(!hits.is_empty() && hits.len() < all.len());
        assert!(hits.windows(2).all(|w| w[0] < w[1]));
        assert!(
            hits.iter()
                .any(|&i| all[i].label == crate::ui::strings::REFRESH)
        );
        assert!(
            super::sheet_matches("F5", &all)
                .iter()
                .any(|&i| all[i].label == crate::ui::strings::REFRESH)
        );
        assert!(super::sheet_matches("zzqqxx", &all).is_empty());
    }

    fn file(status: char) -> ChangedFile {
        ChangedFile {
            status,
            path: "a.png".into(),
            old_path: None,
        }
    }

    #[test]
    fn image_sides_follow_the_source() {
        use ImageSide::*;
        let c = PatchSource::Commit {
            id: "abc".into(),
            file: file('M'),
        };
        assert_eq!(
            image_sides(&c),
            (Some(Rev("abc^".into())), Some(Rev("abc".into())))
        );
        let added = PatchSource::Commit {
            id: "abc".into(),
            file: file('A'),
        };
        assert_eq!(image_sides(&added).0, None);
        let p = || "a.png".to_string();
        assert_eq!(
            image_sides(&PatchSource::Unstaged { path: p() }),
            (Some(Rev(String::new())), Some(WorkTree))
        );
        assert_eq!(
            image_sides(&PatchSource::Staged { path: p() }),
            (Some(Rev("HEAD".into())), Some(Rev(String::new())))
        );
        assert_eq!(
            image_sides(&PatchSource::Untracked { path: p() }),
            (None, Some(WorkTree))
        );
    }

    #[test]
    fn image_sides_read_a_revision_the_index_and_the_work_tree() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("r");
        std::fs::create_dir_all(&root).unwrap();
        testutil::init(&root);
        let repo = testutil::user_repo(&root);
        std::fs::write(root.join("p.png"), b"\x89PNG one").unwrap();
        testutil::git(&root, &["add", "p.png"]);
        testutil::git(&root, &["commit", "-qm", "img"]);
        std::fs::write(root.join("p.png"), b"\x89PNG two").unwrap();
        let cache = tmp.path().join("cache");
        let old = load_image_side(&repo, &ImageSide::Rev("HEAD".into()), "p.png", &cache).unwrap();
        let index =
            load_image_side(&repo, &ImageSide::Rev(String::new()), "p.png", &cache).unwrap();
        let new = load_image_side(&repo, &ImageSide::WorkTree, "p.png", &cache).unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), b"\x89PNG one");
        assert_eq!(old, index, "same bytes, one cached file");
        assert_eq!(std::fs::read(&new).unwrap(), b"\x89PNG two");
        assert!(new.extension().is_some_and(|e| e == "png"));
        // Browsing a commit lists its files and reads one as a whole-file patch.
        assert_eq!(repo.tree_files("HEAD").unwrap(), ["p.png"]);
        std::fs::write(root.join("t.txt"), "a\nb\n").unwrap();
        testutil::git(&root, &["add", "t.txt"]);
        testutil::git(&root, &["commit", "-qm", "text"]);
        let patch = repo
            .patch(&PatchSource::Blob {
                rev: "HEAD".into(),
                path: "t.txt".into(),
            })
            .unwrap();
        assert!(patch.contains("+a\n+b\n"));
    }
}

#[cfg(test)]
mod opening_tests {
    use super::{Opening, Target, opening};

    #[test]
    fn opening_goes_to_the_view_already_showing_it_else_where_asked() {
        assert_eq!(opening(true, false, Target::NewTab), Opening::Focus);
        assert_eq!(opening(false, true, Target::NewWindow), Opening::Nothing);
        for t in [Target::Here, Target::NewTab, Target::NewWindow] {
            assert_eq!(opening(false, false, t), Opening::Open(t));
        }
    }
}
