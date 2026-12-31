//! The arguments of the remaining command groups (issues to repositories).

use super::*;

#[derive(Subcommand, Debug)]
pub enum IssueCmd {
    /// Open issues; --closed the most recently closed, --mine open ones you wrote or are
    /// assigned to.
    List {
        #[arg(long, group = "which")]
        closed: bool,
        #[arg(long, group = "which")]
        mine: bool,
    },
    /// One issue: its body, labels, assignees and comments where the provider gives them.
    View { number: u64 },
    /// Comments on an issue.
    Comment {
        number: u64,
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<PathBuf>,
    },
    /// Adds and takes away labels.
    Labels {
        number: u64,
        /// A name to add (repeat for more).
        #[arg(long)]
        add: Vec<String>,
        /// A name to take away (repeat for more).
        #[arg(long)]
        remove: Vec<String>,
    },
    /// Assigns and unassigns people.
    Assign {
        number: u64,
        /// A name to add (repeat for more).
        #[arg(long)]
        add: Vec<String>,
        /// A name to take away (repeat for more).
        #[arg(long)]
        remove: Vec<String>,
    },
    /// Replaces the text of one of your comments.
    EditComment {
        number: u64,
        /// The comment's id (from `view --json` or `timeline --json`).
        id: String,
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<PathBuf>,
    },
    /// Closes an issue.
    Close { number: u64 },
    /// Reopens a closed issue.
    Reopen { number: u64 },
    /// Opens a new issue.
    Create {
        #[arg(long)]
        title: String,
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<PathBuf>,
    },
}

#[derive(Subcommand, Debug)]
pub enum RunCmd {
    /// The newest run of each pipeline for the checked-out commit.
    List,
    /// One run's jobs.
    View { run: u64 },
    /// One job's whole log, colour codes taken out.
    Log { run: u64, job: u64 },
    /// Runs the failed jobs again, or with --all every job.
    Rerun {
        run: u64,
        #[arg(long)]
        all: bool,
    },
    /// Stops a run still going.
    Cancel { run: u64 },
    /// What can be started by hand on a branch or tag, with the values each asks for.
    Workflows {
        /// The branch or tag, as the server names it (default the checked-out branch).
        #[arg(long = "ref")]
        on: Option<String>,
    },
    /// Starts a CI run by hand.
    Start {
        /// The workflow's name, file or number (may be left out when there is only one).
        workflow: Option<String>,
        /// The branch or tag, as the server names it (default the checked-out branch).
        #[arg(long = "ref")]
        on: Option<String>,
        /// A value it asks for, NAME=VALUE; repeat for more.
        #[arg(long = "input", value_name = "NAME=VALUE")]
        inputs: Vec<String>,
    },
}

#[derive(Args, Debug)]
pub struct SearchArgs {
    pub text: String,
    /// What to match (default the message).
    #[arg(long = "in", value_enum, default_value_t = SearchField::Message)]
    pub field: SearchField,
    /// Shorthand for --in author.
    #[arg(long, conflicts_with = "field")]
    pub author: bool,
    /// Read the text as an extended regular expression.
    #[arg(long)]
    pub regex: bool,
    #[arg(long)]
    pub match_case: bool,
    #[arg(long)]
    pub whole_word: bool,
    /// At most this many commits.
    #[arg(long, default_value_t = 50)]
    pub limit: usize,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchField {
    Message,
    Author,
    Id,
    Changes,
    ChangedLines,
    Path,
}

#[derive(Args, Debug)]
pub struct BlameArgs {
    pub path: String,
    /// Blame this revision's version (default the working file).
    #[arg(long)]
    pub rev: Option<String>,
    #[arg(long)]
    pub ignore_whitespace: bool,
}

#[derive(Args, Debug)]
pub struct ShowArgs {
    /// The commit whose change to show (against its first parent).
    pub rev: String,
    /// The file, after `--` if it could look like an option.
    pub path: String,
    /// Read the whole file past the 10 MB preview cap (archives need it for their list).
    #[arg(long)]
    pub whole: bool,
}

#[derive(Subcommand, Debug)]
pub enum UpdateCmd {
    /// The installed and latest versions of Git-eze, git, gh and josh.
    Check,
    /// Installs the latest Git-eze or josh, checked against its SHA-256 (needs --yes).
    Install { what: InstallArg },
    /// The commands that update git and gh on this computer.
    Commands,
}

#[derive(ValueEnum, Clone, Copy, Debug)]
pub enum InstallArg {
    App,
    Josh,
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
    /// Removes a worktree (needs --yes; one with changes also --force). Never the main one
    /// nor the one open.
    Remove {
        path: std::path::PathBuf,
        #[arg(long)]
        force: bool,
        /// Also delete its branch here (refused when that would lose commits, unless --force).
        #[arg(long)]
        delete_branch: bool,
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
    /// The changes of a run of commits, oldest to newest together (as picking them in the graph).
    #[arg(long, num_args = 2, value_names = ["A", "B"], conflicts_with = "staged")]
    pub between: Option<Vec<String>>,
    /// Only these files.
    #[arg(last = true)]
    pub paths: Vec<String>,
}

#[derive(Args, Debug)]
pub struct PathsArgs {
    /// Every changed file.
    #[arg(long)]
    pub all: bool,
    /// Only the changed lines numbered A-B (or one line, A) of the one file named.
    #[arg(long, value_name = "A-B", conflicts_with = "all")]
    pub lines: Option<String>,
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
    /// Deletes a branch here, on its remote, or both (needs --yes; losing commits also --force).
    Delete {
        name: String,
        /// Delete it even when commits only it holds would be lost.
        #[arg(long)]
        force: bool,
        /// Delete only the copy on its remote (its upstream, else origin's).
        #[arg(long, conflicts_with = "both")]
        remote: bool,
        /// Delete it here and on its remote.
        #[arg(long)]
        both: bool,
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
pub enum PreviewCmd {
    /// Moving the current branch to REV: the commits left on no branch.
    Reset { rev: String },
    /// Merging REV: the commits coming in and the files that would conflict.
    Merge { rev: String },
    /// Rebasing onto REV: the commits replayed and the files that may conflict.
    Rebase { rev: String },
    /// Cherry-picking REV onto the current branch: the commit copied and the files that would
    /// conflict.
    CherryPick { rev: String },
    /// Force-pushing the current branch: the remote commits replaced, and whether the remote
    /// moved since the last fetch.
    ForcePush,
}

#[derive(Subcommand, Debug)]
pub enum BisectCmd {
    /// Starts between BAD (has the problem) and GOOD (does not).
    Start { bad: String, good: String },
    /// The commit being tested (or REV) is fine.
    Good { rev: Option<String> },
    /// The commit being tested (or REV) has the problem.
    Bad { rev: Option<String> },
    /// Skips the commit being tested (or REV).
    Skip { rev: Option<String> },
    /// Where the bisect stands: commits and steps left, the one being tested, the one found.
    Status,
    /// Lets a test command decide every step (exit 0 fine, 125 skip, else the problem).
    Run {
        #[arg(last = true, required = true)]
        command: Vec<String>,
    },
    /// Ends the bisect and goes back to where it started.
    Reset,
}

#[derive(Subcommand, Debug)]
pub enum ViewCmd {
    /// The saved views of this repository.
    List,
    /// Saves a view: refs (full names, `*` allowed), author, dates, mainline or merges only.
    Save {
        name: String,
        /// Show only these refs (`refs/heads/release/*`).
        #[arg(long)]
        only: Vec<String>,
        /// Leave these refs out.
        #[arg(long)]
        hide: Vec<String>,
        #[arg(long)]
        author: Option<String>,
        /// Only the last N days, counted from the day the view is used.
        #[arg(long)]
        since_days: Option<u32>,
        #[arg(long)]
        first_parent: bool,
        #[arg(long)]
        merges_only: bool,
    },
    /// Deletes a saved view.
    Delete { name: String },
    /// The commits a saved view shows now.
    Show {
        name: String,
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
}

#[derive(Subcommand, Debug)]
pub enum StackCmd {
    /// The stacks marked in this repository.
    List,
    /// Marks the chain of branches from BASE (default: main or master) up to TOP as a stack.
    Mark {
        top: String,
        #[arg(long)]
        base: Option<String>,
    },
    /// Forgets the stack holding BRANCH (the branches stay).
    Forget { branch: String },
    /// Replays the whole stack holding BRANCH onto its base, every branch backed up first
    /// (needs --yes).
    Rebase { branch: String },
    /// Pushes every branch of the stack with a lease (needs --yes).
    Push {
        branch: String,
        #[arg(long, default_value = "origin")]
        remote: String,
    },
    /// Opens a change request per layer, each based on the one below.
    Pr { branch: String },
}

#[derive(Subcommand, Debug)]
pub enum TimelineCmd {
    /// What happened, newest first (the reflog, dropped stashes, backups).
    List,
    /// Puts moment N (from `timeline list`) back; moving the branch needs --yes.
    PutBack { n: usize },
    /// Removes every backup the app saved in this repository (needs --yes).
    ClearBackups,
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
    /// Names the repository in the app only, instead of its folder's name. Without NAME, prints
    /// the name shown.
    Alias {
        /// The name to show.
        #[arg(conflicts_with = "clear")]
        name: Option<String>,
        /// Go back to the folder's name.
        #[arg(long)]
        clear: bool,
    },
    /// Takes a repository off the recent and pinned lists. Its folder is untouched.
    Forget {
        /// The path as listed by `repo list` (it need not exist any more).
        path: Option<PathBuf>,
    },
    /// The repository's folder, branch, object format and remembered choices.
    Info,
    /// Opens the repository at PATH in the running app (a tab; brought forward when open).
    Open { path: PathBuf },
    /// Makes PATH (created when missing) a new repository with git init.
    Init {
        path: PathBuf,
        /// The first branch's name (default: init.defaultBranch in your own git settings, else main).
        #[arg(long)]
        branch: Option<String>,
        /// Also commit the files already in the folder ("Initial commit").
        #[arg(long)]
        commit: bool,
    },
    /// Clones URL into DEST (a new folder named after it inside DEST when DEST holds files).
    Clone {
        url: String,
        dest: PathBuf,
        /// Download file contents only when first needed (--filter=blob:none).
        #[arg(long)]
        partial: bool,
        /// Start with only the files at the top checked out (then `sparse set`).
        #[arg(long)]
        sparse: bool,
    },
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

#[derive(Subcommand, Debug)]
pub enum FlowCmd {
    /// Your saved flows and this repository's.
    List,
    /// One flow's steps as written, and the values it asks for.
    Show(FlowPick),
    /// Every step filled in, as it would run now, and the plan's name for `flow run --plan`.
    Plan {
        #[command(flatten)]
        flow: FlowPick,
        /// A value the flow asks for, NAME=VALUE; repeat for more.
        #[arg(long = "value", value_name = "NAME=VALUE")]
        values: Vec<String>,
    },
    /// Runs a flow, stopping at the first step that fails.
    Run {
        #[command(flatten)]
        flow: FlowPick,
        /// A value the flow asks for, NAME=VALUE; repeat for more.
        #[arg(long = "value", value_name = "NAME=VALUE")]
        values: Vec<String>,
        /// The plan you looked at (`flow plan`); needed for a flow from the repository.
        #[arg(long)]
        plan: Option<String>,
    },
}

#[derive(Args, Debug)]
pub struct FlowPick {
    /// The flow's name.
    pub name: String,
    /// Whose flow it is (default yours, then the repository's).
    #[arg(long)]
    pub from: Option<FlowFrom>,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowFrom {
    Mine,
    Repository,
}
