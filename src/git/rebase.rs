//! Interactive rebase, prepared in full by the app and handed to the user's `git rebase -i`.
//!
//! The todo list is built here (`build`, `render`, pure) and written to a file; git is then run
//! with `GIT_SEQUENCE_EDITOR` set to this app's own binary in helper mode
//! (`git-eze --sequence-editor <prepared todo>`), which copies the prepared todo over the file git
//! hands it. Git runs that value through `sh`, so every path in it is written with forward
//! slashes and single-quoted (`sh_path`): a Windows exe path with spaces stays one word.
//!
//! No editor is ever opened. A reworded commit, and a squash group's joined message, are applied
//! by an `exec git commit --amend -F <message file>` line after the commit (git calls `GIT_EDITOR`
//! once per reword with nothing that says which commit, so it cannot be driven reliably). Squashes
//! are written as `fixup` (which never asks for a message) followed by that `exec`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::repo::Repo;
use super::{GitError, Mode};

/// The helper-mode flag of the app's binary.
pub const SEQUENCE_EDITOR_FLAG: &str = "--sequence-editor";

/// What happens to one commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TodoAction {
    Pick,
    Reword,
    Edit,
    Squash,
    Fixup,
    Drop,
}

impl TodoAction {
    pub const ALL: [TodoAction; 6] = [
        TodoAction::Pick,
        TodoAction::Reword,
        TodoAction::Edit,
        TodoAction::Squash,
        TodoAction::Fixup,
        TodoAction::Drop,
    ];

    /// The word git's todo uses.
    pub fn word(self) -> &'static str {
        match self {
            TodoAction::Pick => "pick",
            TodoAction::Reword => "reword",
            TodoAction::Edit => "edit",
            TodoAction::Squash => "squash",
            TodoAction::Fixup => "fixup",
            TodoAction::Drop => "drop",
        }
    }

    /// Folds into the commit before it.
    pub fn folds(self) -> bool {
        matches!(self, TodoAction::Squash | TodoAction::Fixup)
    }

    fn from_word(w: &str) -> Option<Self> {
        Some(match w {
            "pick" | "p" => TodoAction::Pick,
            "reword" | "r" => TodoAction::Reword,
            "edit" | "e" => TodoAction::Edit,
            "squash" | "s" => TodoAction::Squash,
            "fixup" | "f" => TodoAction::Fixup,
            "drop" | "d" => TodoAction::Drop,
            _ => return None,
        })
    }
}

/// Where the rebase starts: the commits after `Commit(id)` (an ancestor of HEAD), every commit
/// (`--root`), or the current branch's own commits replayed onto another branch (`Onto`), leaving
/// out those the other branch already has (as git's own todo does).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Base {
    Commit(String),
    Root,
    Onto(String),
}

/// A commit in the range being rebased, from `git log`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RebaseCommit {
    pub id: String,
    pub subject: String,
    /// The full message.
    pub message: String,
}

/// One row of the editor: a commit, what to do with it, and a new message when one was typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TodoItem {
    pub commit: RebaseCommit,
    pub action: TodoAction,
    /// For a reword, or for the first commit of a squash group: the message it ends with.
    pub new_message: Option<String>,
}

impl TodoItem {
    pub fn pick(commit: RebaseCommit) -> Self {
        Self {
            commit,
            action: TodoAction::Pick,
            new_message: None,
        }
    }
}

/// A step of the prepared todo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// `pick`, `edit`, `fixup` or `drop` and the commit id.
    Commit(TodoAction, String),
    /// Replace the message of the commit just made (an `exec git commit --amend -F`).
    Amend(String),
}

/// Why a todo cannot be started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TodoError {
    Empty,
    /// A squash or fixup with no kept commit before it.
    FoldsFirst,
    /// Every commit is dropped.
    AllDropped,
    /// A reword or squash group's message is empty.
    EmptyMessage,
}

/// Messages joined the way a squash shows them: each one in order, separated by a blank line.
pub fn join_messages<'a>(messages: impl IntoIterator<Item = &'a str>) -> String {
    messages
        .into_iter()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The message a group (a kept commit and the squashes and fixups after it) ends with, when it
/// changes: the typed one; else, with a squash, the leader's and the squashed messages joined;
/// else none (the leader's message stays).
pub fn group_message(group: &[TodoItem]) -> Option<String> {
    let leader = group.first()?;
    let squash = group.iter().any(|i| i.action == TodoAction::Squash);
    if !squash && leader.action != TodoAction::Reword {
        // A typed message left on a plain pick (its squash since removed) is ignored.
        return None;
    }
    if let Some(m) = &leader.new_message {
        return Some(m.clone());
    }
    if squash {
        return Some(join_messages(
            group
                .iter()
                .filter(|i| i.action != TodoAction::Fixup)
                .map(|i| i.commit.message.as_str()),
        ));
    }
    Some(leader.commit.message.clone())
}

/// The todo steps for `items` (oldest first). Pure.
pub fn build(items: &[TodoItem]) -> Result<Vec<Step>, TodoError> {
    if items.is_empty() {
        return Err(TodoError::Empty);
    }
    if items.iter().all(|i| i.action == TodoAction::Drop) {
        return Err(TodoError::AllDropped);
    }
    let mut steps = Vec::new();
    let mut group: Vec<TodoItem> = Vec::new();
    let flush = |group: &mut Vec<TodoItem>, steps: &mut Vec<Step>| -> Result<(), TodoError> {
        if let Some(m) = group_message(group) {
            if m.trim().is_empty() {
                return Err(TodoError::EmptyMessage);
            }
            steps.push(Step::Amend(m));
        }
        group.clear();
        Ok(())
    };
    for item in items {
        let id = item.commit.id.clone();
        match item.action {
            TodoAction::Drop => steps.push(Step::Commit(TodoAction::Drop, id)),
            a if a.folds() => {
                if group.is_empty() {
                    return Err(TodoError::FoldsFirst);
                }
                steps.push(Step::Commit(TodoAction::Fixup, id));
                group.push(item.clone());
            }
            a => {
                flush(&mut group, &mut steps)?;
                let word = if a == TodoAction::Edit {
                    TodoAction::Edit
                } else {
                    TodoAction::Pick
                };
                steps.push(Step::Commit(word, id));
                group.push(item.clone());
            }
        }
    }
    flush(&mut group, &mut steps)?;
    Ok(steps)
}

/// A path for a `sh` command line: forward slashes, single-quoted (a `'` inside is closed,
/// escaped and reopened). Git runs `GIT_SEQUENCE_EDITOR` and `exec` lines through `sh`.
pub fn sh_path(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The todo text: `Amend` step `k` reads its message from `message_files[k]`. Pure.
pub fn render(steps: &[Step], message_files: &[PathBuf]) -> String {
    let mut out = String::new();
    let mut k = 0;
    for step in steps {
        match step {
            Step::Commit(a, id) => out.push_str(&format!("{} {id}\n", a.word())),
            Step::Amend(_) => {
                let file = &message_files[k];
                k += 1;
                out.push_str(&format!(
                    "exec git commit --amend --allow-empty --no-verify -q -F {}\n",
                    sh_path(file)
                ));
            }
        }
    }
    out
}

/// A line of a todo file, read back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TodoLine {
    Commit(TodoAction, String),
    Exec(String),
}

/// Reads a todo file (git's own or ours): commands with their commit id, and `exec` lines;
/// comments and blank lines are skipped. Pure.
pub fn parse_todo(text: &str) -> Result<Vec<TodoLine>, GitError> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        if word == "exec" || word == "x" {
            out.push(TodoLine::Exec(rest.to_string()));
            continue;
        }
        let action = TodoAction::from_word(word).ok_or_else(|| GitError::Parse {
            what: "rebase todo",
            detail: line.chars().take(200).collect(),
        })?;
        let id = rest.split_whitespace().next().unwrap_or_default();
        if id.is_empty() {
            return Err(GitError::Parse {
                what: "rebase todo",
                detail: line.chars().take(200).collect(),
            });
        }
        out.push(TodoLine::Commit(action, id.to_string()));
    }
    Ok(out)
}

/// Parses `git log -z --format=%H%x1f%P%x1f%s%x1f%B`: id, parents, subject, message. Returns the
/// commits that are not merges, and how many merges (more than one parent) were left out: the
/// same commits git's own flattening rebase picks. Pure.
pub fn parse_rebase_log(bytes: &[u8]) -> Result<(Vec<RebaseCommit>, usize), GitError> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    let mut merges = 0;
    for rec in text.split('\0') {
        let rec = rec.trim_start_matches('\n');
        if rec.is_empty() {
            continue;
        }
        let mut f = rec.splitn(4, '\x1f');
        let (Some(id), Some(parents), Some(subject), Some(message)) =
            (f.next(), f.next(), f.next(), f.next())
        else {
            return Err(GitError::Parse {
                what: "rebase log",
                detail: rec.chars().take(200).collect(),
            });
        };
        if parents.split_whitespace().count() > 1 {
            merges += 1;
            continue;
        }
        out.push(RebaseCommit {
            id: id.to_string(),
            subject: subject.to_string(),
            message: message.trim_end().to_string(),
        });
    }
    Ok((out, merges))
}

/// Why the commits after a base cannot be rebased here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeProblem {
    /// The base is not part of the current branch.
    NotOnBranch,
    /// Nothing after the base.
    Nothing,
}

/// The commits a rebase would rewrite, oldest first, and whether any of them is on a remote.
#[derive(Clone, Debug)]
pub struct RebaseRange {
    /// The commits to rewrite, merges left out (a flattening rebase picks exactly these).
    pub commits: Vec<RebaseCommit>,
    /// How many merge commits are in the range: the user chooses to keep them
    /// ([`Repo::rebase_keeping_merges`]) or flatten them (the list above).
    pub merges: usize,
    pub pushed: bool,
}

/// The helper mode of the app's binary: `git-eze --sequence-editor <prepared> <git's todo>`.
/// Copies the prepared todo over git's and returns the exit code; `None` when `args` is not a
/// helper call (the app starts normally).
pub fn helper_main(args: &[std::ffi::OsString]) -> Option<i32> {
    if args.get(1).and_then(|a| a.to_str()) != Some(SEQUENCE_EDITOR_FLAG) {
        return None;
    }
    let (Some(prepared), Some(target)) = (args.get(2), args.get(3)) else {
        eprintln!("usage: git-eze --sequence-editor <prepared todo> <todo>");
        return Some(2);
    };
    Some(match std::fs::copy(prepared, target) {
        Ok(_) => 0,
        Err(e) => {
            eprintln!("git-eze: could not write the rebase todo: {e}");
            1
        }
    })
}

/// A folder in the OS temp dir for one rebase's todo and message files. It is kept while the
/// rebase is paused (the `exec` lines still read from it) and removed once the rebase ends.
fn work_dir() -> std::io::Result<PathBuf> {
    static N: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "git-eze-rebase-{}-{}-{nanos}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn io(e: std::io::Error) -> GitError {
    GitError::Other(e.to_string())
}

impl Repo {
    /// The commits after `base` on the current branch, oldest first, with merges counted apart;
    /// refused in plain terms when the base is not on the branch or there is nothing to rebase.
    pub async fn rebase_range(
        &self,
        base: &Base,
    ) -> Result<Result<RebaseRange, RangeProblem>, GitError> {
        let range = match base {
            Base::Commit(id) => {
                match self
                    .git
                    .run_async(
                        ["merge-base", "--is-ancestor", id, "HEAD"],
                        Mode::Background,
                    )
                    .await
                {
                    Ok(_) => {}
                    Err(GitError::Failed { code: Some(1), .. }) => {
                        return Ok(Err(RangeProblem::NotOnBranch));
                    }
                    Err(e) => return Err(e),
                }
                format!("{id}..HEAD")
            }
            Base::Root => "HEAD".to_string(),
            Base::Onto(branch) => format!("{branch}...HEAD"),
        };
        let mut args = vec!["log", "-z", "--reverse", "--format=%H%x1f%P%x1f%s%x1f%B"];
        if matches!(base, Base::Onto(_)) {
            args.extend(["--cherry-pick", "--right-only"]);
        }
        args.extend([range.as_str(), "--"]);
        let out = self.git.run_async(args, Mode::Background).await?;
        let (commits, merges) = parse_rebase_log(&out)?;
        let Some(oldest) = commits.first() else {
            return Ok(Err(RangeProblem::Nothing));
        };
        let pushed = self.is_pushed(&oldest.id).await.unwrap_or(false);
        Ok(Ok(RebaseRange {
            commits,
            merges,
            pushed,
        }))
    }

    /// Runs `git rebase -i` over `base` with the todo prepared from `items` (oldest first),
    /// `editor_exe` being this app's binary (the sequence editor). `autostash` sets uncommitted
    /// work aside and puts it back. Stops on `edit` and on conflicts leave the rebase in progress
    /// for the banner's Continue / Skip / Abort.
    pub async fn interactive_rebase(
        &self,
        base: &Base,
        items: &[TodoItem],
        editor_exe: &Path,
        autostash: bool,
    ) -> Result<(), GitError> {
        let steps = build(items).map_err(|e| GitError::Other(format!("{e:?}")))?;
        // The branch must still be what the editor showed.
        let current = match self.rebase_range(base).await? {
            Ok(r) => r.commits,
            Err(_) => Vec::new(),
        };
        let mut want: Vec<&str> = items.iter().map(|i| i.commit.id.as_str()).collect();
        let mut have: Vec<&str> = current.iter().map(|c| c.id.as_str()).collect();
        want.sort_unstable();
        have.sort_unstable();
        if want != have {
            return Err(GitError::Other(
                "The branch changed since the list was made. Close the list and open it again."
                    .into(),
            ));
        }
        let dir = work_dir().map_err(io)?;
        let mut files = Vec::new();
        for (k, step) in steps.iter().enumerate() {
            if let Step::Amend(m) = step {
                let f = dir.join(format!("message-{k}.txt"));
                std::fs::write(&f, m).map_err(io)?;
                files.push(f);
            }
        }
        let text = render(&steps, &files);
        // Read back: the todo names every commit of the list once, in its order.
        let named: Vec<String> = parse_todo(&text)?
            .into_iter()
            .filter_map(|l| match l {
                TodoLine::Commit(_, id) => Some(id),
                TodoLine::Exec(_) => None,
            })
            .collect();
        let listed: Vec<String> = items.iter().map(|i| i.commit.id.clone()).collect();
        if named != listed {
            return Err(GitError::Other(
                "the prepared rebase list did not read back".into(),
            ));
        }
        let todo = dir.join("todo.txt");
        std::fs::write(&todo, text).map_err(io)?;
        let mut runner = self.git.clone();
        runner.env.push((
            "GIT_SEQUENCE_EDITOR".into(),
            format!(
                "{} {SEQUENCE_EDITOR_FLAG} {}",
                sh_path(editor_exe),
                sh_path(&todo)
            )
            .into(),
        ));
        self.backup_head("rebase").await?;
        let mut args = vec!["rebase", "-i"];
        if autostash {
            args.push("--autostash");
        }
        let base_arg;
        match base {
            Base::Commit(id) | Base::Onto(id) => {
                base_arg = id.clone();
                args.push(&base_arg);
            }
            Base::Root => args.push("--root"),
        }
        let result = runner.run_async(args, Mode::User).await.map(|_| ());
        if !matches!(self.in_progress().await, Ok(Some(_))) {
            let _ = std::fs::remove_dir_all(&dir);
        }
        result
    }

    /// Rebases over `base` keeping merge commits (`git rebase --rebase-merges`), with no list
    /// to edit: the choice when the range has merges and the user keeps them. Conflicts stop it
    /// for the banner's Continue / Skip / Abort, as any rebase.
    pub async fn rebase_keeping_merges(
        &self,
        base: &Base,
        autostash: bool,
    ) -> Result<(), GitError> {
        self.backup_head("rebase").await?;
        let mut args = vec!["rebase".to_string(), "--rebase-merges".to_string()];
        if autostash {
            args.push("--autostash".into());
        }
        args.push(match base {
            Base::Commit(id) | Base::Onto(id) => id.clone(),
            Base::Root => "--root".into(),
        });
        self.git.run_async(args, Mode::User).await.map(|_| ())
    }
}

/// The plan for common single-purpose rewrites, built on the same machinery.
pub mod shortcuts {
    use super::*;

    /// All commits picked, with `id` reworded to `message`.
    pub fn reword(commits: &[RebaseCommit], id: &str, message: &str) -> Vec<TodoItem> {
        commits
            .iter()
            .cloned()
            .map(|c| {
                let hit = c.id == id;
                TodoItem {
                    action: if hit {
                        TodoAction::Reword
                    } else {
                        TodoAction::Pick
                    },
                    new_message: hit.then(|| message.to_string()),
                    commit: c,
                }
            })
            .collect()
    }

    /// All commits picked, with `id` moved one place newer (`newer = true`) or older. `None` when
    /// it is already at that end.
    pub fn move_one(commits: &[RebaseCommit], id: &str, newer: bool) -> Option<Vec<TodoItem>> {
        let i = commits.iter().position(|c| c.id == id)?;
        let j = if newer { i + 1 } else { i.checked_sub(1)? };
        if j >= commits.len() {
            return None;
        }
        let mut items: Vec<TodoItem> = commits.iter().cloned().map(TodoItem::pick).collect();
        items.swap(i, j);
        Some(items)
    }

    /// The commits in `ids` (which must sit next to each other) squashed into the oldest of
    /// them, with `message`. `None` when they are not next to each other or fewer than two.
    pub fn squash(
        commits: &[RebaseCommit],
        ids: &[String],
        message: &str,
    ) -> Option<Vec<TodoItem>> {
        let mut pos: Vec<usize> = ids
            .iter()
            .map(|id| commits.iter().position(|c| &c.id == id))
            .collect::<Option<_>>()?;
        pos.sort_unstable();
        pos.dedup();
        if pos.len() < 2 || pos.windows(2).any(|w| w[1] != w[0] + 1) {
            return None;
        }
        let mut items: Vec<TodoItem> = commits.iter().cloned().map(TodoItem::pick).collect();
        items[pos[0]].new_message = Some(message.to_string());
        for &p in &pos[1..] {
            items[p].action = TodoAction::Squash;
        }
        Some(items)
    }

    /// The default message of a squash: the messages oldest first, joined.
    pub fn squash_message(commits: &[RebaseCommit], ids: &[String]) -> String {
        join_messages(
            commits
                .iter()
                .filter(|c| ids.contains(&c.id))
                .map(|c| c.message.as_str()),
        )
    }
}

#[cfg(test)]
mod tests;
