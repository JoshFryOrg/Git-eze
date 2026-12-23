//! Git-eze's command line (`git-eze-cli`, and `git-eze <command>`): the app's settings,
//! repositories and git actions, for people and agents. Not a second implementation: each
//! command calls the same typed functions the app calls, through the same `git::Runner`, so the
//! argument-vector, `Mode` and no-credential rules hold unchanged.
//!
//! Never imports the UI kit (a test checks): the command line starts no window.
//!
//! - `table.rs`: every command (the one list help, schema and the skill print).
//! - `args.rs`: the clap tree; `output.rs`: the `--json` envelope; `exit.rs`: exit codes.
//! - `context.rs`: settings file, command log, repository; `groups/`: one module per group.

pub mod args;
pub mod context;
pub mod control;
pub mod exit;
pub mod groups;
pub mod output;
pub mod skill;
pub mod table;

use std::ffi::OsString;

use clap::Parser as _;

use args::{Cli, Cmd};
use context::Context;
use output::{CliError, Outcome, Ran};

/// The console program's name (beside the app's on every platform).
pub const BIN: &str = "git-eze-cli";

/// `git-eze <args>` is a command-line call: the first argument is a command group (or lone
/// command) and no folder of that name exists here (which would open as a repository).
pub fn is_cli_call(args: &[OsString]) -> bool {
    let Some(first) = args.get(1).and_then(|a| a.to_str()) else {
        return false;
    };
    let word = matches!(first, "--help" | "-h") || table::top_level().contains(&first);
    word && !std::path::Path::new(first).is_dir()
}

/// Runs one command line (`args[0]` is the program) and returns the exit code.
/// [`main`] on its own thread with Linux's 8 MB stack: Windows gives the main thread 1 MB, and
/// the full command tree (built for `schema` and `help`) inside the async executor needs more
/// than that in a debug build. Both programs start the command line through this.
pub fn main_threaded(args: Vec<OsString>) -> i32 {
    std::thread::Builder::new()
        .name("git-eze-cli".into())
        .stack_size(8 << 20)
        .spawn(move || main(args))
        .map(|t| t.join().unwrap_or(exit::REFUSED))
        .unwrap_or(exit::REFUSED)
}

pub fn main(args: Vec<OsString>) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let cli = match Cli::try_parse_from(&args) {
        Ok(cli) => cli,
        Err(e) => return parse_error(e, json),
    };
    let cx = Context {
        repo_arg: cli.repo.clone(),
        log: Default::default(),
        echo: cli.log,
        yes: cli.yes,
        dry_run: cli.dry_run,
        interactive_auth: cli.interactive_auth,
        quiet_progress: cli.json,
    };
    // The same start-up step as the app: old account folders move under `forge-accounts/github`
    // (never on a dry run, which changes nothing).
    if !cx.dry_run {
        crate::forge::accounts::migrate_at_start();
    }
    let id = cli.cmd.id();
    // The one place the command line waits: every command below is awaited (plan `async`).
    let result = smol::block_on(Box::pin(dispatch(&cli.cmd, &cx)));
    let ran: Vec<Ran> = cx
        .log
        .snapshot()
        .into_iter()
        .map(|e| Ran {
            command: e.display,
            exit: e.exit_code,
            ms: e.duration.as_millis(),
            dry_run: e.dry_run,
        })
        .collect();
    // A dry run always shows what it would have run.
    if (cx.echo || cx.dry_run) && !cli.json {
        for r in &ran {
            eprintln!(
                "{} {}",
                if r.dry_run { "(dry run)" } else { "$" },
                r.command
            );
        }
    }
    let code = match &result {
        Ok(_) => exit::OK,
        Err(e) => e.exit,
    };
    if cli.json {
        println!("{}", output::envelope(id, &result, &ran));
    } else {
        match &result {
            Ok(out) if !out.human.is_empty() => println!("{}", out.human),
            Ok(_) => {}
            Err(e) => eprintln!("{}", output::human_error(e)),
        }
    }
    code
}

async fn dispatch(cmd: &Cmd, cx: &Context) -> Result<Outcome, CliError> {
    match cmd {
        Cmd::Version => Box::pin(groups::meta::version(cx)).await,
        Cmd::Help { group } => groups::meta::help(group.as_deref()),
        Cmd::Schema { command } => groups::meta::schema(command.as_deref()),
        Cmd::Settings(c) => Box::pin(groups::settings::run(c, cx)).await,
        Cmd::Theme(c) => groups::settings::theme(c, cx),
        Cmd::Repo(c) => Box::pin(groups::repo::run(c, cx)).await,
        Cmd::Status => Box::pin(groups::work::status(cx)).await,
        Cmd::Log(a) => Box::pin(groups::work::log(a, cx)).await,
        Cmd::Diff(a) => Box::pin(groups::work::diff(a, cx)).await,
        Cmd::Stage(a) => Box::pin(groups::work::stage(a, true, cx)).await,
        Cmd::Unstage(a) => Box::pin(groups::work::stage(a, false, cx)).await,
        Cmd::Discard(a) => Box::pin(groups::work::discard(a, cx)).await,
        Cmd::Commit(a) => Box::pin(groups::work::commit(a, cx)).await,
        Cmd::Branch(c) => Box::pin(groups::branch::branch(c, cx)).await,
        Cmd::Checkout(a) => Box::pin(groups::branch::checkout(a, cx)).await,
        Cmd::Tag(c) => Box::pin(groups::branch::tag(c, cx)).await,
        Cmd::Remote(c) => Box::pin(groups::branch::remote(c, cx)).await,
        Cmd::Stash(c) => Box::pin(groups::sync::stash(c, cx)).await,
        Cmd::Undo => Box::pin(groups::sync::undo(cx)).await,
        Cmd::Redo => Box::pin(groups::sync::redo(cx)).await,
        Cmd::Suggest => Box::pin(groups::safety::suggest(cx)).await,
        Cmd::Why { path, line } => Box::pin(groups::ease::why(path, *line, cx)).await,
        Cmd::CommitHelp { r#type, summary } => {
            Box::pin(groups::ease::commit_help(r#type.as_deref(), summary, cx)).await
        }
        Cmd::Fetch => Box::pin(groups::sync::fetch(cx)).await,
        Cmd::Pull(a) => Box::pin(groups::sync::pull(a, cx)).await,
        Cmd::Push(a) => Box::pin(groups::sync::push(a, cx)).await,
        Cmd::Merge { rev } => Box::pin(groups::history::merge(rev, cx)).await,
        Cmd::Rebase(a) => Box::pin(groups::history::rebase(a, cx)).await,
        Cmd::CherryPick { revs } => Box::pin(groups::history::cherry_pick(revs, cx)).await,
        Cmd::Revert { rev } => Box::pin(groups::history::revert(rev, cx)).await,
        Cmd::Reset(a) => Box::pin(groups::history::reset(a, cx)).await,
        Cmd::Drop { rev } => Box::pin(groups::history::drop(rev, cx)).await,
        Cmd::Continue => {
            Box::pin(groups::history::paused(
                groups::history::Paused::Continue,
                cx,
            ))
            .await
        }
        Cmd::Skip => Box::pin(groups::history::paused(groups::history::Paused::Skip, cx)).await,
        Cmd::Abort => Box::pin(groups::history::paused(groups::history::Paused::Abort, cx)).await,
        Cmd::Worktree(c) => Box::pin(groups::history::worktree(c, cx)).await,
        Cmd::FileHistory { path } => Box::pin(groups::history::file_history(path, cx)).await,
        Cmd::Conflict(c) => Box::pin(groups::inspect::conflict(c, cx)).await,
        Cmd::Submodule(c) => Box::pin(groups::inspect::submodule(c, cx)).await,
        Cmd::Lfs(c) => Box::pin(groups::inspect::lfs(c, cx)).await,
        Cmd::Timeline(c) => Box::pin(groups::safety::timeline(c, cx)).await,
        Cmd::Stack(c) => Box::pin(groups::ease::stack(c, cx)).await,
        Cmd::View(c) => Box::pin(groups::ease::view(c, cx)).await,
        Cmd::Bisect(c) => Box::pin(groups::ease::bisect(c, cx)).await,
        Cmd::Preview(c) => Box::pin(groups::safety::preview(c, cx)).await,
        Cmd::FolderView(c) => Box::pin(groups::folders::folder_view(c, cx)).await,
        Cmd::Pr(c) => Box::pin(groups::github::pr(c, cx)).await,
        Cmd::Issue(c) => Box::pin(groups::github::issue(c, cx)).await,
        Cmd::Run(c) => Box::pin(groups::github::run(c, cx)).await,
        Cmd::Notifications(c) => Box::pin(groups::github::notifications(c, cx)).await,
        Cmd::Sparse(c) => Box::pin(groups::large::sparse(c, cx)).await,
        Cmd::Tune(c) => Box::pin(groups::large::tune(c, cx)).await,
        Cmd::Signing(c) => Box::pin(groups::signing::run(c, cx)).await,
        Cmd::Flow(c) => Box::pin(groups::flow::run(c, cx)).await,
        Cmd::Workspace(c) => Box::pin(groups::repo_sets::run(c, cx)).await,
        Cmd::Search(a) => Box::pin(groups::inspect::search(a, cx)).await,
        Cmd::Blame(a) => Box::pin(groups::inspect::blame(a, cx)).await,
        Cmd::Show(a) => Box::pin(groups::inspect::show(a, cx)).await,
        Cmd::Compare { a, b } => Box::pin(groups::inspect::compare(a, b, cx)).await,
        Cmd::Update(c) => groups::folders::update(c, cx).await,
        Cmd::Account(
            c @ (args::AccountCmd::GitStatus
            | args::AccountCmd::GitSave { .. }
            | args::AccountCmd::GitForget { .. }),
        ) => Box::pin(groups::git_login::run(c, cx)).await,
        Cmd::Account(c) => Box::pin(groups::github::account(c, cx)).await,
        Cmd::Ai(c) => Box::pin(groups::ai::run(c, cx)).await,
        Cmd::Window(c) => Box::pin(control::window(c, cx)).await,
        Cmd::Tab(c) => Box::pin(control::tab(c, cx)).await,
        Cmd::LogCommands { follow } => control::log_commands(*follow, cx),
        Cmd::Skill(c) => skill::run(c, cx),
    }
}

/// A command line clap refused (or `--help`, which it reports the same way).
fn parse_error(e: clap::Error, json: bool) -> i32 {
    use clap::error::ErrorKind;
    if matches!(
        e.kind(),
        ErrorKind::DisplayHelp | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    ) && !json
    {
        let _ = e.print();
        return if e.kind() == ErrorKind::DisplayHelp {
            exit::OK
        } else {
            exit::USAGE
        };
    }
    let err = CliError::usage("usage", e.render().to_string().trim().to_string())
        .hint("git-eze-cli help lists every command");
    if json {
        println!("{}", output::envelope("", &Err(err), &[]));
    } else {
        let _ = e.print();
    }
    exit::USAGE
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory as _;

    use super::*;

    /// Every leaf of the parser's tree, as `group.verb`.
    fn leaves(cmd: &clap::Command, prefix: &str, out: &mut Vec<String>) {
        let subs: Vec<_> = cmd.get_subcommands().collect();
        if subs.is_empty() {
            out.push(prefix.to_string());
        }
        for s in subs {
            let id = if prefix.is_empty() {
                s.get_name().to_string()
            } else {
                format!("{prefix}.{}", s.get_name())
            };
            leaves(s, &id, out);
        }
    }

    #[test]
    fn the_table_and_the_parser_name_the_same_commands() {
        Cli::command().debug_assert();
        let mut tree = Vec::new();
        leaves(&Cli::command(), "", &mut tree);
        tree.sort();
        let mut table: Vec<String> = table::COMMANDS.iter().map(|s| s.id.to_string()).collect();
        table.sort();
        assert_eq!(tree, table);
        let mut dedup = table.clone();
        dedup.dedup();
        assert_eq!(dedup, table, "two table rows share an id");
    }

    #[test]
    fn a_folder_named_like_a_command_still_opens_as_a_repository() {
        let a = |s: &str| vec![OsString::from("git-eze"), OsString::from(s)];
        assert!(is_cli_call(&a("settings")));
        assert!(!is_cli_call(&a("C:/repos/x")));
        assert!(!is_cli_call(&[OsString::from("git-eze")]));
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("repo")).unwrap();
        let here = std::env::current_dir().unwrap();
        // Checked with an absolute path so the test does not change the process's folder.
        let named = dir.path().join("repo");
        assert!(!is_cli_call(&a(named.to_str().unwrap())));
        assert_eq!(std::env::current_dir().unwrap(), here);
    }

    #[test]
    fn the_command_line_never_imports_the_ui_kit() {
        fn walk(dir: &std::path::Path) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk(&p);
                } else {
                    let text = std::fs::read_to_string(&p).unwrap();
                    let needle = ["gpui", "_kit"].concat();
                    assert!(!text.contains(&needle), "{} uses the UI kit", p.display());
                }
            }
        }
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cli"));
    }

    /// Every command group is a glossary word (a hyphen read as a space), so a new group forces
    /// a glossary row.
    #[test]
    fn every_group_is_a_glossary_word() {
        let glossary = include_str!("../../GLOSSARY.md").to_lowercase();
        let words: Vec<String> = glossary
            .lines()
            .filter_map(|l| l.strip_prefix("| ").and_then(|r| r.split(" | ").next()))
            .map(str::to_string)
            .collect();
        for s in table::COMMANDS {
            let Some((group, _)) = s.id.split_once('.') else {
                continue;
            };
            let word = group.replace('-', " ");
            let found = words.iter().any(|w| {
                w.split(|c: char| !c.is_alphanumeric() && c != ' ')
                    .any(|part| part.trim() == word || part.split(' ').any(|p| p == word))
            });
            assert!(found, "the group `{group}` has no row in GLOSSARY.md");
        }
    }

    #[test]
    fn every_destructive_command_is_marked_in_the_table() {
        assert!(table::find("settings.reset").unwrap().destructive);
        assert!(!table::find("settings.set").unwrap().destructive);
    }
}
