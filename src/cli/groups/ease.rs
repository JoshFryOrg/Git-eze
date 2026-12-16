//! Everyday ease (N2): stacked branches (`stack ...`), saved views (`view ...`), commit message
//! help (`commit-help`), "what happened here?" (`why`) and the guided bisect (`bisect ...`), each
//! the same typed function the app calls.

use serde_json::{Value, json};

use crate::cli::args::StackCmd;
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::git::stack::{self, Stack};

fn stack_json(s: &Stack) -> Value {
    json!({"base": s.base, "branches": s.branches})
}

fn not_in_stack(branch: &str) -> CliError {
    CliError::new(
        exit::NOT_FOUND,
        "no_stack",
        format!("{branch} is in no stack here (see `stack list`, `stack mark`)"),
    )
}

/// The base a new stack grows from when none is given: `main`, else `master`.
fn default_base(repo: &crate::git::repo::Repo) -> Option<String> {
    ["main", "master"]
        .into_iter()
        .find(|b| {
            repo.git
                .run(
                    [
                        "rev-parse",
                        "--verify",
                        "--quiet",
                        &format!("refs/heads/{b}"),
                    ],
                    crate::git::Mode::Background,
                )
                .is_ok()
        })
        .map(str::to_string)
}

pub fn stack(cmd: &StackCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (file, mut settings) = cx.settings()?;
    let repo = cx.repo(&settings)?;
    let stacks = settings.repo(&repo.root).stacks;
    let find = |b: &str| {
        stacks
            .iter()
            .find(|s| s.holds(b))
            .cloned()
            .ok_or_else(|| not_in_stack(b))
    };
    match cmd {
        StackCmd::List => {
            let human = stacks
                .iter()
                .map(|s| format!("{} → {}", s.base, s.branches.join(" → ")))
                .collect::<Vec<_>>()
                .join("\n");
            let rows: Vec<Value> = stacks.iter().map(stack_json).collect();
            Ok(Outcome::new(json!({ "stacks": rows }), human))
        }
        StackCmd::Mark { top, base } => {
            crate::cli::groups::history::commit_of(&repo, top)?;
            let base = match base.clone().or_else(|| default_base(&repo)) {
                Some(b) => b,
                None => {
                    return Err(CliError::usage(
                        "missing_base",
                        "no main or master branch: pass --base",
                    ));
                }
            };
            let st = repo
                .detect_stack(&base, top)
                .map_err(CliError::git)?
                .ok_or_else(|| {
                    CliError::new(
                        exit::PRECONDITION,
                        "not_a_chain",
                        format!(
                            "the branches from {base} to {top} are not one on top of the other"
                        ),
                    )
                })?;
            let data = json!({"stack": stack_json(&st), "dry_run": cx.dry_run});
            let human = format!("stack: {} → {}", st.base, st.branches.join(" → "));
            settings.update_repo(&repo.root, |p| {
                p.stacks.retain(|o| !st.branches.iter().any(|b| o.holds(b)));
                p.stacks.push(st);
            });
            crate::cli::groups::repo::save(cx, &file, &settings)?;
            Ok(Outcome::new(data, human))
        }
        StackCmd::Forget { branch } => {
            find(branch)?;
            settings.update_repo(&repo.root, |p| p.stacks.retain(|o| !o.holds(branch)));
            crate::cli::groups::repo::save(cx, &file, &settings)?;
            Ok(Outcome::new(
                json!({"forgotten": branch, "dry_run": cx.dry_run}),
                format!("forgot the stack holding {branch}"),
            ))
        }
        StackCmd::Rebase { branch } => {
            let st = find(branch)?;
            let data = json!({"stack": stack_json(&st), "dry_run": cx.dry_run});
            cx.confirm(
                format!(
                    "this rewrites {} (each is backed up first)",
                    st.branches.join(", ")
                ),
                data.clone(),
            )?;
            repo.rebase_stack(&st)
                .map_err(|e| crate::cli::groups::sync::conflict_or(&repo, e))?;
            Ok(Outcome::new(
                data,
                format!("rebased {} onto {}", st.branches.join(", "), st.base),
            ))
        }
        StackCmd::Push { branch, remote } => {
            let st = find(branch)?;
            let data = json!({"stack": stack_json(&st), "remote": remote, "dry_run": cx.dry_run});
            cx.confirm(
                format!(
                    "this replaces {} on {remote} (with a lease)",
                    st.branches.join(", ")
                ),
                data.clone(),
            )?;
            repo.push_stack(&st, remote).map_err(CliError::git)?;
            Ok(Outcome::new(
                data,
                format!("pushed {}", st.branches.join(", ")),
            ))
        }
        StackCmd::Pr { branch } => {
            let st = find(branch)?;
            let (forge, _, _) = crate::cli::groups::github::open_forge(cx)?;
            stack_pr_with(forge.as_ref(), &st)
        }
    }
}

/// `stack pr` against a ready forge (a fake in tests).
pub fn stack_pr_with(forge: &dyn crate::forge::Forge, st: &Stack) -> Result<Outcome, CliError> {
    let opened = stack::open_change_requests(forge, st).map_err(CliError::git)?;
    let rows: Vec<Value> = opened
        .iter()
        .map(|o| match o {
            stack::Opened::Created { head, base, url } => {
                json!({"head": head, "base": base, "url": url, "created": true})
            }
            stack::Opened::Existing { head, number } => {
                json!({"head": head, "number": number, "created": false})
            }
        })
        .collect();
    let human = opened
        .iter()
        .map(|o| match o {
            stack::Opened::Created { head, url, .. } => format!("{head}: {url}"),
            stack::Opened::Existing { head, number } => format!("{head}: #{number} (already open)"),
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Outcome::new(json!({ "layers": rows }), human))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::capabilities::Capabilities;
    use crate::forge::fake::FakeForge;

    #[test]
    fn stack_pr_opens_each_layer_on_the_one_below() {
        let f = FakeForge::new(Capabilities::ALL);
        let st = Stack {
            base: "main".into(),
            branches: vec!["a".into(), "b".into()],
        };
        let out = stack_pr_with(&f, &st).unwrap();
        assert_eq!(
            f.calls(),
            ["change_requests", "create a -> main", "create b -> a"]
        );
        assert_eq!(out.data["layers"][1]["base"], "a");
    }
}
