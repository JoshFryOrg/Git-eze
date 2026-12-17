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
    /// The next steps worth taking here (the palette's suggestions).
    Suggest,
    /// What happened to line LINE of PATH: every commit that changed it (`git log -L`) and the
    /// change request that brought the last change in.
    Why { path: String, line: u32 },
    /// Commit message help: the conventional types, the branch's issue key, git's commit
    /// template, and a summary with --type applied to --summary.
    CommitHelp {
        #[arg(long = "type")]
        r#type: Option<String>,
        #[arg(long, default_value = "")]
        summary: String,
    },
    /// Fetches every remote and prunes deleted remote branches.
    Fetch,
    /// Pulls the current branch's upstream.
    Pull(PullArgs),
    /// Pushes the current branch (setting an upstream on the default remote when it has none).
    Push(PushArgs),
    /// Merges a branch or commit into the current branch.
    Merge { rev: String },
    /// Replays the current branch's own commits on top of REV; with --interactive --todo, as the
    /// todo file says.
    Rebase(RebaseArgs),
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
    /// Files in conflict, and resolving them.
    #[command(subcommand)]
    Conflict(ConflictCmd),
    /// Submodules.
    #[command(subcommand)]
    Submodule(SubmoduleCmd),
    /// Git LFS, through `git lfs`.
    #[command(subcommand)]
    Lfs(LfsCmd),
    /// What a reset, merge, rebase or force-push would do, changing nothing.
    #[command(subcommand)]
    Preview(PreviewCmd),
    /// The undo timeline: what happened here, and putting it back.
    #[command(subcommand)]
    Timeline(TimelineCmd),
    /// Stacked branches: a chain of branches rebased, pushed and reviewed together.
    #[command(subcommand)]
    Stack(StackCmd),
    /// Saved views: named sets of graph filters for this repository.
    #[command(subcommand)]
    View(ViewCmd),
    /// A guided bisect: find the first commit with a problem.
    #[command(subcommand)]
    Bisect(BisectCmd),
    /// Folder views: a folder as its own repository, through josh.
    #[command(subcommand)]
    FolderView(FolderViewCmd),
    /// Pull requests on GitHub, through gh.
    #[command(subcommand, alias = "pull-request")]
    Pr(PrCmd),
    #[command(subcommand)]
    Notifications(NotificationsCmd),
    /// Sparse checkout: only some folders checked out (cone mode).
    #[command(subcommand)]
    Sparse(SparseCmd),
    /// Settings that make git faster in a large repository.
    #[command(subcommand)]
    Tune(TuneCmd),
    /// Commit signing: set it up with an SSH or GPG key, and check a commit's signature.
    #[command(subcommand)]
    Signing(SigningCmd),
    /// Workspaces: named sets of repositories opened, fetched and checked together.
    #[command(subcommand)]
    Workspace(WorkspaceCmd),
    /// Issues on GitHub, through gh.
    #[command(subcommand)]
    Issue(IssueCmd),
    /// Finds commits by message, author, id, change or path.
    Search(SearchArgs),
    /// Which commit last changed each line of a file.
    Blame(BlameArgs),
    /// What one file's change in a commit is (a preview's summary): kind, size, and what its
    /// header or file list says.
    Show(ShowArgs),
    /// Two revisions side by side: the files that differ and the commits only on each side.
    Compare { a: String, b: String },
    /// Updates to Git-eze, git, gh and josh, through gh.
    #[command(subcommand)]
    Update(UpdateCmd),
    /// GitHub accounts gh is signed in to, and which one a repository uses.
    #[command(subcommand)]
    Account(AccountCmd),
    /// AI assistance through the user's own Claude Code: status and suggestions.
    #[command(subcommand)]
    Ai(AiCmd),
    /// The running app's windows.
    #[command(subcommand)]
    Window(WindowCmd),
    /// The running app's tabs.
    #[command(subcommand)]
    Tab(TabCmd),
    /// The commands the running app's tabs have run this session.
    LogCommands {
        /// Keep printing each new command as the app runs it, until interrupted (one JSON
        /// object per line with --json).
        #[arg(long)]
        follow: bool,
    },
    /// The git-eze skill for Claude Code.
    #[command(subcommand)]
    Skill(SkillCmd),
}

#[derive(Subcommand, Debug)]
pub enum SkillCmd {
    /// Prints the skill and its reference for this program.
    Print,
    /// Where `skill install` puts it, and whether it is there.
    Path,
    /// Writes SKILL.md and reference.md into DIR.
    Render { dir: PathBuf },
    /// Writes the skill into ~/.claude/skills/git-eze (replacing one needs --yes).
    Install,
}

#[derive(Subcommand, Debug)]
pub enum AiCmd {
    /// Whether AI is on, which profile the repository uses, and who is signed in to Claude.
    Status,
    /// Suggests a commit message for the staged changes; never commits. Without --yes it
    /// stops (exit 3) with what would be sent.
    CommitMessage {
        /// Text to refine instead of starting over.
        #[arg(long)]
        draft: Option<String>,
    },
    /// Suggests a resolution for each conflict in PATH. Without --yes it stops (exit 3) with
    /// what would be sent; with --save the suggestions are written into the file (not marked
    /// resolved; `conflict resolve` does that).
    Conflict {
        path: String,
        #[arg(long)]
        save: bool,
    },
    /// Explains a failed git command from its command line and error text (only those are
    /// sent); a suggested command is printed, never run.
    ExplainError {
        /// The command line that failed.
        #[arg(long)]
        command: String,
        /// Its error output.
        #[arg(long)]
        stderr: String,
        /// Its exit code.
        #[arg(long)]
        exit: Option<i32>,
    },
    /// Suggests a pull request title and description for HEAD (or --head) against --base.
    PrText {
        /// The branch the pull request goes into (default: the saved default, else main).
        #[arg(long)]
        base: Option<String>,
        #[arg(long, default_value = "HEAD")]
        head: String,
    },
    /// Explains one commit.
    Explain { rev: String },
    /// Release notes for a range (A..B) from its commit messages only.
    Summarize { range: String },
    /// Suggests branch names for a description of the work.
    BranchName { description: String },
    /// Suggests a stash message for the uncommitted changes.
    StashMessage,
    /// Suggests a tidy-up of the commits after BASE as a todo for `rebase BASE -i --todo`
    /// (a suggested drop is only a comment).
    RebasePlan { base: String },
    /// Reviews the staged changes for likely mistakes.
    Review,
}

#[derive(Subcommand, Debug)]
pub enum AccountCmd {
    /// Every github.com account gh is signed in to (logins only, never a token).
    List,
    /// The account the repository uses.
    Get,
    /// Makes the repository use LOGIN (one of `account list`).
    Use { login: String },
}

#[derive(Subcommand, Debug)]
pub enum WindowCmd {
    List,
    /// Opens a window (with a tab for PATH's repository when given).
    New {
        path: Option<PathBuf>,
    },
    Focus {
        id: u64,
    },
}

#[derive(Subcommand, Debug)]
pub enum TabCmd {
    List,
    /// Opens PATH's repository in a tab (brought forward when already open).
    Open {
        path: PathBuf,
        /// In this window (default the first).
        #[arg(long)]
        window: Option<u64>,
    },
    Focus {
        id: u64,
    },
    /// Closes a tab (the app asks first when its editor has unsaved edits).
    Close {
        id: u64,
    },
    /// Moves a tab to another window, or to a new one.
    Move {
        id: u64,
        #[arg(
            long,
            required_unless_present = "new_window",
            conflicts_with = "new_window"
        )]
        window: Option<u64>,
        #[arg(long)]
        new_window: bool,
    },
}

#[derive(Args, Debug)]
pub struct RebaseArgs {
    /// The branch or commit to replay onto (with --interactive: the commit after which to
    /// rewrite, or a branch to replay onto).
    pub rev: String,
    /// Rewrite the commits as a todo file says (needs --todo).
    #[arg(long, short = 'i', requires = "todo")]
    pub interactive: bool,
    /// The todo: one `pick|reword|edit|squash|fixup|drop <id>` line per commit, oldest first
    /// (the format of git's own todo; ids may be shortened).
    #[arg(long, requires = "interactive")]
    pub todo: Option<PathBuf>,
    /// A new message for a reword or a squash group's first commit: ID=FILE (repeatable).
    #[arg(long = "message", value_name = "ID=FILE", requires = "interactive")]
    pub messages: Vec<String>,
}

#[derive(Subcommand, Debug)]
pub enum ConflictCmd {
    /// Every file in conflict, with its kind and how many conflicts its markers hold.
    List,
    /// Takes one side's whole file and marks it resolved.
    Take { side: SideArg, path: String },
    /// Marks a file resolved as it is now (refuses one with conflict markers unless --yes).
    Resolve { path: String },
    /// Puts a resolved file back in conflict, markers and all (needs --yes: the file's content
    /// is replaced).
    Unresolve { path: String },
}

#[derive(ValueEnum, Clone, Copy, Debug)]
pub enum SideArg {
    Ours,
    Theirs,
}

#[derive(Subcommand, Debug)]
pub enum SubmoduleCmd {
    List,
    /// Initialises and checks out the recorded commit (of one submodule, or every one).
    Update {
        path: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum LfsCmd {
    /// Whether git lfs is installed and used here, the tracked patterns and the LFS files.
    Status,
    /// Tracks a pattern (`*.psd`) with LFS.
    Track {
        pattern: String,
    },
    /// Stops tracking a pattern.
    Untrack {
        pattern: String,
    },
    /// The locked files.
    Locks,
    Lock {
        path: String,
    },
    /// Unlocks a file (--force, someone else's lock, needs --yes).
    Unlock {
        path: String,
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum FolderViewCmd {
    /// The folder views made of this repository.
    List,
    /// Makes (or refreshes) the view of these folders at a branch (default the current one).
    Open {
        #[arg(required = true)]
        folders: Vec<String>,
        #[arg(long)]
        branch: Option<String>,
    },
    /// Refreshes a view from the repository.
    Update {
        #[arg(required = true)]
        folders: Vec<String>,
        #[arg(long)]
        branch: Option<String>,
    },
    /// Writes a view's new commits back to its branch.
    WriteBack {
        #[arg(required = true)]
        folders: Vec<String>,
        #[arg(long)]
        branch: Option<String>,
    },
    /// Deletes josh's refs and this repository's views, with any commits not written back
    /// (needs --yes).
    Clear,
}

#[derive(Subcommand, Debug)]
pub enum PrCmd {
    /// Open pull requests (all, or those assigned to you or asking for your review).
    List {
        #[arg(long, group = "who")]
        assigned: bool,
        #[arg(long, group = "who")]
        review_requested: bool,
        #[arg(long, group = "who")]
        all: bool,
    },
    View {
        number: u64,
    },
    /// Checks the pull request's branch out.
    Checkout {
        number: u64,
    },
    /// Opens a pull request from the current branch.
    Create {
        #[arg(long)]
        title: String,
        /// The description.
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<PathBuf>,
        /// The branch to merge into (default the repository's default branch).
        #[arg(long)]
        base: Option<String>,
        #[arg(long)]
        draft: bool,
    },
    /// The pull request's checks.
    Checks {
        number: u64,
    },
    /// The comments on lines of the pull request's diff.
    Comments {
        number: u64,
    },
    /// Comments on the pull request, or with --path and --line on a line of its diff; with
    /// --suggest the text is the lines as they should be (a suggested change).
    Comment {
        number: u64,
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<PathBuf>,
        /// The file, as in the pull request (needs --line).
        #[arg(long, requires = "line")]
        path: Option<String>,
        /// The line in the new version (the last of a range).
        #[arg(long, requires = "path")]
        line: Option<u32>,
        /// The first line of a range.
        #[arg(long, requires = "line")]
        start_line: Option<u32>,
        /// The text replaces the lines: a suggested change.
        #[arg(long, requires = "line")]
        suggest: bool,
    },
    /// Answers a thread of comments on a line (ID from `pr comments`).
    Reply {
        number: u64,
        id: u64,
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<PathBuf>,
    },
    /// Approves the pull request, or requests changes (which needs a comment).
    Review {
        number: u64,
        #[arg(long, group = "verdict", required = true)]
        approve: bool,
        #[arg(long, group = "verdict", required = true)]
        request_changes: bool,
        #[arg(long)]
        body: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum SparseCmd {
    /// Whether only some folders are checked out, and which.
    Status,
    /// Checks out only these folders (and the files at the top); needs --yes.
    Set { dirs: Vec<String> },
    /// Adds folders to those checked out; needs --yes.
    Add { dirs: Vec<String> },
    /// Checks every file out again; needs --yes.
    Disable,
}

#[derive(Subcommand, Debug)]
pub enum WorkspaceCmd {
    /// The saved workspaces and their repositories.
    List,
    /// Saves (or replaces) a workspace of these repository folders.
    Save {
        name: String,
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    /// Removes a workspace from the list; the repositories stay.
    Remove { name: String },
    /// Each repository's branch, ahead and behind, and changed files.
    Status { name: String },
    /// Fetches every remote of each repository.
    Fetch { name: String },
    /// Opens the workspace's repositories in the running app, one tab each.
    Open { name: String },
}

#[derive(Subcommand, Debug)]
pub enum SigningCmd {
    /// Whether new commits are signed here, and with which format and key.
    Status,
    /// The SSH public keys and GPG signing keys found on this computer.
    Keys,
    /// Signs every new commit with a key (this repository, or --global); needs --yes.
    Setup {
        /// An SSH public key file (`~/.ssh/id_ed25519.pub`).
        #[arg(long, conflicts_with = "gpg")]
        ssh: Option<PathBuf>,
        /// A GPG key id (from `signing keys`).
        #[arg(long)]
        gpg: Option<String>,
        #[arg(long)]
        global: bool,
    },
    /// A commit's signature as git verifies it (default HEAD).
    Check {
        #[arg(default_value = "HEAD")]
        rev: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum TuneCmd {
    /// The settings worth turning on here (file system monitor, many files), from its size.
    List,
    /// Turns one suggested setting on in this repository's config; needs --yes.
    Apply { key: String },
}

#[derive(Subcommand, Debug)]
pub enum NotificationsCmd {
    /// What needs you now: reviews asked of you, and your pull requests with failing checks.
    List,
}

#[derive(Subcommand, Debug)]
pub enum IssueCmd {
    List,
    View { number: u64 },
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
        /// The first branch's name (default: git's init.defaultBranch, else main).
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
                RepoCmd::Clone { .. } => "repo.clone",
                RepoCmd::Init { .. } => "repo.init",
                RepoCmd::Info => "repo.info",
                RepoCmd::Open { .. } => "repo.open",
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
            Cmd::Suggest => "suggest",
            Cmd::Why { .. } => "why",
            Cmd::CommitHelp { .. } => "commit-help",
            Cmd::Redo => "redo",
            Cmd::Fetch => "fetch",
            Cmd::Pull(_) => "pull",
            Cmd::Push(_) => "push",
            Cmd::Merge { .. } => "merge",
            Cmd::Rebase(_) => "rebase",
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
            Cmd::Conflict(c) => match c {
                ConflictCmd::List => "conflict.list",
                ConflictCmd::Take { .. } => "conflict.take",
                ConflictCmd::Resolve { .. } => "conflict.resolve",
                ConflictCmd::Unresolve { .. } => "conflict.unresolve",
            },
            Cmd::Submodule(c) => match c {
                SubmoduleCmd::List => "submodule.list",
                SubmoduleCmd::Update { .. } => "submodule.update",
            },
            Cmd::Preview(c) => match c {
                PreviewCmd::Reset { .. } => "preview.reset",
                PreviewCmd::Merge { .. } => "preview.merge",
                PreviewCmd::Rebase { .. } => "preview.rebase",
                PreviewCmd::CherryPick { .. } => "preview.cherry-pick",
                PreviewCmd::ForcePush => "preview.force-push",
            },
            Cmd::Bisect(c) => match c {
                BisectCmd::Start { .. } => "bisect.start",
                BisectCmd::Good { .. } => "bisect.good",
                BisectCmd::Bad { .. } => "bisect.bad",
                BisectCmd::Skip { .. } => "bisect.skip",
                BisectCmd::Status => "bisect.status",
                BisectCmd::Run { .. } => "bisect.run",
                BisectCmd::Reset => "bisect.reset",
            },
            Cmd::View(c) => match c {
                ViewCmd::List => "view.list",
                ViewCmd::Save { .. } => "view.save",
                ViewCmd::Delete { .. } => "view.delete",
                ViewCmd::Show { .. } => "view.show",
            },
            Cmd::Stack(c) => match c {
                StackCmd::List => "stack.list",
                StackCmd::Mark { .. } => "stack.mark",
                StackCmd::Forget { .. } => "stack.forget",
                StackCmd::Rebase { .. } => "stack.rebase",
                StackCmd::Push { .. } => "stack.push",
                StackCmd::Pr { .. } => "stack.pr",
            },
            Cmd::Timeline(c) => match c {
                TimelineCmd::List => "timeline.list",
                TimelineCmd::PutBack { .. } => "timeline.put-back",
                TimelineCmd::ClearBackups => "timeline.clear-backups",
            },
            Cmd::Lfs(c) => match c {
                LfsCmd::Status => "lfs.status",
                LfsCmd::Track { .. } => "lfs.track",
                LfsCmd::Untrack { .. } => "lfs.untrack",
                LfsCmd::Locks => "lfs.locks",
                LfsCmd::Lock { .. } => "lfs.lock",
                LfsCmd::Unlock { .. } => "lfs.unlock",
            },
            Cmd::FolderView(c) => match c {
                FolderViewCmd::List => "folder-view.list",
                FolderViewCmd::Open { .. } => "folder-view.open",
                FolderViewCmd::Update { .. } => "folder-view.update",
                FolderViewCmd::WriteBack { .. } => "folder-view.write-back",
                FolderViewCmd::Clear => "folder-view.clear",
            },
            Cmd::Pr(c) => match c {
                PrCmd::List { .. } => "pr.list",
                PrCmd::View { .. } => "pr.view",
                PrCmd::Checkout { .. } => "pr.checkout",
                PrCmd::Create { .. } => "pr.create",
                PrCmd::Checks { .. } => "pr.checks",
                PrCmd::Comments { .. } => "pr.comments",
                PrCmd::Comment { .. } => "pr.comment",
                PrCmd::Reply { .. } => "pr.reply",
                PrCmd::Review { .. } => "pr.review",
            },
            Cmd::Sparse(c) => match c {
                SparseCmd::Status => "sparse.status",
                SparseCmd::Set { .. } => "sparse.set",
                SparseCmd::Add { .. } => "sparse.add",
                SparseCmd::Disable => "sparse.disable",
            },
            Cmd::Workspace(c) => match c {
                WorkspaceCmd::List => "workspace.list",
                WorkspaceCmd::Save { .. } => "workspace.save",
                WorkspaceCmd::Remove { .. } => "workspace.remove",
                WorkspaceCmd::Status { .. } => "workspace.status",
                WorkspaceCmd::Fetch { .. } => "workspace.fetch",
                WorkspaceCmd::Open { .. } => "workspace.open",
            },
            Cmd::Signing(c) => match c {
                SigningCmd::Status => "signing.status",
                SigningCmd::Keys => "signing.keys",
                SigningCmd::Setup { .. } => "signing.setup",
                SigningCmd::Check { .. } => "signing.check",
            },
            Cmd::Tune(c) => match c {
                TuneCmd::List => "tune.list",
                TuneCmd::Apply { .. } => "tune.apply",
            },
            Cmd::Notifications(c) => match c {
                NotificationsCmd::List => "notifications.list",
            },
            Cmd::Issue(c) => match c {
                IssueCmd::List => "issue.list",
                IssueCmd::View { .. } => "issue.view",
            },
            Cmd::Search(_) => "search",
            Cmd::Blame(_) => "blame",
            Cmd::Show(_) => "show",
            Cmd::Compare { .. } => "compare",
            Cmd::Update(c) => match c {
                UpdateCmd::Check => "update.check",
                UpdateCmd::Install { .. } => "update.install",
                UpdateCmd::Commands => "update.commands",
            },
            Cmd::Account(c) => match c {
                AccountCmd::List => "account.list",
                AccountCmd::Get => "account.get",
                AccountCmd::Use { .. } => "account.use",
            },
            Cmd::Ai(c) => match c {
                AiCmd::Status => "ai.status",
                AiCmd::CommitMessage { .. } => "ai.commit-message",
                AiCmd::Conflict { .. } => "ai.conflict",
                AiCmd::ExplainError { .. } => "ai.explain-error",
                AiCmd::PrText { .. } => "ai.pr-text",
                AiCmd::Explain { .. } => "ai.explain",
                AiCmd::Summarize { .. } => "ai.summarize",
                AiCmd::BranchName { .. } => "ai.branch-name",
                AiCmd::StashMessage => "ai.stash-message",
                AiCmd::RebasePlan { .. } => "ai.rebase-plan",
                AiCmd::Review => "ai.review",
            },
            Cmd::Window(c) => match c {
                WindowCmd::List => "window.list",
                WindowCmd::New { .. } => "window.new",
                WindowCmd::Focus { .. } => "window.focus",
            },
            Cmd::Tab(c) => match c {
                TabCmd::List => "tab.list",
                TabCmd::Open { .. } => "tab.open",
                TabCmd::Focus { .. } => "tab.focus",
                TabCmd::Close { .. } => "tab.close",
                TabCmd::Move { .. } => "tab.move",
            },
            Cmd::LogCommands { .. } => "log-commands",
            Cmd::Skill(c) => match c {
                SkillCmd::Print => "skill.print",
                SkillCmd::Path => "skill.path",
                SkillCmd::Render { .. } => "skill.render",
                SkillCmd::Install => "skill.install",
            },
        }
    }
}
