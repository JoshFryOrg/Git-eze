//! The argument parser's tree (clap, derive). Every leaf here has a row in `table::COMMANDS`
//! with the same `group.verb` id; a test walks both.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Parser, Debug)]
#[command(
    name = "git-eze-cli",
    about = "Git-eze's command line: its settings, repositories and git actions",
    disable_help_subcommand = true,
    disable_version_flag = true
)]
pub struct Cli {
    /// Print one JSON object (schema git-eze.cli/1) on stdout and nothing else.
    #[arg(long, global = true)]
    pub json: bool,
    /// The repository to work on (else GIT_EZE_REPO, else the current folder).
    #[arg(long, global = true, value_name = "PATH")]
    pub repo: Option<PathBuf>,
    /// Print each git, gh or josh command line to stderr as it runs.
    #[arg(long, global = true)]
    pub log: bool,
    /// Run a destructive command (without it, the command says what would be lost and stops).
    #[arg(long, global = true)]
    pub yes: bool,
    /// Say what would happen, and change nothing.
    #[arg(long, global = true)]
    pub dry_run: bool,
    /// Let git ask for a password in this terminal (off by default, so an agent never hangs on a
    /// prompt; a credential helper still works).
    #[arg(long, global = true)]
    pub interactive_auth: bool,
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Subcommand, Debug)]
pub enum Cmd {
    /// Versions of Git-eze, its CLI schema, and the git, gh and josh found.
    Version,
    /// Every command, or one group's.
    Help {
        /// A group, such as settings or repo.
        group: Option<String>,
    },
    /// Every command with its arguments, output and safety, plus the exit codes.
    Schema {
        /// Only this command (its id, such as settings.set).
        #[arg(long)]
        command: Option<String>,
    },
    /// The app's settings, or with --repo one repository's.
    #[command(subcommand)]
    Settings(SettingsCmd),
    /// The theme.
    #[command(subcommand)]
    Theme(ThemeCmd),
    /// Recent and pinned repositories.
    #[command(subcommand)]
    Repo(RepoCmd),
    /// The branch and the changed files.
    Status,
    /// Commits, newest first.
    Log(LogArgs),
    /// A file's or every file's changes as a patch.
    Diff(DiffArgs),
    /// Stages files (or --all).
    Stage(PathsArgs),
    /// Unstages files (or --all).
    Unstage(PathsArgs),
    /// Throws away files' changes (needs --yes). An untracked file is deleted.
    Discard(DiscardArgs),
    /// Commits what is staged.
    Commit(CommitArgs),
    /// Branches.
    #[command(subcommand)]
    Branch(BranchCmd),
    /// Switches to a branch (a remote branch makes a local one tracking it), or a commit with
    /// --detach.
    Checkout(CheckoutArgs),
    /// Tags.
    #[command(subcommand)]
    Tag(TagCmd),
    /// Remotes.
    #[command(subcommand)]
    Remote(RemoteCmd),
    /// Stashes.
    #[command(subcommand)]
    Stash(StashCmd),
    /// Takes back the last action on HEAD (commit, amend, merge, reset, checkout...), never past
    /// a push.
    Undo,
    /// Does again what the last undo took back.
    Redo,
    /// Fetches every remote and prunes deleted remote branches.
    Fetch,
    /// Pulls the current branch's upstream.
    Pull(PullArgs),
    /// Pushes the current branch (setting an upstream on the default remote when it has none).
    Push(PushArgs),
    /// Merges a branch or commit into the current branch.
    Merge { rev: String },
    /// Replays the current branch's own commits on top of REV.
    Rebase { rev: String },
    /// Copies commits onto the current branch, oldest first.
    CherryPick {
        #[arg(required = true)]
        revs: Vec<String>,
    },
    /// Makes a commit that undoes REV.
    Revert { rev: String },
    /// Moves the current branch to REV (--hard throws work away and needs --yes).
    Reset(ResetArgs),
    /// Removes one commit from the current branch (needs --yes).
    Drop { rev: String },
    /// Goes on with the paused merge, rebase, cherry-pick or revert.
    Continue,
    /// Skips the commit the paused operation stopped on.
    Skip,
    /// Abandons the paused operation, putting the branch back (needs --yes).
    Abort,
    /// Linked worktrees.
    #[command(subcommand)]
    Worktree(WorktreeCmd),
    /// The commits that changed one file.
    FileHistory { path: String },
}

#[derive(Args, Debug)]
pub struct ResetArgs {
    pub rev: String,
    /// Keep the changes staged.
    #[arg(long, group = "how")]
    pub soft: bool,
    /// Keep the changes in the files, unstaged (the default).
    #[arg(long, group = "how")]
    pub mixed: bool,
    /// Throw away uncommitted changes and the commits left behind.
    #[arg(long, group = "how")]
    pub hard: bool,
}

#[derive(Subcommand, Debug)]
pub enum WorktreeCmd {
    List,
    /// Adds a worktree at PATH checking out BRANCH (or a new branch with --new at --at).
    Add {
        path: std::path::PathBuf,
        /// An existing local branch.
        #[arg(required_unless_present = "new")]
        branch: Option<String>,
        /// Make this new branch instead.
        #[arg(long, conflicts_with = "branch")]
        new: Option<String>,
        /// Where the new branch starts (default HEAD).
        #[arg(long, requires = "new")]
        at: Option<String>,
    },
    /// Removes a worktree (needs --yes; one with changes also --force).
    Remove {
        path: std::path::PathBuf,
        #[arg(long)]
        force: bool,
    },
    Lock {
        path: std::path::PathBuf,
        #[arg(long, default_value = "")]
        reason: String,
    },
    Unlock {
        path: std::path::PathBuf,
    },
    /// Forgets worktrees whose folders are gone.
    Prune,
}

#[derive(Args, Debug)]
pub struct LogArgs {
    /// At most this many commits.
    #[arg(long, default_value_t = 50)]
    pub limit: usize,
    /// Skip this many first.
    #[arg(long, default_value_t = 0)]
    pub skip: usize,
    /// Every branch, remote branch and tag, as the graph shows (else HEAD, or REV).
    #[arg(long)]
    pub all: bool,
    /// Start from this revision instead of HEAD.
    pub rev: Option<String>,
}

#[derive(Args, Debug)]
pub struct DiffArgs {
    /// Staged changes (HEAD against the index) instead of unstaged ones.
    #[arg(long)]
    pub staged: bool,
    /// Only these files.
    #[arg(last = true)]
    pub paths: Vec<String>,
}

#[derive(Args, Debug)]
pub struct PathsArgs {
    /// Every changed file.
    #[arg(long)]
    pub all: bool,
    pub paths: Vec<String>,
}

#[derive(Args, Debug)]
pub struct DiscardArgs {
    /// Also throw away what is staged (back to HEAD), not only the unstaged changes.
    #[arg(long)]
    pub staged: bool,
    #[arg(required = true)]
    pub paths: Vec<String>,
}

#[derive(Args, Debug)]
pub struct CommitArgs {
    /// The message.
    #[arg(short, long, conflicts_with = "file")]
    pub message: Option<String>,
    /// Read the message from this file.
    #[arg(short = 'F', long)]
    pub file: Option<std::path::PathBuf>,
    /// Stage every change first.
    #[arg(long)]
    pub all: bool,
    /// Replace the last commit (needs --yes: it rewrites a commit).
    #[arg(long)]
    pub amend: bool,
    /// Skip the pre-commit and commit-msg hooks (needs --yes).
    #[arg(long)]
    pub no_verify: bool,
}

#[derive(Subcommand, Debug)]
pub enum BranchCmd {
    /// Local and remote branches.
    List {
        /// Only local branches.
        #[arg(long)]
        local: bool,
    },
    /// Creates a branch at HEAD (or AT).
    Create {
        name: String,
        /// A commit, branch or tag (default HEAD).
        #[arg(long)]
        at: Option<String>,
        /// Switch to it.
        #[arg(long)]
        checkout: bool,
    },
    Rename {
        old: String,
        new: String,
    },
    /// Deletes a local branch (needs --yes; an unmerged one also --force).
    Delete {
        name: String,
        /// Delete it even when it is not merged.
        #[arg(long)]
        force: bool,
    },
    /// Sets the branch's upstream (origin/main).
    Upstream {
        upstream: String,
        /// The branch (default the current one).
        #[arg(long)]
        branch: Option<String>,
    },
}

#[derive(Args, Debug)]
pub struct CheckoutArgs {
    /// A local branch, a remote branch (origin/x), or with --detach any commit.
    pub target: String,
    /// Check out a commit with a detached HEAD.
    #[arg(long)]
    pub detach: bool,
}

#[derive(Subcommand, Debug)]
pub enum TagCmd {
    List,
    /// A lightweight tag at HEAD (or AT); annotated with -m.
    Create {
        name: String,
        #[arg(long)]
        at: Option<String>,
        #[arg(short, long)]
        message: Option<String>,
    },
    /// Deletes a local tag (needs --yes).
    Delete {
        name: String,
    },
    /// Pushes a tag to a remote (default the default remote).
    Push {
        name: String,
        #[arg(long)]
        remote: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum RemoteCmd {
    List,
    Add {
        name: String,
        url: String,
    },
    SetUrl {
        name: String,
        url: String,
    },
    /// Removes a remote and its remote branches (needs --yes).
    Remove {
        name: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum StashCmd {
    List,
    /// Stashes the uncommitted changes.
    Save {
        #[arg(short, long)]
        message: Option<String>,
        /// Include untracked files.
        #[arg(long)]
        untracked: bool,
    },
    /// Re-applies a stash and keeps it (default the newest).
    Apply {
        stash: Option<String>,
    },
    /// Re-applies a stash and removes it.
    Pop {
        stash: Option<String>,
    },
    /// Deletes a stash (needs --yes).
    Drop {
        stash: Option<String>,
    },
}

#[derive(Args, Debug)]
pub struct PullArgs {
    /// How to integrate (default the setting pull_mode).
    #[arg(long, value_enum)]
    pub mode: Option<PullModeArg>,
}

#[derive(ValueEnum, Clone, Copy, Debug)]
pub enum PullModeArg {
    FfIfPossible,
    FfOnly,
    Rebase,
}

#[derive(Args, Debug)]
pub struct PushArgs {
    /// Overwrite the remote branch if it has not moved since the last fetch (needs --yes).
    #[arg(long)]
    pub force_with_lease: bool,
    /// Skip the pre-push hook (needs --yes).
    #[arg(long)]
    pub no_verify: bool,
}

#[derive(Subcommand, Debug)]
pub enum SettingsCmd {
    /// Every setting.
    List,
    /// One setting (dotted for nested keys, e.g. layout.sidebar_width).
    Get { key: String },
    /// Changes one setting. The value is JSON (true, 120, "text", null), or plain text for a
    /// string.
    Set { key: String, value: String },
    /// Puts one setting back to its default; with no key, every setting (needs --yes).
    Reset { key: Option<String> },
    /// The settings file and folders in use.
    Path,
}

#[derive(Subcommand, Debug)]
pub enum ThemeCmd {
    Get,
    Set { theme: ThemeArg },
    Toggle,
}

#[derive(ValueEnum, Clone, Copy, Debug)]
pub enum ThemeArg {
    Dark,
    Light,
    Midnight,
    Paper,
    System,
}

#[derive(Subcommand, Debug)]
pub enum RepoCmd {
    /// Recent and pinned repositories.
    List(ListArgs),
    /// Pins the repository (--repo, else the current folder's).
    Pin,
    /// Unpins it.
    Unpin,
    /// Takes a repository off the recent and pinned lists. Its folder is untouched.
    Forget {
        /// The path as listed by `repo list` (it need not exist any more).
        path: Option<PathBuf>,
    },
    /// The repository's folder, branch, object format and remembered choices.
    Info,
}

#[derive(Args, Debug)]
pub struct ListArgs {
    /// Only recent repositories.
    #[arg(long)]
    pub recent: bool,
    /// Only pinned repositories.
    #[arg(long)]
    pub pinned: bool,
}

impl Cmd {
    /// The table id of this command.
    pub fn id(&self) -> &'static str {
        match self {
            Cmd::Version => "version",
            Cmd::Help { .. } => "help",
            Cmd::Schema { .. } => "schema",
            Cmd::Settings(c) => match c {
                SettingsCmd::List => "settings.list",
                SettingsCmd::Get { .. } => "settings.get",
                SettingsCmd::Set { .. } => "settings.set",
                SettingsCmd::Reset { .. } => "settings.reset",
                SettingsCmd::Path => "settings.path",
            },
            Cmd::Theme(c) => match c {
                ThemeCmd::Get => "theme.get",
                ThemeCmd::Set { .. } => "theme.set",
                ThemeCmd::Toggle => "theme.toggle",
            },
            Cmd::Repo(c) => match c {
                RepoCmd::List(_) => "repo.list",
                RepoCmd::Pin => "repo.pin",
                RepoCmd::Unpin => "repo.unpin",
                RepoCmd::Forget { .. } => "repo.forget",
                RepoCmd::Info => "repo.info",
            },
            Cmd::Status => "status",
            Cmd::Log(_) => "log",
            Cmd::Diff(_) => "diff",
            Cmd::Stage(_) => "stage",
            Cmd::Unstage(_) => "unstage",
            Cmd::Discard(_) => "discard",
            Cmd::Commit(_) => "commit",
            Cmd::Branch(c) => match c {
                BranchCmd::List { .. } => "branch.list",
                BranchCmd::Create { .. } => "branch.create",
                BranchCmd::Rename { .. } => "branch.rename",
                BranchCmd::Delete { .. } => "branch.delete",
                BranchCmd::Upstream { .. } => "branch.upstream",
            },
            Cmd::Checkout(_) => "checkout",
            Cmd::Tag(c) => match c {
                TagCmd::List => "tag.list",
                TagCmd::Create { .. } => "tag.create",
                TagCmd::Delete { .. } => "tag.delete",
                TagCmd::Push { .. } => "tag.push",
            },
            Cmd::Remote(c) => match c {
                RemoteCmd::List => "remote.list",
                RemoteCmd::Add { .. } => "remote.add",
                RemoteCmd::SetUrl { .. } => "remote.set-url",
                RemoteCmd::Remove { .. } => "remote.remove",
            },
            Cmd::Stash(c) => match c {
                StashCmd::List => "stash.list",
                StashCmd::Save { .. } => "stash.save",
                StashCmd::Apply { .. } => "stash.apply",
                StashCmd::Pop { .. } => "stash.pop",
                StashCmd::Drop { .. } => "stash.drop",
            },
            Cmd::Undo => "undo",
            Cmd::Redo => "redo",
            Cmd::Fetch => "fetch",
            Cmd::Pull(_) => "pull",
            Cmd::Push(_) => "push",
            Cmd::Merge { .. } => "merge",
            Cmd::Rebase { .. } => "rebase",
            Cmd::CherryPick { .. } => "cherry-pick",
            Cmd::Revert { .. } => "revert",
            Cmd::Reset(_) => "reset",
            Cmd::Drop { .. } => "drop",
            Cmd::Continue => "continue",
            Cmd::Skip => "skip",
            Cmd::Abort => "abort",
            Cmd::Worktree(c) => match c {
                WorktreeCmd::List => "worktree.list",
                WorktreeCmd::Add { .. } => "worktree.add",
                WorktreeCmd::Remove { .. } => "worktree.remove",
                WorktreeCmd::Lock { .. } => "worktree.lock",
                WorktreeCmd::Unlock { .. } => "worktree.unlock",
                WorktreeCmd::Prune => "worktree.prune",
            },
            Cmd::FileHistory { .. } => "file-history",
        }
    }
}
