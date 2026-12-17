//! The command line's side of the control channel (`control::client`): window, tab and
//! `repo open` commands, and `log-commands`. Each needs the running app (exit 7 without one).

use std::path::Path;

use serde_json::{Value, json};

use super::args::{TabCmd, WindowCmd};
use super::context::{Context, open_repo, plain_path};
use super::exit;
use super::output::{CliError, Outcome};
use crate::control::{Request, client};

/// Whether the app serving this data folder is running.
pub fn app_running() -> bool {
    crate::app::settings::data_dir().is_some_and(|d| client::running(&d))
}

/// Sends one request to the running app.
pub fn send(request: Request) -> Result<Value, CliError> {
    let data = crate::app::settings::data_dir().ok_or_else(|| {
        CliError::new(
            exit::GUI_NOT_RUNNING,
            "gui_not_running",
            "no data folder could be found",
        )
    })?;
    client::send(&data, request).map_err(|e| match e {
        client::Error::NotRunning => CliError::new(
            exit::GUI_NOT_RUNNING,
            "gui_not_running",
            "Git-eze is not running",
        )
        .hint("start Git-eze (with the same GIT_EZE_DATA_DIR), then run this again"),
        client::Error::Version { server } => CliError::new(
            exit::PRECONDITION,
            "version",
            format!(
                "the running app speaks control protocol {server}, this program {}",
                crate::control::PROTOCOL
            ),
        )
        .hint("restart Git-eze, or use the git-eze-cli installed beside it"),
        client::Error::Refused(r) => {
            let code = if r.code == "not_found" || r.code == "not_a_repo" {
                exit::NOT_FOUND
            } else {
                exit::REFUSED
            };
            CliError::new(code, "refused_by_app", r.message)
        }
        client::Error::Io(e) => CliError::new(exit::REFUSED, "refused", e.to_string()),
    })
}

/// A repository's top folder for the app (canonical, as the app keys its tabs).
async fn top(path: &Path, cx: &Context) -> Result<std::path::PathBuf, CliError> {
    let (_, settings) = cx.settings()?;
    let repo = open_repo(&settings.git(), path, &cx.log).await?;
    let root = std::fs::canonicalize(&repo.root).unwrap_or(repo.root);
    Ok(plain_path(&root))
}

/// Each folder's repository top folder as the app keys its tabs, and the folders that are no
/// longer a repository.
pub async fn repo_tops(
    paths: &[std::path::PathBuf],
    cx: &Context,
) -> (Vec<std::path::PathBuf>, Vec<std::path::PathBuf>) {
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    for p in paths {
        match top(p, cx).await {
            Ok(t) => found.push(t),
            Err(_) => missing.push(p.clone()),
        }
    }
    (found, missing)
}

pub async fn repo_open(path: &Path, cx: &Context) -> Result<Outcome, CliError> {
    let path = top(path, cx).await?;
    let data = send(Request::TabOpen {
        path: path.clone(),
        window: None,
    })?;
    Ok(Outcome::new(data, format!("opened {}", path.display())))
}

/// Prints each command the app runs from now on, as it appears, until interrupted, the output
/// closes, or the app stops (exit 7).
fn follow_commands(json: bool) -> Result<Outcome, CliError> {
    use std::io::Write as _;
    let mut seen = std::collections::HashMap::new();
    fresh(&mut seen, &send(Request::LogCommands)?);
    let mut out = std::io::stdout();
    loop {
        std::thread::sleep(FOLLOW_EVERY);
        for e in fresh(&mut seen, &send(Request::LogCommands)?) {
            let line = if json {
                e.to_string()
            } else {
                format!("$ {}", e["command"].as_str().unwrap_or(""))
            };
            if writeln!(out, "{line}").and_then(|_| out.flush()).is_err() {
                // The reader went away (a closed pipe): stop quietly.
                return Ok(Outcome::new(json!({"following": false}), ""));
            }
        }
    }
}

fn tabs_human(v: &Value) -> String {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|t| {
                    format!(
                        "{} {}{} (window {})",
                        t["id"],
                        t["title"].as_str().unwrap_or(""),
                        if t["active"] == true { " *" } else { "" },
                        t["window"]
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

pub async fn window(cmd: &WindowCmd, cx: &Context) -> Result<Outcome, CliError> {
    match cmd {
        WindowCmd::List => {
            let data = send(Request::WindowList)?;
            let human = data["windows"]
                .as_array()
                .map(|ws| {
                    ws.iter()
                        .map(|w| {
                            format!(
                                "window {}: {}\n{}",
                                w["id"],
                                w["title"].as_str().unwrap_or(""),
                                tabs_human(&w["tabs"])
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default();
            Ok(Outcome::new(data, human))
        }
        WindowCmd::New { path } => {
            let path = match path.as_deref() {
                Some(p) => Some(top(p, cx).await?),
                None => None,
            };
            let data = send(Request::WindowNew { path })?;
            Ok(Outcome::new(data, "window opened"))
        }
        WindowCmd::Focus { id } => Ok(Outcome::new(
            send(Request::WindowFocus { id: *id })?,
            format!("window {id} in front"),
        )),
    }
}

pub async fn tab(cmd: &TabCmd, cx: &Context) -> Result<Outcome, CliError> {
    match cmd {
        TabCmd::List => {
            let data = send(Request::TabList)?;
            let human = tabs_human(&data["tabs"]);
            Ok(Outcome::new(data, human))
        }
        TabCmd::Open { path, window } => {
            let path = top(path, cx).await?;
            let data = send(Request::TabOpen {
                path: path.clone(),
                window: *window,
            })?;
            Ok(Outcome::new(data, format!("opened {}", path.display())))
        }
        TabCmd::Focus { id } => Ok(Outcome::new(
            send(Request::TabFocus { id: *id })?,
            format!("tab {id} in front"),
        )),
        TabCmd::Close { id } => Ok(Outcome::new(
            send(Request::TabClose { id: *id })?,
            format!("tab {id} closed"),
        )),
        TabCmd::Move { id, window, .. } => Ok(Outcome::new(
            send(Request::TabMove {
                id: *id,
                window: *window,
            })?,
            format!("tab {id} moved"),
        )),
    }
}

/// How often `log-commands --follow` asks the app for new commands.
const FOLLOW_EVERY: std::time::Duration = std::time::Duration::from_millis(400);

/// The entries of a `log-commands` answer not yet in `seen`, which counts each tab's entries
/// already shown (keyed by window and tab; a tab's log only grows, and one that shrank was
/// replaced, so it starts over). Pure.
pub fn fresh(seen: &mut std::collections::HashMap<(u64, u64), usize>, data: &Value) -> Vec<Value> {
    let mut by_tab: std::collections::HashMap<(u64, u64), Vec<&Value>> = Default::default();
    let mut order: Vec<(u64, u64)> = Vec::new();
    for e in data["commands"].as_array().into_iter().flatten() {
        let key = (
            e["window"].as_u64().unwrap_or(0),
            e["tab"].as_u64().unwrap_or(0),
        );
        if !order.contains(&key) {
            order.push(key);
        }
        by_tab.entry(key).or_default().push(e);
    }
    let mut out = Vec::new();
    for key in order {
        let entries = &by_tab[&key];
        let shown = seen.entry(key).or_insert(0);
        if entries.len() < *shown {
            *shown = 0;
        }
        out.extend(entries[*shown..].iter().map(|e| (*e).clone()));
        *shown = entries.len();
    }
    out
}

pub fn log_commands(follow: bool, cx: &Context) -> Result<Outcome, CliError> {
    if follow {
        return follow_commands(cx.quiet_progress);
    }
    let data = send(Request::LogCommands)?;
    let human = data["commands"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| format!("$ {}", c["command"].as_str().unwrap_or("")))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    Ok(Outcome::new(json!(data), human))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_entries_are_the_new_ones_of_each_tab() {
        let mut seen = std::collections::HashMap::new();
        let e = |w: u64, t: u64, c: &str| json!({"window": w, "tab": t, "command": c});
        let first = json!({"commands": [e(1, 1, "a"), e(1, 2, "b")]});
        assert_eq!(fresh(&mut seen, &first).len(), 2);
        assert!(fresh(&mut seen, &first).is_empty(), "nothing new");
        let more = json!({"commands": [e(1, 1, "a"), e(1, 1, "c"), e(1, 2, "b"), e(2, 3, "d")]});
        let new: Vec<String> = fresh(&mut seen, &more)
            .iter()
            .map(|v| v["command"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(new, ["c", "d"]);
        // A tab whose log shrank was replaced: its entries are new again.
        let replaced = json!({"commands": [e(1, 1, "x")]});
        assert_eq!(fresh(&mut seen, &replaced)[0]["command"], "x");
    }
}
