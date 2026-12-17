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
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::history::InProgress;
    use crate::git::repo::testutil::{git, init, user_repo};

    fn rc(id: &str, msg: &str) -> RebaseCommit {
        RebaseCommit {
            id: id.into(),
            subject: msg.lines().next().unwrap_or_default().into(),
            message: msg.into(),
        }
    }

    fn item(id: &str, msg: &str, action: TodoAction) -> TodoItem {
        TodoItem {
            commit: rc(id, msg),
            action,
            new_message: None,
        }
    }

    #[test]
    fn builds_and_renders_a_todo_that_reads_back() {
        let mut items = vec![
            item("a1", "one", TodoAction::Pick),
            item("b2", "two", TodoAction::Reword),
            item("c3", "three", TodoAction::Squash),
            item("d4", "four", TodoAction::Fixup),
            item("e5", "five", TodoAction::Edit),
            item("f6", "six", TodoAction::Drop),
        ];
        items[1].new_message = Some("two, better".into());
        let steps = build(&items).unwrap();
        assert_eq!(
            steps,
            vec![
                Step::Commit(TodoAction::Pick, "a1".into()),
                Step::Commit(TodoAction::Pick, "b2".into()),
                Step::Commit(TodoAction::Fixup, "c3".into()),
                Step::Commit(TodoAction::Fixup, "d4".into()),
                Step::Amend("two, better".into()),
                Step::Commit(TodoAction::Edit, "e5".into()),
                Step::Commit(TodoAction::Drop, "f6".into()),
            ]
        );
        let files = vec![PathBuf::from(r"C:\Temp dir\it's\m-0.txt")];
        let text = render(&steps, &files);
        let back = parse_todo(&text).unwrap();
        assert_eq!(
            back,
            vec![
                TodoLine::Commit(TodoAction::Pick, "a1".into()),
                TodoLine::Commit(TodoAction::Pick, "b2".into()),
                TodoLine::Commit(TodoAction::Fixup, "c3".into()),
                TodoLine::Commit(TodoAction::Fixup, "d4".into()),
                TodoLine::Exec(
                    r"git commit --amend --allow-empty --no-verify -q -F 'C:/Temp dir/it'\''s/m-0.txt'"
                        .into()
                ),
                TodoLine::Commit(TodoAction::Edit, "e5".into()),
                TodoLine::Commit(TodoAction::Drop, "f6".into()),
            ]
        );
    }

    #[test]
    fn reads_gits_own_todo() {
        let text = "pick 0123abc one\n# comment\n\ns 4567def two\nx make test\n";
        assert_eq!(
            parse_todo(text).unwrap(),
            vec![
                TodoLine::Commit(TodoAction::Pick, "0123abc".into()),
                TodoLine::Commit(TodoAction::Squash, "4567def".into()),
                TodoLine::Exec("make test".into()),
            ]
        );
        assert!(parse_todo("frobnicate 123").is_err());
        assert!(parse_todo("pick").is_err());
    }

    #[test]
    fn squash_messages_join_and_refusals() {
        let group = vec![
            item("a", "one\n\nbody", TodoAction::Pick),
            item("b", "fix typo", TodoAction::Fixup),
            item("c", "two", TodoAction::Squash),
        ];
        assert_eq!(group_message(&group).unwrap(), "one\n\nbody\n\ntwo");
        assert_eq!(
            group_message(&[item("a", "one", TodoAction::Pick)]),
            None,
            "a plain pick keeps its message"
        );
        let mut stale = item("a", "one", TodoAction::Pick);
        stale.new_message = Some("typed for a squash since removed".into());
        assert_eq!(group_message(&[stale.clone()]), None);
        let typed = vec![stale, item("b", "two", TodoAction::Squash)];
        assert_eq!(
            group_message(&typed).unwrap(),
            "typed for a squash since removed",
            "a typed squash message wins over the joined one"
        );
        assert_eq!(
            build(&[item("a", "x", TodoAction::Squash)]),
            Err(TodoError::FoldsFirst)
        );
        assert_eq!(
            build(&[
                item("a", "x", TodoAction::Drop),
                item("b", "y", TodoAction::Fixup)
            ]),
            Err(TodoError::FoldsFirst)
        );
        assert_eq!(
            build(&[item("a", "x", TodoAction::Drop)]),
            Err(TodoError::AllDropped)
        );
        assert_eq!(build(&[]), Err(TodoError::Empty));
        let mut r = item("a", "x", TodoAction::Reword);
        r.new_message = Some("  ".into());
        assert_eq!(build(&[r]), Err(TodoError::EmptyMessage));
    }

    #[test]
    fn shortcuts_plan_the_common_rewrites() {
        let cs = vec![rc("a", "one"), rc("b", "two"), rc("c", "three")];
        let ids = |items: Vec<TodoItem>| -> Vec<String> {
            items.into_iter().map(|i| i.commit.id).collect()
        };
        assert_eq!(
            ids(shortcuts::move_one(&cs, "a", true).unwrap()),
            ["b", "a", "c"]
        );
        assert_eq!(
            ids(shortcuts::move_one(&cs, "c", false).unwrap()),
            ["a", "c", "b"]
        );
        assert!(shortcuts::move_one(&cs, "c", true).is_none());
        assert!(shortcuts::move_one(&cs, "a", false).is_none());
        let sq = shortcuts::squash(&cs, &["c".into(), "b".into()], "joined").unwrap();
        assert_eq!(sq[1].new_message.as_deref(), Some("joined"));
        assert_eq!(sq[2].action, TodoAction::Squash);
        assert!(shortcuts::squash(&cs, &["a".into(), "c".into()], "x").is_none());
        assert_eq!(
            shortcuts::squash_message(&cs, &["c".into(), "b".into()]),
            "two\n\nthree"
        );
        let rw = shortcuts::reword(&cs, "b", "new");
        assert_eq!(rw[1].action, TodoAction::Reword);
        assert_eq!(rw[0].action, TodoAction::Pick);
    }

    #[test]
    fn parses_the_rebase_log() {
        let raw = b"aaa\x1fppp\x1fone\x1fone\n\nbody\n\0\nbbb\x1fp1 p2\x1fmerge\x1fmerge\n\0";
        let (cs, merges) = parse_rebase_log(raw).unwrap();
        assert_eq!(cs.len(), 1, "the merge is left out of the list");
        assert_eq!(cs[0].message, "one\n\nbody");
        assert_eq!(merges, 1);
        assert!(parse_rebase_log(b"garbage\0").is_err());
    }

    #[test]
    fn helper_copies_the_prepared_todo() {
        let tmp = tempfile::tempdir().unwrap();
        let (src, dst) = (tmp.path().join("a"), tmp.path().join("b"));
        std::fs::write(&src, "pick x\n").unwrap();
        std::fs::write(&dst, "git's\n").unwrap();
        let args: Vec<std::ffi::OsString> = vec![
            "git-eze".into(),
            SEQUENCE_EDITOR_FLAG.into(),
            src.into(),
            dst.clone().into(),
        ];
        assert_eq!(helper_main(&args), Some(0));
        assert_eq!(std::fs::read_to_string(dst).unwrap(), "pick x\n");
        assert_eq!(helper_main(&["git-eze".into(), "C:/repo".into()]), None);
    }

    // In temp repos, driving the real binary as the sequence editor

    /// The app's binary, built by `cargo test` (the integration test in `tests/` needs it), copied
    /// into a folder whose name has spaces and a quote so the quoting is exercised.
    fn editor_exe(tmp: &Path) -> PathBuf {
        // Cargo names the binary for unit tests too; fall back to searching up from the test
        // binary for `debug/git-eze(.exe)` on older Cargo.
        let name = format!("git-eze{}", std::env::consts::EXE_SUFFIX);
        let built = option_env!("CARGO_BIN_EXE_git-eze")
            .map(PathBuf::from)
            .or_else(|| {
                let me = std::env::current_exe().unwrap();
                me.ancestors()
                    .map(|a| a.join(&name))
                    .find(|p| p.is_file() && *p != me)
            })
            .expect("the git-eze binary: run the whole `cargo test`, which builds it");
        assert!(built.exists(), "{} is missing", built.display());
        let dir = tmp.join("app folder's copy");
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(format!("rusty git{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(&built, &exe).unwrap();
        exe
    }

    /// A repo in a folder with spaces, with three commits on top of a base, and an editor that
    /// fails: any editor git opened would stop the rebase.
    fn setup() -> (tempfile::TempDir, PathBuf, Repo, PathBuf, Vec<String>) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("my repo");
        std::fs::create_dir_all(&dir).unwrap();
        init(&dir);
        let mut ids = Vec::new();
        for (f, t, m) in [
            ("base.txt", "base\n", "base"),
            ("a.txt", "a\n", "add a"),
            ("b.txt", "b\n", "add b"),
            ("c.txt", "c\n", "add c"),
        ] {
            std::fs::write(dir.join(f), t).unwrap();
            git(&dir, &["add", "--", f]);
            git(&dir, &["commit", "-q", "-m", m]);
            ids.push(git(&dir, &["rev-parse", "HEAD"]).trim().to_string());
        }
        let mut repo = user_repo(&dir);
        repo.git.env.push(("GIT_EDITOR".into(), "false".into()));
        let exe = editor_exe(tmp.path());
        (tmp, dir, repo, exe, ids)
    }

    #[test]
    fn keeping_merges_rebuilds_the_merge_on_the_new_base() {
        let (_tmp, dir, repo, _exe, ids) = setup();
        // topic: from "add a", a side branch merged back in, then rebased onto main's new commit.
        git(&dir, &["switch", "-q", "-c", "topic", &ids[1]]);
        git(&dir, &["switch", "-q", "-c", "side"]);
        std::fs::write(dir.join("s.txt"), "s\n").unwrap();
        git(&dir, &["add", "--", "s.txt"]);
        git(&dir, &["commit", "-q", "-m", "side work"]);
        git(&dir, &["switch", "-q", "topic"]);
        std::fs::write(dir.join("t.txt"), "t\n").unwrap();
        git(&dir, &["add", "--", "t.txt"]);
        git(&dir, &["commit", "-q", "-m", "topic work"]);
        git(&dir, &["merge", "-q", "--no-ff", "--no-edit", "side"]);
        let range = repo
            .rebase_range(&Base::Onto("main".into()))
            .wait()
            .unwrap()
            .unwrap();
        assert_eq!(range.merges, 1);
        repo.rebase_keeping_merges(&Base::Onto("main".into()), false)
            .wait()
            .unwrap();
        let merges = git(&dir, &["rev-list", "--merges", "main..HEAD"]);
        assert_eq!(merges.lines().count(), 1, "the merge is still there");
        assert_eq!(
            git(&dir, &["merge-base", "--is-ancestor", &ids[3], "HEAD"]),
            "",
            "now on top of main"
        );
    }

    fn subjects(dir: &Path) -> Vec<String> {
        git(dir, &["log", "--format=%s"])
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn range(repo: &Repo, base: &str) -> Vec<RebaseCommit> {
        repo.rebase_range(&Base::Commit(base.into()))
            .wait()
            .unwrap()
            .unwrap()
            .commits
    }

    #[test]
    fn reorders_rewords_squashes_and_drops_without_an_editor() {
        let (_tmp, dir, repo, exe, ids) = setup();
        let cs = range(&repo, &ids[0]);
        assert_eq!(cs.len(), 3);
        // Newest first in the log: c, b, a. New order: c, a; b squashed into a; reword c.
        let items = vec![
            TodoItem {
                action: TodoAction::Reword,
                new_message: Some("C, reworded\n\nwith a body".into()),
                commit: cs[2].clone(),
            },
            TodoItem::pick(cs[0].clone()),
            TodoItem {
                action: TodoAction::Squash,
                new_message: None,
                commit: cs[1].clone(),
            },
        ];
        repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, false)
            .wait()
            .unwrap();
        assert_eq!(repo.in_progress().wait().unwrap(), None);
        assert_eq!(subjects(&dir), ["add a", "C, reworded", "base"]);
        assert_eq!(
            git(&dir, &["log", "-1", "--format=%B"]).trim(),
            "add a\n\nadd b"
        );
        assert_eq!(
            git(&dir, &["log", "-1", "--format=%B", "HEAD~1"]).trim(),
            "C, reworded\n\nwith a body"
        );
        // Drop and fixup.
        let cs = range(&repo, &ids[0]);
        let items = vec![
            TodoItem::pick(cs[0].clone()),
            TodoItem {
                action: TodoAction::Fixup,
                new_message: None,
                commit: cs[1].clone(),
            },
        ];
        repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, false)
            .wait()
            .unwrap();
        assert_eq!(subjects(&dir), ["C, reworded", "base"]);
        assert!(dir.join("a.txt").exists() && dir.join("b.txt").exists());
        let cs = range(&repo, &ids[0]);
        let mut items: Vec<TodoItem> = cs.into_iter().map(TodoItem::pick).collect();
        items[0].action = TodoAction::Drop;
        assert!(
            repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, false)
                .wait()
                .is_err(),
            "dropping everything is refused"
        );
    }

    #[test]
    fn rewords_an_older_commit_and_moves_one_and_undo_takes_it_back() {
        let (_tmp, dir, repo, exe, ids) = setup();
        let before = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
        let cs = range(&repo, &ids[0]);
        let items = shortcuts::reword(&cs, &ids[1], "add a (better)");
        repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, false)
            .wait()
            .unwrap();
        assert_eq!(subjects(&dir), ["add c", "add b", "add a (better)", "base"]);
        // The whole rebase is one undo.
        let plan = crate::git::reflog::plan(&repo.reflog().wait().unwrap()).unwrap();
        repo.run_undo(&plan.action, "undo").wait().unwrap();
        assert_eq!(git(&dir, &["rev-parse", "HEAD"]).trim(), before);

        let cs = range(&repo, &ids[0]);
        let items = shortcuts::move_one(&cs, &ids[3], false).unwrap();
        repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, false)
            .wait()
            .unwrap();
        assert_eq!(subjects(&dir), ["add b", "add c", "add a", "base"]);
    }

    #[test]
    fn rewords_the_root_and_squashes_a_range() {
        let (_tmp, dir, repo, exe, ids) = setup();
        let all = repo.rebase_range(&Base::Root).wait().unwrap().unwrap();
        assert_eq!(all.commits.len(), 4);
        assert!(!all.pushed);
        let sel = vec![ids[1].clone(), ids[2].clone()];
        let msg = shortcuts::squash_message(&all.commits, &sel);
        let items = shortcuts::squash(&all.commits, &sel, &msg).unwrap();
        let items: Vec<TodoItem> = items
            .into_iter()
            .map(|mut i| {
                if i.commit.id == ids[0] {
                    i.action = TodoAction::Reword;
                    i.new_message = Some("the root".into());
                }
                i
            })
            .collect();
        repo.interactive_rebase(&Base::Root, &items, &exe, false)
            .wait()
            .unwrap();
        assert_eq!(subjects(&dir), ["add c", "add a", "the root"]);
        assert_eq!(
            git(&dir, &["log", "-1", "--format=%B", "HEAD~1"]).trim(),
            "add a\n\nadd b"
        );
    }

    #[test]
    fn edit_stops_and_a_conflict_continues_or_aborts() {
        let (_tmp, dir, repo, exe, ids) = setup();
        // Edit stops on the commit, then continue finishes.
        let cs = range(&repo, &ids[0]);
        let mut items: Vec<TodoItem> = cs.into_iter().map(TodoItem::pick).collect();
        items[1].action = TodoAction::Edit;
        repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, false)
            .wait()
            .unwrap();
        assert_eq!(repo.in_progress().wait().unwrap(), Some(InProgress::Rebase));
        let at = repo.state_paths().wait().unwrap().rebase.unwrap();
        assert_eq!(
            (at.step, at.total),
            (2, 3),
            "stopped on the second of three: {at:?}"
        );
        assert_eq!(at.subject.as_deref(), Some("add b"));
        assert!(at.branch.is_some());
        repo.continue_op(InProgress::Rebase).wait().unwrap();
        assert_eq!(repo.state_paths().wait().unwrap().rebase, None);
        assert_eq!(repo.in_progress().wait().unwrap(), None);
        assert_eq!(subjects(&dir), ["add c", "add b", "add a", "base"]);

        // Two commits editing the same line, swapped: a conflict.
        std::fs::write(dir.join("a.txt"), "a2\n").unwrap();
        git(&dir, &["commit", "-q", "-am", "a2"]);
        std::fs::write(dir.join("a.txt"), "a3\n").unwrap();
        git(&dir, &["commit", "-q", "-am", "a3"]);
        let before = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
        let base = ids[3].clone();
        let cs = range(&repo, &base);
        let swapped = shortcuts::move_one(&cs, &cs[0].id, true).unwrap();
        assert!(
            repo.interactive_rebase(&Base::Commit(base.clone()), &swapped, &exe, false)
                .wait()
                .is_err()
        );
        assert_eq!(repo.in_progress().wait().unwrap(), Some(InProgress::Rebase));
        repo.abort_op(InProgress::Rebase).wait().unwrap();
        assert_eq!(git(&dir, &["rev-parse", "HEAD"]).trim(), before);

        // Again, resolved and continued (the continue keeps git's message, no editor).
        assert!(
            repo.interactive_rebase(&Base::Commit(base), &swapped, &exe, false)
                .wait()
                .is_err()
        );
        let mut round = 0;
        while repo.in_progress().wait().unwrap().is_some() && round < 4 {
            round += 1;
            std::fs::write(dir.join("a.txt"), format!("resolved {round}\n")).unwrap();
            git(&dir, &["add", "--", "a.txt"]);
            let _ = repo.continue_op(InProgress::Rebase).wait();
        }
        assert_eq!(repo.in_progress().wait().unwrap(), None);
        assert_eq!(subjects(&dir)[..2], ["a2", "a3"]);
        assert_eq!(subjects(&dir)[..2], ["a2", "a3"]);
    }

    #[test]
    fn refuses_merges_and_bases_off_the_branch_and_autostashes() {
        let (_tmp, dir, repo, exe, ids) = setup();
        git(&dir, &["switch", "-q", "-c", "side", &ids[1]]);
        std::fs::write(dir.join("s.txt"), "s\n").unwrap();
        git(&dir, &["add", "--", "s.txt"]);
        git(&dir, &["commit", "-q", "-m", "side"]);
        let side = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
        git(&dir, &["switch", "-q", "main"]);
        assert_eq!(
            repo.rebase_range(&Base::Commit(side.clone()))
                .wait()
                .unwrap()
                .unwrap_err(),
            RangeProblem::NotOnBranch
        );
        // Onto another branch: only this branch's own commits, replayed on the other.
        git(&dir, &["switch", "-q", "side"]);
        let onto = repo
            .rebase_range(&Base::Onto("main".into()))
            .wait()
            .unwrap()
            .unwrap();
        assert_eq!(onto.commits.len(), 1);
        let items: Vec<TodoItem> = onto.commits.into_iter().map(TodoItem::pick).collect();
        repo.interactive_rebase(&Base::Onto("main".into()), &items, &exe, false)
            .wait()
            .unwrap();
        assert_eq!(subjects(&dir)[..2], ["side", "add c"]);
        git(&dir, &["switch", "-q", "main"]);

        git(&dir, &["merge", "-q", "--no-ff", "--no-edit", "side"]);
        let over = repo
            .rebase_range(&Base::Commit(ids[0].clone()))
            .wait()
            .unwrap()
            .unwrap();
        assert_eq!(over.merges, 1, "the merge is counted, not listed");
        assert!(over.commits.iter().all(|c| !c.subject.starts_with("Merge")));
        let head = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
        assert_eq!(
            repo.rebase_range(&Base::Commit(head))
                .wait()
                .unwrap()
                .unwrap_err(),
            RangeProblem::Nothing
        );

        // Uncommitted work is set aside and put back.
        git(&dir, &["reset", "-q", "--hard", &ids[3]]);
        std::fs::write(dir.join("a.txt"), "dirty\n").unwrap();
        let cs = range(&repo, &ids[0]);
        let items = shortcuts::reword(&cs, &ids[2], "b!");
        repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, true)
            .wait()
            .unwrap();
        assert_eq!(subjects(&dir)[1], "b!");
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt")).unwrap(),
            "dirty\n"
        );
    }
}
