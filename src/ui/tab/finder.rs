//! Finding from the palette: commands, branches and commits in one list, and the branch picker
//! the toolbar's branch name opens.

use gpui_kit::component::command::{Command, CommandGroup, CommandItem};

use super::tools::PaletteKind;
use super::*;
use crate::app::{finder, palette};
use crate::git::log::Commit;
use crate::git::refs::Ref;
use crate::ui::zoom::px;
use crate::ui::{icons, keymap};

/// How many branches and commits show beside the commands, and in the branch picker.
const BESIDE_COMMANDS: usize = 8;
const PICKER: usize = 200;

/// What the palette found for the text typed, worked out once per change of it: rendering then
/// never searches the history.
#[derive(Default)]
pub(super) struct Found {
    pub(super) branches: Vec<Ref>,
    pub(super) commits: Vec<Commit>,
}

/// What choosing a row does.
#[derive(Clone)]
enum Pick {
    /// The row's own action is dispatched by the component.
    Command,
    Branch(Ref),
    Commit(String),
    NewBranch,
}

/// One heading of the palette's list, its rows and what each does.
struct Section {
    label: &'static str,
    rows: Vec<(CommandItem, Pick)>,
}

impl Tab {
    /// Takes the palette's new text and finds what it names.
    pub(super) fn palette_typed(&mut self, query: String, cx: &mut Context<Self>) {
        let Some(kind) = self.palette.as_ref().map(|p| p.kind) else {
            return;
        };
        let found = self.find_for_palette(kind, &query);
        if kind == PaletteKind::Commands && found.commits.is_empty() {
            self.find_unloaded_commit(&query, cx);
        }
        if let Some(p) = self.palette.as_mut() {
            p.query = query;
            p.found = found;
        }
        cx.notify();
    }

    /// The branches and loaded commits `query` names, for a palette of this kind.
    pub(super) fn find_for_palette(&self, kind: PaletteKind, query: &str) -> Found {
        let Some(state) = self.repo.as_ref() else {
            return Found::default();
        };
        let limit = match kind {
            PaletteKind::Branches => PICKER,
            PaletteKind::Commands if !query.trim().is_empty() => BESIDE_COMMANDS,
            _ => return Found::default(),
        };
        let branches = finder::branches(query, &state.refs, &state.left_branches, limit)
            .into_iter()
            .map(|i| state.refs[i].clone())
            .collect();
        let commits = if kind == PaletteKind::Commands {
            finder::commits(query, &state.commits, limit)
                .into_iter()
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        Found { branches, commits }
    }

    /// The text looks like a commit id the graph has not loaded: git is asked for it.
    fn find_unloaded_commit(&self, query: &str, cx: &mut Context<Self>) {
        let (Some(prefix), Some(state)) = (finder::id_prefix(query), self.repo.as_ref()) else {
            return;
        };
        let repo = state.repo.clone();
        let typed = query.to_string();
        cx.spawn(async move |this, cx| {
            let Some(commit) = repo.commit_by_prefix(&prefix).await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                // Only while the same text is still there.
                if let Some(p) = this.palette.as_mut()
                    && p.query == typed
                {
                    p.found.commits = vec![commit];
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The command palette: commands, then the branches and commits the text names. A branch
    /// that matches better than any command comes first, so Enter takes it.
    pub(super) fn palette_commands(&self, command: Command, cx: &mut Context<Self>) -> Command {
        let Some(p) = self.palette.as_ref() else {
            return command;
        };
        let ai = self.ai_available(cx);
        let commands: Vec<_> = keymap::commands()
            .into_iter()
            .filter(|c| tools::in_palette(c.id, ai))
            .collect();
        let mut rows = Vec::new();
        // N2e: with nothing typed yet, the next steps for this repository come first.
        if p.query.is_empty() {
            for sug in self.suggestions() {
                if let Some(c) = commands.iter().find(|c| c.id == sug.command_id()) {
                    let label = crate::msg!("suggested-label", label = c.label);
                    let item = CommandItem::new().label(label).action((c.action)());
                    rows.push((item, Pick::Command));
                }
            }
        }
        let ranked = palette::rank(&p.query, commands.iter().map(|c| c.label));
        let best_command = ranked
            .first()
            .and_then(|&i| palette::score(&p.query, commands[i].label));
        let best_branch = p
            .found
            .branches
            .first()
            .and_then(|r| palette::score(&p.query, &r.name));
        for i in ranked {
            let item = CommandItem::new()
                .label(commands[i].label)
                .action((commands[i].action)());
            rows.push((item, Pick::Command));
        }
        let mut sections = vec![
            Section {
                label: s::FIND_COMMANDS.get(),
                rows,
            },
            Section {
                label: s::FIND_BRANCHES.get(),
                rows: p.found.branches.iter().map(branch_row).collect(),
            },
            Section {
                label: s::FIND_COMMITS.get(),
                rows: self.commit_rows(&p.found.commits, cx),
            },
        ];
        if best_branch > best_command {
            sections.swap(0, 1);
        }
        self.with_sections(command.placeholder(s::FIND_ANYTHING), sections, cx)
    }

    /// The branch picker: every branch but the one you are on, then a new one.
    pub(super) fn palette_branches(&self, command: Command, cx: &mut Context<Self>) -> Command {
        let Some(p) = self.palette.as_ref() else {
            return command;
        };
        let mut rows: Vec<_> = p.found.branches.iter().map(branch_row).collect();
        let new = CommandItem::new()
            .label(s::CMD_NEW_BRANCH)
            .icon(icons::NEW_BRANCH);
        rows.push((new, Pick::NewBranch));
        let label = s::FIND_BRANCHES;
        let sections = vec![Section {
            label: label.get(),
            rows,
        }];
        self.with_sections(command.placeholder(s::FIND_BRANCH), sections, cx)
    }

    fn commit_rows(&self, commits: &[Commit], cx: &App) -> Vec<(CommandItem, Pick)> {
        let muted = cx.theme().muted_foreground;
        let abbrev = self.repo.as_ref().map_or(7, |st| st.repo.abbrev);
        commits
            .iter()
            .map(|c| {
                let short = crate::git::oid::short(&c.id, abbrev).to_string();
                let (subject, author) = (c.subject.clone(), c.author_name.clone());
                let item = CommandItem::new()
                    .label(format!("{subject}, {author}, {short}"))
                    .child(move |_, _| {
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .min_w_0()
                            .child(icons::row(icons::SHOW_IN_GRAPH).flex_none())
                            .child(
                                crate::ui::labels::clip_plain("found-subject", subject.clone())
                                    .flex_1(),
                            )
                            .child(
                                crate::ui::labels::clip_plain("found-author", author.clone())
                                    .max_w(px(140.))
                                    .text_color(muted),
                            )
                            .child(div().flex_none().text_color(muted).child(short.clone()))
                    });
                (item, Pick::Commit(c.id.clone()))
            })
            .collect()
    }

    /// Adds the sections that have rows, and what Enter or a click on each row does.
    fn with_sections(
        &self,
        mut command: Command,
        sections: Vec<Section>,
        cx: &mut Context<Self>,
    ) -> Command {
        let mut picks: Vec<Vec<Pick>> = Vec::new();
        for section in sections.into_iter().filter(|s| !s.rows.is_empty()) {
            let (items, does): (Vec<_>, Vec<_>) = section.rows.into_iter().unzip();
            command = command.group(CommandGroup::new().label(section.label).items(items));
            picks.push(does);
        }
        let weak = cx.entity().downgrade();
        command.on_confirm(move |ix, w, cx| {
            let pick = picks.get(ix.section).and_then(|rows| rows.get(ix.row));
            let pick = pick.cloned();
            let _ = weak.update(cx, |t, cx| {
                t.close_palette(w, cx);
                if let Some(pick) = pick {
                    t.take_pick(pick, w, cx);
                }
            });
        })
    }

    fn take_pick(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        match pick {
            Pick::Command => {}
            Pick::Branch(r) if self.can_act() => self.activate_ref(r, window, cx),
            Pick::NewBranch if self.can_act() => self.create_branch_at("HEAD".into(), window, cx),
            Pick::Branch(_) | Pick::NewBranch => {}
            Pick::Commit(id) => {
                // The graph may be behind a page: the commit is shown, not picked out of sight.
                self.settings_page = None;
                self.updates_page = None;
                self.issue_view = None;
                self.jump_to_commit(id, true, cx);
            }
        }
    }
}

fn branch_row(r: &Ref) -> (CommandItem, Pick) {
    let icon = match r.kind {
        RefKind::Remote => icons::REMOTE,
        _ => icons::LOCAL,
    };
    let item = CommandItem::new().label(r.name.clone()).icon(icon);
    (item, Pick::Branch(r.clone()))
}
