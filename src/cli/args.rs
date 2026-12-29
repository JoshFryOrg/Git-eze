//! The argument parser's tree (clap, derive). Every leaf here has a row in `table::COMMANDS`
//! with the same `group.verb` id; a test walks both.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

mod more;
pub use more::*;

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
    /// CI runs: the checked-out commit's runs, a run's jobs and logs, re-run and stop.
    #[command(subcommand)]
    Run(RunCmd),
    /// Sparse checkout: only some folders checked out (cone mode).
    #[command(subcommand)]
    Sparse(SparseCmd),
    /// Settings that make git faster in a large repository.
    #[command(subcommand)]
    Tune(TuneCmd),
    /// Commit signing: set it up with an SSH or GPG key, and check a commit's signature.
    #[command(subcommand)]
    Signing(SigningCmd),
    /// Saved flows: a list of steps, such as a release, run together.
    #[command(subcommand)]
    Flow(FlowCmd),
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
    /// AI assistance through the user's own Claude Code or Codex: status and suggestions.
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
    /// Whether AI is on, which profile the repository uses, and whether its AI is signed in.
    Status,
    /// Sets up Claude through Anthropic's API, without Claude Code: the API key is read from
    /// standard input, tried, and kept by the system's password store. Requests are charged to
    /// the key's account.
    KeySet {
        /// The model to ask (default: Claude Opus 5.6).
        #[arg(long)]
        model: Option<String>,
    },
    /// Removes the API key and stops using Anthropic's API.
    KeyRemove,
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
    /// Suggests how to split the uncommitted changes into several commits; never commits.
    /// Without --yes it stops (exit 3) with what would be sent. Its --json is the plan
    /// `ai commit-split-apply` takes, to edit first if you like.
    CommitSplit,
    /// Makes the commits of a plan from `ai commit-split`, one after another; asks no AI.
    /// Refused when the files or the branch changed since the plan. Needs --yes.
    CommitSplitApply {
        /// The plan's JSON file, or - for standard input.
        #[arg(long)]
        plan: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum AccountCmd {
    /// Every github.com account gh is signed in to (logins only, never a token).
    List,
    /// The account the repository uses.
    Get,
    /// Makes the repository use LOGIN (one of `account list`).
    Use { login: String },
    /// The name git signs in to the repository's HTTPS remote with, and who keeps the password.
    GitStatus,
    /// Hands a name and a token or password to git to keep; the secret is read from standard
    /// input, never an argument.
    GitSave { name: String },
    /// Has git forget the login kept for NAME (default: the one this repository uses).
    GitForget { name: Option<String> },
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
    /// The pull request's conversation: its comments and reviews, oldest first.
    Timeline {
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
    /// Asks people to review, or takes the request back.
    RequestReview {
        number: u64,
        /// A name to add (repeat for more).
        #[arg(long)]
        add: Vec<String>,
        /// A name to take away (repeat for more).
        #[arg(long)]
        remove: Vec<String>,
    },
    /// Closes the pull request without merging.
    Close {
        number: u64,
    },
    /// Reopens a closed pull request.
    Reopen {
        number: u64,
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
    /// Sends comments on lines and an optional verdict as one review (one notice for the
    /// author). --comments-file is JSON: [{"path", "line", "start_line"?, "body"}].
    SubmitReview {
        number: u64,
        #[arg(long, group = "verdict")]
        approve: bool,
        #[arg(long, group = "verdict")]
        request_changes: bool,
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        comments_file: Option<PathBuf>,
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
    /// Fetches and catches up each repository's branch, only where nothing needs merging.
    Pull { name: String },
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
                RepoCmd::Alias { .. } => "repo.alias",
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
                PrCmd::Timeline { .. } => "pr.timeline",
                PrCmd::Comments { .. } => "pr.comments",
                PrCmd::Comment { .. } => "pr.comment",
                PrCmd::Reply { .. } => "pr.reply",
                PrCmd::Review { .. } => "pr.review",
                PrCmd::SubmitReview { .. } => "pr.submit-review",
                PrCmd::Labels { .. } => "pr.labels",
                PrCmd::Assign { .. } => "pr.assign",
                PrCmd::RequestReview { .. } => "pr.request-review",
                PrCmd::Close { .. } => "pr.close",
                PrCmd::Reopen { .. } => "pr.reopen",
                PrCmd::EditComment { .. } => "pr.edit-comment",
            },
            Cmd::Sparse(c) => match c {
                SparseCmd::Status => "sparse.status",
                SparseCmd::Set { .. } => "sparse.set",
                SparseCmd::Add { .. } => "sparse.add",
                SparseCmd::Disable => "sparse.disable",
            },
            Cmd::Flow(c) => match c {
                FlowCmd::List => "flow.list",
                FlowCmd::Show(_) => "flow.show",
                FlowCmd::Plan { .. } => "flow.plan",
                FlowCmd::Run { .. } => "flow.run",
            },
            Cmd::Workspace(c) => match c {
                WorkspaceCmd::List => "workspace.list",
                WorkspaceCmd::Save { .. } => "workspace.save",
                WorkspaceCmd::Remove { .. } => "workspace.remove",
                WorkspaceCmd::Status { .. } => "workspace.status",
                WorkspaceCmd::Fetch { .. } => "workspace.fetch",
                WorkspaceCmd::Pull { .. } => "workspace.pull",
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
            Cmd::Run(c) => match c {
                RunCmd::List => "run.list",
                RunCmd::View { .. } => "run.view",
                RunCmd::Log { .. } => "run.log",
                RunCmd::Rerun { .. } => "run.rerun",
                RunCmd::Cancel { .. } => "run.cancel",
                RunCmd::Workflows { .. } => "run.workflows",
                RunCmd::Start { .. } => "run.start",
            },
            Cmd::Issue(c) => match c {
                IssueCmd::List { .. } => "issue.list",
                IssueCmd::View { .. } => "issue.view",
                IssueCmd::Comment { .. } => "issue.comment",
                IssueCmd::Labels { .. } => "issue.labels",
                IssueCmd::Assign { .. } => "issue.assign",
                IssueCmd::EditComment { .. } => "issue.edit-comment",
                IssueCmd::Close { .. } => "issue.close",
                IssueCmd::Reopen { .. } => "issue.reopen",
                IssueCmd::Create { .. } => "issue.create",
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
                AccountCmd::GitStatus => "account.git-status",
                AccountCmd::GitSave { .. } => "account.git-save",
                AccountCmd::GitForget { .. } => "account.git-forget",
            },
            Cmd::Ai(c) => match c {
                AiCmd::Status => "ai.status",
                AiCmd::KeySet { .. } => "ai.key-set",
                AiCmd::KeyRemove => "ai.key-remove",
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
                AiCmd::CommitSplit => "ai.commit-split",
                AiCmd::CommitSplitApply { .. } => "ai.commit-split-apply",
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
