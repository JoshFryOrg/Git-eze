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
        }
    }
}
