# Glossary

One word per thing. Read before naming anything; edit the row in the same commit as a rename. Where the UI word
differs from the code word, the row says so. Written by agents and can be wrong: the maintainer is the authority.

| Word | What it IS | What it is NOT |
| --- | --- | --- |
| commit | A git commit, read by `git log` into `git::log::Commit` and drawn as one graph row. | Not the work-in-progress row, which is not a commit yet. |
| work-in-progress row (UI: WIP row) | Row 0 of the graph when the working tree is dirty, showing a count of changed files; selecting it is `Selection::WorkingTree`. | Not a commit, and not a stash. |
| graph | The centre list of commits with lanes and ref labels (`Workspace::render_graph`, `ui::graph_view`). | Not `git log --graph` output: the app lays the lanes out itself. |
| lane | One vertical line in the graph, waiting for one commit; laid out by the pure `graph::Layout` into `graph::Row`s. | Not a branch: a lane is a drawing column and can carry several branches over time. |
| page | One batch of commits loaded into the graph (`Repo::log_page`), more loaded as the list nears its end. | Not a UI page or screen. |
| ref | A branch, remote branch, tag, stash or HEAD, read into `git::refs::Ref` with a `RefKind`. | Not a revision expression like `HEAD~2`. |
| staged | Changes in the index, against HEAD (`PatchSource::Staged`, UI: Staged Files). | Not committed. |
| unstaged | Changes in the working tree, against the index, plus untracked files (`PatchSource::Unstaged`, `PatchSource::Untracked`, UI: Unstaged Files). | Not "untracked" alone: untracked is one kind of unstaged. |
| hunk | One `@@` block of a unified diff (`git::patch::Hunk`); staged, unstaged or discarded as a unit from the hunk bar. | Not a line selection, which can be part of a hunk. |
| patch | Unified-diff text: read from git (`Repo::patch`), and built by `git::patch` from a hunk or line selection to feed `git apply` (`ApplyTo`). | Not a commit or a file on disk. |
| patch source | Where a patch comes from: `PatchSource::{Commit, Unstaged, Staged, Untracked}`. | Not the patch text itself. |
| diff | The view of a patch in the centre (`gpui_kit::component::diff`), unified or split. | Not the patch text; the diff component parses its own copy. |
| line selection | The range of diff lines the user picked, kept by the workspace in `line_selection` from `DiffEvent`s. | Not the diff component's own selection, which it clears on any click. |
| discard | Throw away changes (`Repo::discard`, `ApplyTo::WorktreeReverse`), always after a confirmation. | Not unstage, which keeps the change in the working tree. |
| command log | The record of every `git`/`gh` command the app ran (`git::runner::CommandLog` of `LogEntry`), shown in the bottom panel, copyable. | Not `git log`, and not the app's `tracing` output. |
| runner | `git::runner::Runner`: the one place `git` and `gh` are spawned, as argument vectors, logged. | Not a shell; it never builds a command string to run. |
| Mode::Background | A read the app starts by itself: `GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`, `GH_PROMPT_DISABLED=1`, takes no optional locks and never prompts. | Not "async": both modes run off the UI thread. |
| Mode::User | A user action: may take locks, and lets a credential helper show its own prompt. | Not a privilege level. |
| repo | A local git repository opened through `git::repo::Repo` (typed reads; writes in `git::ops`). | Not a GitHub repository, which is `owner/name` from `Repo::github_repo`. |
| avatar (UI: author picture) | An author's picture from `src/avatar/`: GitHub noreply, then `gh api`, then Gravatar; initials otherwise. Off with `no_avatars`. | Not a GitHub login or account. |
| settings | `app::settings::Settings`, TOML in the OS config dir (or `RUSTYGIT_CONFIG_DIR`) (`git_path`, `gh_path`, `no_avatars`, `theme`, `recent`, `pinned`, `pull_mode`, `fetch_interval_minutes`, `ui_font`, `mono_font`, `ui_scale`, `default_pr_base`, `show_private_refs`, `restore_session`), shared by every window (`ui::app_state`), edited on the settings page. | Not git config, which the app never writes; not repository settings. |
| theme | Dark (default), light or follow the system, `ThemeChoice`, applied with fonts and size through `app_state::apply_appearance`. | Not a per-view colour choice: views read colours from the theme. |
| workspace | `ui::workspace::Workspace`, the window's root view holding the open repo, graph, diff, detail pane and log. | Not a Cargo workspace (this is one package). |
| reference client | The desktop Git client the maintainer has used for years and asked the app to feel familiar to. Never named in this repo. | Not a source of code, look or branding. |
| gate | The three checks: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. | Not a CI-only check: it is run locally first. |
| ref label | One chip in the graph's refs column or the expanded list (`app::ref_labels::Label`): a branch or tag with where it exists (laptop = this computer, remote picture or initial = a remote). | Not a ref itself: a label can stand for a local branch and its in-sync upstream together. |
| remote picture | The GitHub owner's picture shown for a remote (`avatar::resolve_owner`), else a circle with the remote's initial. | Not an author picture (avatar). |
| local only (tag) | A tag the default remote does not have, known from `git ls-remote --tags` after a fetch; marked with a crossed cloud. | Not "unpushed branch", which is a branch with no upstream or commits ahead. |
| upstream | The remote branch a local branch tracks (`Ref::upstream`, set by Push or Set upstream). | Not the remote itself. |
| ahead / behind (UI: ↑n ↓n) | Commits on a branch not on its upstream, and the reverse (`Ref::ahead`, `Ref::behind`); "gone" when the upstream was deleted. | Not a count against the default branch. |
| pull mode | How Pull integrates: `PullMode::{FfIfPossible, FfOnly, Rebase}` (UI: Fast-forward if possible, Fast-forward only, Rebase), remembered in settings. | Not merge or rebase from a branch's menu (`Repo::merge`, `rebase_onto`). |
| stash | Uncommitted work set aside by `git stash` (`git::stash::Stash`, selector `stash@{n}`), listed under STASHES and drawn as one node beside the commit it was made on. | Not a branch or a commit of the user's: git's bookkeeping commits inside it are hidden. |
| undo / redo | Putting HEAD back to before the last action, read from HEAD's reflog (`git::reflog::plan`), and back again (`RepoState::redo`). | Not an editor undo, and never a push taken back. |
| in-progress operation | A merge, cherry-pick, revert, rebase or patch git has paused (`history::InProgress`), shown in a banner with Continue / Skip / Abort. | Not a long command (fetch, push), which runs to the end or is cancelled. |
| reset (UI: Reset current branch to here) | Moving the checked-out branch to a commit: soft (changes staged), mixed (changes unstaged) or hard (changes discarded, confirmed). | Not discard, which touches files only. |
| drop (a commit) | Removing one commit from the current branch by replaying the ones after it (`Repo::drop_commit`). | Not revert, which adds a commit that undoes it. |
| patch file | A commit saved by `git format-patch` (mailbox form, applied as a commit with `git am`) or a plain diff (applied to the files with `git apply`). | Not the in-memory patch built for hunk staging. |
| hook | A script git runs at a step (pre-commit, commit-msg, pre-push...), listed read-only under HOOKS (`Repo::hooks`). | Not something the app runs itself: the user's git runs it. |
| compare with working directory | The selected commit's files diffed against the working tree (`PatchSource::Compare`). | Not the commit's own changes against its parent. |
| long command | A network command run with `Runner::run_streaming`: progress banner with git's last `--progress` line and Cancel (`runner::Progress`). | Not a background read; the user started it. |
| background fetch | The optional timer fetch (`fetch_interval_minutes`, 0 = off), `Mode::Background`. | Not the toolbar's Fetch, which is a user action. |
| prompt | `Workspace::prompt`: a dialog with text inputs (branch name, tag, URL). | Not a git or credential prompt, which the app never shows itself. |
| interactive rebase (UI: Interactive rebase) | Rewriting the commits after a base from a list (`git::rebase`, `ui::workspace::rebase::RebaseEditor`): each row a `TodoItem` with a `TodoAction` (pick, reword, edit, squash, fixup, drop), reordered by drag or Alt+Up / Alt+Down, run as `git rebase -i` with the app as the sequence editor. | Not "Rebase current branch onto this" (`Repo::rebase_onto`), which replays without a list. |
| todo | The list git's interactive rebase follows, one line per step. The app prepares it in full (`rebase::build`, `render`) and reads it back (`parse_todo`). | Not the editor's rows: a reword or squash adds an `exec ... --amend -F` line after its commit. |
| base (of a rebase) | Where a rebase starts (`rebase::Base`): after a commit, from the first commit (`Root`), or onto another branch (`Onto`). | Not the merge base shown elsewhere. |
| conflict (UI: N files need you) | A path git could not merge on its own (`git::conflict::Unmerged`, stages base / ours / theirs), of a `ConflictKind`; in a text file, one `Hunk` between `<<<<<<<` and `>>>>>>>`. | Not a failed command: the operation is paused, waiting for the user. |
| ours / theirs | The two sides of a conflict as git names them: ours is HEAD (the current branch; during a rebase, the branch being rebased onto), theirs is what comes in (the merged branch, the picked commit; during a rebase, the user's own commit). The panes show the real names. | Not "mine" and "someone else's". |
| conflict editor | The view that replaces the graph for one conflicted file (`ui::workspace::conflicts::ConflictEditor`): ours, theirs, the editable result, per-hunk and whole-file choices. | Not the diff view. |
| resolved (UI: Resolved) | A conflicted path marked done (`git add`, `git rm` or a side taken); while the operation is paused the app lists the ones it resolved (`RepoState::resolved`) with "Put back in conflict…" (`git checkout -m`). | Not committed: Continue makes the commit. |
| marked commits | Graph rows picked with Ctrl+click (toggle) or Shift+click (run) for actions on several commits (`Workspace::marked`): cherry-pick, squash. | Not the selected row, which drives the right panel. |
| pull request (UI: pull request, PR) | A GitHub pull request read through `gh` (`github::PullRequest` in lists, `PrDetail` in the view), listed under PULL REQUESTS and shown in the centre (`PrView`). | Not a branch: a branch may have one, shown as a `#n` badge on its label. |
| checks | The CI results GitHub reports for a commit or pull request, rolled up into one `CheckState` (pass, fail, running, skipped, none), drawn as a glyph and a word. | Not git hooks, which run on this computer. |
| run | One GitHub Actions workflow run (`github::Run`); the toolbar's Checks button lists the newest run of each workflow for the checked-out commit, with View logs and Re-run failed jobs. | Not a check: one run holds several jobs. |
| gh availability | Whether GitHub features can work here (`github::Availability`: not GitHub, gh missing, not signed in, ready). | Not a login the app holds: sign-in belongs to gh. |
| search (UI: Search, Ctrl+F) | Finding commits in the graph's walk by message, author, id, changes or file (`git::search::Query`), shown as tinted graph rows with next / previous (`explore::SearchBar`). | Not a filter: every commit stays in the graph. |
| walk (UI: Filter, Show only / Hide this branch) | What the graph shows (`git::log::Walk` on `RepoState::walk`): only some refs (solo), hidden refs, an author, a date range. | Not search: commits outside the walk are not in the graph at all. |
| file history | The commits on HEAD that touched one file, following renames (`Repo::file_history`, `FileCommit`). | Not path search, which marks matching commits in the graph. |
| blame | Which commit last changed each line of a file (`Repo::blame`, `git::blame::Blame`), honouring `.git-blame-ignore-revs`. | Not the diff of a commit. |
| compare (UI: Compare with…) | Two revisions side by side (`Repo::compare`, `Comparison`): files that differ (`PatchSource::Between`) and the commits only on each side. | Not compare with working directory, which is a commit against the files on disk. |
| checkout file (UI: Checkout file from here) | Putting one file as it is in a revision into the working tree and index (`Repo::checkout_file`), confirmed when it overwrites changes. | Not a checkout of a branch or commit. |
| worktree (UI: WORKTREES) | A folder with its own checkout of the same repository (`git::worktree::Worktree`), listed under WORKTREES; the window can switch to one (`switch_to_worktree`). | Not a clone: worktrees share one object store and branches, and a branch is checked out in one worktree at a time. |
| held elsewhere | A branch checked out in another worktree (`RepoState::held_elsewhere`), marked with a folder icon; checking it out here offers "Switch there". | Not a locked worktree. |
| submodule (UI: SUBMODULES) | Another repository recorded at a commit inside this one (`git::submodule::Submodule`, `SubState`). | Not a worktree. |
| LFS file (UI: LFS badge) | A file stored with Git LFS: git keeps a pointer (`lfs::Pointer`), the work tree the real content. | Not the pointer text, which the app never shows as the file. |
| LFS lock | A server-side lock on an LFS file (`lfs::Lock`), ours or someone else's. | Not a worktree lock (`git worktree lock`), which only stops pruning. |
| bare repository | A repository with no working files (`Repo::bare`); opened with work-tree actions off. | Not an empty repository. |
| repository settings (UI: Repository settings) | The page in place of the graph for one repository's LFS storage, locks, folder views and worktrees (`worktrees::RepoPage`). | Not the app's settings (`Settings`). |
| folder view (UI: "Open folder as its own repo") | One folder, or several, of a repository shown as a repository of its own with its history, made by the `josh` program (`josh::View`); its tab shows Update and Write back. | Not a worktree, and not a sparse checkout: it is a separate filtered clone in the app's data folder. |
| staging copy | A view's `staging.git`: the user's git's bare `--shared` clone of the repository, the only repository josh reads or writes. | Not the user's repository. |
| write back (UI: Write back → branch) | Putting a view's new commits on its branch in the repository: `josh push` into the staging copy, then the user's git fetching the branch as a fast-forward (`Josh::write_back`). | Not a push to a remote. |
| split (UI: "Split folder into a new repo…") | A new repository holding only a folder's history, cloned by the user's git from the view, with no remote (`Josh::split`). | Not a folder view: it does not follow the repository. |
| josh data (UI: Clear josh data) | `refs/josh/` refs in the repository plus the app's views of it; cleared by `josh::clear`. | Not branches or tags, which are never touched. |
| update (UI: Updates page) | A newer release of RustyGit, git, gh or josh found through the user's `gh` (`updates::check` into `updates::Report`); the toolbar's Updates button gains a dot while one waits. | Not a fetch or pull of a repository. |
| GitHub account (per repository) | A github.com login gh is signed in to, in the user's own gh config or an app-managed gh config folder (`github::accounts::Account`); a repository may choose one (`RepoPrefs::gh_account`, `GhAccount`). | Not a git saved login, and never a token. |
| account switcher (UI: `@login ▾` in the top bar, "Switch GitHub account") | The top-bar button and its list (`PaletteKind::Accounts`, `accounts::SwitcherEntry`) that show and change the GitHub account of the current tab's repository. | Not the repository switcher, and it does not change the terminals' account unless terminal follow is on. |
| terminal follow (UI: "Terminals follow the app's GitHub account") | The off-by-default setting `terminals_follow_account`: tab and repository changes run `gh auth switch` in the user's own gh config (`accounts::follow_terminals`). | Not the per-repository choice, which never touches the terminals. |
| gh config folder | The folder gh keeps its settings and account list in, `GH_CONFIG_DIR`; the app's extra ones are `gh-accounts/<n>` under the data folder. | Not where the token lives: gh puts that in the system credential store. |
| saved login (UI: Git sign-in) | Which login the user's credential helper picks for a repository's https remote, set as `credential.<url>.username` in its local config (`git::credentials`). | Not a password: the app never sees one. |
| self-update | Replacing the running RustyGit with a release from the private repository: downloaded by `gh release download`, SHA-256 checked; on Windows the `.msi` is run by `msiexec /i <file> /passive` while the app quits (`updates::SelfUpdate::Installer`), elsewhere swapped in by `updates::swap_binary` (the old file renamed to `<exe>.old`, removed next start), then a restart. | Not an update of git or gh, which run their own updater. |
| tools folder | `<data>/tools`: programs the app installs for the user (josh), found before `PATH` (`josh::tools_dir`). | Not the cache, and not a system install. |
| tab | One repository (or the welcome screen) in a window's tab bar: a `Workspace` inside the window's `ui::shell::Shell`. | Not a window: a window holds several tabs. |
| window | One OS window with its own tabs, selection and layout; listed in `AppState` and the session. | Not a repository: one repository can be in several windows. |
| session | Every window's position, size and tabs, in `session.toml` (`app::session::Session`), reopened at start. | Not the recent list. |
| pinned (UI: Pinned) | A repository kept at the top of the welcome screen and the switcher (`Settings::pinned`). | Not "Pin to left" in the graph (D9). |
| pinned branch (UI: Pin to left / Unpin) | A branch whose first-parent line always keeps the graph's leftmost lane (`RepoState::pinned_branch`, `graph::Layout::pinned`), saved per repository (`Settings::repos`, `RepoPrefs::pinned_branch`). | Not a pinned repository. |
| pull request filter (UI: Assigned to you / Review requested from you / All) | Which open pull requests the left panel lists (`github_state::PrFilter`, `filter_prs`), saved per repository (`RepoPrefs::pr_filter`). A request to one of your teams counts only under All. | Not a walk filter on the graph. |
| repository switcher (UI: Switch repository…) | The palette listing open, pinned and recent repositories (Ctrl+Shift+O, or a click on the repository name). | Not Open…, which picks a folder. |
| command palette | Every command by name with its keys, fuzzy-matched (`ui::keymap::commands`, `app::palette`), Ctrl+Shift+P or Ctrl+P. | Not search, which finds commits. |
| shortcut sheet (UI: Keyboard shortcuts) | Every bound key, from the same table, F1 or Ctrl+/. | Not the palette. |
| hub | `app::hub::Hub`: which tabs show which repository, with one file watcher per repository. | Not the command log. |
| back / forward | The commits selected in a tab, stepped with Alt+Left / Alt+Right (`app::nav::History`). | Not undo / redo, which changes the repository. |
| whole file (UI: Whole file / Changes only) | The diff showing every line of the file rather than the changes with three lines around them. | Not blame. |
| first parent / merges only | Graph modes in the Filter menu: follow only a merge's first parent, or show only merge commits (`Walk`). | Not "show only this branch". |
| browse (UI: Browse files at this commit) | A commit's whole tree listed in place of the graph, each file shown whole (`PatchSource::Blob`). | Not the commit's changed files. |
| theme (UI: Dark / Light / Midnight / Paper) | One of the app's colour sets in `assets/themes/rustygit.json`, chosen by `ThemeChoice`; "Dark" is the theme "RustyGit Dark". | Not the interface font or size. |
| lane colour | The colour a graph lane keeps from its first row to its last (`graph::Row::color`, ten per theme under `lanes`); a freed lane's next branch gets a new one. | Not a branch's label colour in the left panel. |
| rail | The left panel folded to a column of icons, below the narrow width or by Ctrl+B (`ui::layout::Panels::folded`). | Not a hidden panel: its icons still open each section. |
| splitter | The thin bar between two panels or graph columns that resizes them by dragging (`ui::layout::Splitter`); sizes are saved in settings. | Not a tab divider. |
| All files (UI: Changed / All files) | The commit's file panel listing every file in its tree, changed ones marked, instead of only its changes. | Not "Browse files at this commit", which replaces the graph. |
| speed-up (UI: Speeding up history for this repository) | The one automatic write: `git commit-graph write --reachable` for a slow repo (`RepoView::speedup`, setting "Speed up large repositories automatically"). | Not git maintenance, which is never started. |
| Accounts (Settings) | The Settings section: a short list of gh accounts (picture, @login, the repos that use it, Sign out, Use here) and Add account (`ui::workspace::signin`). | Not the top-bar account switcher, which picks an account per repo. |
| sign-in dialog (UI: "Sign in to GitHub") | The dialog that signs gh in, one question per screen (`ui::workspace::signin_dialog`, `github::signin_flow::Screen`): Paste a token (default) or Sign in with the browser, then Done; it sets up git for the repo and checks by itself. | Not a stored token: the app hands it to gh and keeps nothing. |
| token sign-in (retired UI word: "Sign in with a token") | Retired with the phase 15b Accounts card; now the dialog's "Paste a token" way. | |
| permissions summary (UI: "This repo needs: …") | The one line of `signin_flow::summary` for the features the repo uses; "Change…" opens the checklist. | Not what the token actually has. |
| suggested permissions | The minimum fine-grained token permissions for the features ticked (`github::permissions::minimum`). | Not what the token actually has: GitHub does not tell gh that. |
