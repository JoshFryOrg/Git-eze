//! Discovery: `version`, `help`, `schema`. Printed from `table::COMMANDS` and the argument
//! parser's own tree, so they cannot drift from what the program accepts.

use clap::CommandFactory as _;
use serde_json::{Value, json};

use crate::cli::args::Cli;
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome, SCHEMA};
use crate::cli::table::{self, COMMANDS, Spec};
use crate::git::{Mode, Runner};

pub async fn version(cx: &Context) -> Result<Outcome, CliError> {
    let settings = cx.settings().map(|(_, s)| s).unwrap_or_default();
    let tool = async |program: std::path::PathBuf| -> Value {
        let r = Runner::new(program, std::env::temp_dir(), cx.log.clone());
        r.run_async(["--version"], Mode::Background)
            .await
            .ok()
            .and_then(|out| {
                String::from_utf8_lossy(&out)
                    .lines()
                    .next()
                    .map(|l| l.trim().to_string())
            })
            .map_or(Value::Null, Value::String)
    };
    let josh = match crate::josh::locate() {
        Some(p) => crate::josh::Josh::new(p, cx.log.clone())
            .version()
            .await
            .ok(),
        None => None,
    };
    let data = json!({
        "app": env!("CARGO_PKG_VERSION"),
        "cli_schema": SCHEMA,
        "git": tool(settings.git()).await,
        "gh": tool(settings.gh()).await,
        "josh": josh,
    });
    let human = format!(
        "git-eze {} ({SCHEMA})\ngit: {}\ngh: {}\njosh: {}",
        env!("CARGO_PKG_VERSION"),
        crate::cli::output::plain(&data["git"]),
        crate::cli::output::plain(&data["gh"]),
        crate::cli::output::plain(&data["josh"]),
    );
    Ok(Outcome::new(data, human))
}

pub fn help(group: Option<&str>) -> Result<Outcome, CliError> {
    let picked: Vec<&Spec> = match group {
        None => COMMANDS.iter().collect(),
        Some(g) => {
            let list: Vec<&Spec> = COMMANDS
                .iter()
                .filter(|s| s.id == g || s.id.starts_with(&format!("{g}.")))
                .collect();
            if list.is_empty() {
                return Err(
                    CliError::usage("unknown_group", format!("no group is called {g:?}"))
                        .hint(format!("groups: {}", table::top_level().join(", "))),
                );
            }
            list
        }
    };
    let width = picked.iter().map(|s| s.id.len()).max().unwrap_or(0);
    let mut human =
        String::from("usage: git-eze-cli <group> <verb> [args] [--json] [--repo <path>]\n\n");
    for s in &picked {
        human.push_str(&format!(
            "  {:width$}  {}{}\n",
            s.id.replace('.', " "),
            s.summary,
            if s.destructive { " (needs --yes)" } else { "" },
        ));
    }
    human.push_str("\nMachine-readable: git-eze-cli schema --json");
    Ok(Outcome::new(json!({ "commands": picked }), human))
}

/// The parser's arguments for one command: name, help, required, flag or positional.
pub(crate) fn args_of(id: &str) -> Vec<Value> {
    let root = Cli::command();
    let mut cmd = &root;
    for part in id.split('.') {
        match cmd.find_subcommand(part) {
            Some(c) => cmd = c,
            None => return Vec::new(),
        }
    }
    cmd.get_arguments()
        .filter(|a| !a.is_global_set() && a.get_id() != "help")
        .map(arg_json)
        .collect()
}

fn arg_json(a: &clap::Arg) -> Value {
    let values: Vec<String> = a
        .get_possible_values()
        .iter()
        .map(|v| v.get_name().to_string())
        .collect();
    json!({
        "name": a.get_id().as_str(),
        "flag": a.get_long().map(|l| format!("--{l}")),
        "positional": a.is_positional(),
        "required": a.is_required_set(),
        "takes_value": a.get_action().takes_values(),
        "values": if values.is_empty() { Value::Null } else { json!(values) },
        "help": a.get_help().map(|h| h.to_string()),
    })
}

pub fn schema(only: Option<&str>) -> Result<Outcome, CliError> {
    let specs: Vec<&Spec> = match only {
        None => COMMANDS.iter().collect(),
        Some(id) => vec![table::find(id).ok_or_else(|| {
            CliError::usage("unknown_command", format!("no command is called {id:?}"))
                .hint("git-eze-cli help lists them")
        })?],
    };
    let commands: Vec<Value> = specs
        .iter()
        .map(|s| {
            let mut v = serde_json::to_value(s).unwrap_or(Value::Null);
            v["args"] = json!(args_of(s.id));
            v
        })
        .collect();
    let root = Cli::command();
    let global: Vec<Value> = root
        .get_arguments()
        .filter(|a| a.is_global_set())
        .map(arg_json)
        .collect();
    let codes: Vec<Value> = exit::ALL
        .iter()
        .map(|(code, name, meaning)| json!({"code": code, "name": name, "meaning": meaning}))
        .collect();
    let data = json!({
        "schema": SCHEMA,
        "envelope": {
            "ok": "{schema, command, ok: true, data, commands: [{command, exit, ms, dry_run}]}",
            "error": "{schema, command, ok: false, error: {code, message, stderr?, hint?}, data?, commands}",
            "compat": "fields may be added; a rename or removal bumps the schema version",
        },
        "global_args": global,
        "exit_codes": codes,
        "commands": commands,
    });
    let human = serde_json::to_string_pretty(&data).unwrap_or_default();
    Ok(Outcome::new(data, human))
}
