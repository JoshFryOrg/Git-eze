//! AI assistance from the command line: the same `ai::ready` resolution, privacy filter and
//! task functions the app's buttons use. Sending needs `--yes`: without it the command stops
//! (exit 3) with exactly what would be sent, the command line's form of the preview.

use serde_json::{Value, json};

use crate::ai::context::Limits;
use crate::ai::tasks::{commit_message, conflict_hunks};
use crate::ai::{self, AiError, ErrorKind, Provider};
use crate::cli::args::AiCmd;
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};

pub async fn run(cmd: &AiCmd, cx: &Context) -> Result<Outcome, CliError> {
    match cmd {
        AiCmd::Status => status(cx).await,
        AiCmd::KeySet { model } => super::ai_key::set(model.as_deref(), cx).await,
        AiCmd::CommitSplit => super::ai_split::plan(cx).await,
        AiCmd::CommitSplitApply { plan } => super::ai_split::apply(plan, cx).await,
        AiCmd::KeyRemove => super::ai_key::remove(cx).await,
        AiCmd::CommitMessage { draft } => {
            let (settings, repo) = cx.open().await?;
            let prefs = settings.repo(&repo.root).ai;
            let conventional = ai::conventional(&settings.ai, &prefs);
            let input = commit_message::gather(
                &repo,
                &Limits::default(),
                conventional,
                draft.as_deref().unwrap_or(""),
            )
            .await
            .map_err(CliError::git)?;
            if input.staged.files.is_empty() {
                return Err(CliError::new(
                    exit::PRECONDITION,
                    "nothing_staged",
                    "nothing staged that can be sent",
                )
                .with_data(json!({"skipped": input.staged.skipped})));
            }
            // Found and signed in before the preview, so --yes is never asked for in vain.
            let ready = ai::ready(&settings, Some(&repo.root), &cx.log)
                .await
                .map_err(ai_error)?;
            commit_message_with(&ready, &input, cx).await
        }
        AiCmd::Conflict { path, save } => {
            let (settings, repo) = cx.open().await?;
            let c = repo.conflict(path).await.map_err(|e| {
                CliError::new(exit::NOT_FOUND, "not_in_conflict", e.to_string())
                    .hint("`git-eze-cli conflict list` names the files in conflict")
            })?;
            let input = conflict_hunks::gather(path, &c).map_err(|k| {
                CliError::new(
                    exit::PRECONDITION,
                    "not_sent",
                    format!("{path} cannot be sent"),
                )
                .with_data(json!({"skipped": [k]}))
            })?;
            let ready = ai::ready(&settings, Some(&repo.root), &cx.log)
                .await
                .map_err(ai_error)?;
            conflict_with(&ready, &repo, &input, *save, cx).await
        }
        other => others(other, cx).await,
    }
}

/// Who gets what is sent, in the question asked before it goes; a hosted service also charges.
fn receiver(ready: &ai::Ready) -> String {
    match ready.provider.service() {
        Some(service) => format!("{0} (charged to your {0} account)", service.company),
        None => ready.provider.profile().name.clone(),
    }
}

/// Sends one request after the command line's preview: `--dry-run` answers `data` and sends
/// nothing; without `--yes` it stops (exit 3) saying `what`; otherwise the answer's JSON comes
/// back, with the cost added to `extra` for API-key sign-ins (D6).
pub(crate) async fn send(
    ready: &ai::Ready,
    req: &ai::Request,
    what: String,
    data: Value,
    cx: &Context,
) -> Result<Option<(Value, Option<f64>)>, CliError> {
    if cx.dry_run {
        return Ok(None);
    }
    cx.confirm(format!("this sends {what} to {}", receiver(ready)), data)?;
    let out = ready
        .provider
        .run(req, &mut |_| {}, &crate::git::runner::Progress::default())
        .await
        .map_err(ai_error)?;
    let cost = ready
        .sign_in
        .bills_by_key()
        .then_some(out.cost_usd)
        .flatten();
    Ok(Some((out.json, cost)))
}

/// A dry run's answer: what would be sent.
pub(super) fn dry(mut data: Value) -> Outcome {
    data["dry_run"] = json!(true);
    Outcome::new(data, "dry run: nothing was sent")
}

pub(super) fn with_cost(mut d: Value, cost: Option<f64>) -> Value {
    if let Some(c) = cost {
        d["cost_usd"] = json!(c);
    }
    d
}

/// Files a prepared diff sends and holds back, for the preview's `data` and words.
pub(super) fn diff_preview(p: &crate::ai::context::Prepared) -> (String, Value) {
    let names: Vec<&str> = p.files.iter().map(|f| f.path.as_str()).collect();
    let mut what = format!(
        "{} file(s) ({} bytes): {}",
        names.len(),
        p.bytes(),
        names.join(", ")
    );
    if !p.skipped.is_empty() {
        let held: Vec<&str> = p.skipped.iter().map(|s| s.path.as_str()).collect();
        what.push_str(&format!("; held back: {}", held.join(", ")));
    }
    (
        what,
        json!({"files": p.files, "skipped": p.skipped, "bytes": p.bytes()}),
    )
}

async fn others(cmd: &AiCmd, cx: &Context) -> Result<Outcome, CliError> {
    use crate::ai::tasks::{
        branch_name, explain_diff, explain_error, pr_text, range_summary, rebase_plan, review,
        stash_message,
    };
    let (settings, repo) = cx.open().await?;
    let ready = async || {
        ai::ready(&settings, Some(&repo.root), &cx.log)
            .await
            .map_err(ai_error)
    };
    let limits = Limits::default();
    match cmd {
        AiCmd::ExplainError {
            command,
            stderr,
            exit,
        } => {
            let input = explain_error::Input {
                command: command.clone(),
                exit_code: *exit,
                stderr: stderr.clone(),
                branch: None,
                in_progress: None,
            };
            let data =
                json!({"sends": ["command", "stderr"], "bytes": stderr.len() + command.len()});
            let ready = ready().await?;
            let req = explain_error::request(&input);
            let Some((v, cost)) = send(
                &ready,
                &req,
                "the command line and its error text".into(),
                data.clone(),
                cx,
            )
            .await?
            else {
                return Ok(dry(data));
            };
            let e = explain_error::parse(&v).map_err(ai_error)?;
            let d = json!({"explanation": e.explanation, "steps": e.steps, "command": e.command});
            Ok(Outcome::new(with_cost(d, cost), e.text()))
        }
        AiCmd::PrText { base, head } => {
            let base = base
                .clone()
                .or_else(|| settings.default_pr_base.clone())
                .unwrap_or_else(|| "main".into());
            crate::cli::groups::work::check_rev(&base)?;
            crate::cli::groups::work::check_rev(head)?;
            let input = pr_text::gather(&repo, &base, head, &limits)
                .await
                .map_err(CliError::git)?;
            let (what, data) = diff_preview(&input.diff);
            let ready = ready().await?;
            let Some((v, cost)) = send(
                &ready,
                &pr_text::request(&input),
                format!("the commit messages and {what}"),
                data.clone(),
                cx,
            )
            .await?
            else {
                return Ok(dry(data));
            };
            let p = pr_text::parse(&v).map_err(ai_error)?;
            let human = format!(
                "{}

{}",
                p.title, p.body
            );
            Ok(Outcome::new(
                with_cost(json!({"title": p.title, "body": p.body}), cost),
                human,
            ))
        }
        AiCmd::Explain { rev } => {
            crate::cli::groups::work::check_rev(rev)?;
            let input = explain_diff::gather(&repo, rev, &limits)
                .await
                .map_err(CliError::git)?;
            let (what, data) = diff_preview(&input.diff);
            let ready = ready().await?;
            let Some((v, cost)) = send(
                &ready,
                &explain_diff::request(&input),
                format!("the commit message and {what}"),
                data.clone(),
                cx,
            )
            .await?
            else {
                return Ok(dry(data));
            };
            let e = explain_diff::parse(&v).map_err(ai_error)?;
            Ok(Outcome::new(
                with_cost(json!({"summary": e.summary, "points": e.points}), cost),
                e.text(),
            ))
        }
        AiCmd::Summarize { range } => {
            crate::cli::groups::work::check_rev(range)?;
            let commits = crate::ai::context::messages(&repo, range, 200)
                .await
                .map_err(CliError::git)?;
            let data = json!({"sends": "commit messages", "bytes": commits.len()});
            let ready = ready().await?;
            let Some((v, cost)) = send(
                &ready,
                &range_summary::request(range, &commits),
                format!("the commit messages of {range} ({} bytes)", commits.len()),
                data.clone(),
                cx,
            )
            .await?
            else {
                return Ok(dry(data));
            };
            let s = range_summary::parse(&v).map_err(ai_error)?;
            let md = range_summary::markdown(&s);
            let d = json!({
                "sections": s.iter().map(|x| json!({"title": x.title, "items": x.items})).collect::<Vec<_>>(),
                "markdown": md,
            });
            Ok(Outcome::new(with_cost(d, cost), md))
        }
        AiCmd::BranchName { description } => {
            let prefixes = branch_name::prefixes(&branch_name::local_branches(&repo).await);
            let data = json!({"sends": ["description", "branch prefixes"], "prefixes": prefixes});
            let ready = ready().await?;
            let Some((v, cost)) = send(
                &ready,
                &branch_name::request(description, &prefixes),
                "your description and the branch prefixes".into(),
                data.clone(),
                cx,
            )
            .await?
            else {
                return Ok(dry(data));
            };
            let names = branch_name::valid(&repo, branch_name::parse(&v).map_err(ai_error)?).await;
            let human = names.join(
                "
",
            );
            Ok(Outcome::new(
                with_cost(json!({"names": names}), cost),
                human,
            ))
        }
        AiCmd::StashMessage => {
            let diff = stash_message::gather(&repo).await.map_err(CliError::git)?;
            let (what, data) = diff_preview(&diff);
            let ready = ready().await?;
            let Some((v, cost)) = send(
                &ready,
                &stash_message::request(&diff),
                what,
                data.clone(),
                cx,
            )
            .await?
            else {
                return Ok(dry(data));
            };
            let m = stash_message::parse(&v).map_err(ai_error)?;
            Ok(Outcome::new(with_cost(json!({"message": m}), cost), m))
        }
        AiCmd::RebasePlan { base } => {
            crate::cli::groups::work::check_rev(base)?;
            let commits = rebase_plan::gather(&repo, base)
                .await
                .map_err(CliError::git)?;
            if commits.is_empty() {
                return Err(CliError::new(
                    exit::PRECONDITION,
                    "nothing_to_rebase",
                    format!("no commits after {base}"),
                ));
            }
            let data =
                json!({"sends": "commit subjects and file counts", "commits": commits.len()});
            let ready = ready().await?;
            let Some((v, cost)) = send(
                &ready,
                &rebase_plan::request(&commits),
                format!("the subjects of {} commit(s)", commits.len()),
                data.clone(),
                cx,
            )
            .await?
            else {
                return Ok(dry(data));
            };
            let steps = rebase_plan::parse(&v, &commits).map_err(ai_error)?;
            let todo = rebase_plan::todo(&steps, &commits);
            let d = json!({
                "steps": steps.iter().map(|s| json!({
                    "id": s.id,
                    "action": format!("{:?}", s.action).to_lowercase(),
                    "message": s.message,
                    "drop_suggested": s.drop_suggested,
                    "reason": s.reason,
                })).collect::<Vec<_>>(),
                "todo": todo,
            });
            Ok(Outcome::new(with_cost(d, cost), todo))
        }
        AiCmd::Review => {
            let p = context_staged(&repo, &limits).await?;
            let (what, data) = diff_preview(&p);
            let ready = ready().await?;
            let Some((v, cost)) =
                send(&ready, &review::request(&p.text), what, data.clone(), cx).await?
            else {
                return Ok(dry(data));
            };
            let sent: Vec<String> = p.files.iter().map(|f| f.path.clone()).collect();
            let f = review::parse(&v, &sent).map_err(ai_error)?;
            let human = if f.is_empty() {
                "no findings".to_string()
            } else {
                f.iter()
                    .map(|x| {
                        format!(
                            "{}{} [{}] {}",
                            x.path,
                            x.line.map(|l| format!(":{l}")).unwrap_or_default(),
                            x.severity,
                            x.message
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(
                        "
",
                    )
            };
            Ok(Outcome::new(with_cost(json!({"findings": f}), cost), human))
        }
        _ => unreachable!("handled in run"),
    }
}

async fn context_staged(
    repo: &crate::git::repo::Repo,
    limits: &Limits,
) -> Result<crate::ai::context::Prepared, CliError> {
    let p = crate::ai::context::filter(
        crate::ai::context::staged(repo)
            .await
            .map_err(CliError::git)?,
        limits,
    );
    if p.files.is_empty() {
        return Err(CliError::new(
            exit::PRECONDITION,
            "nothing_staged",
            "nothing staged that can be sent",
        )
        .with_data(json!({"skipped": p.skipped})));
    }
    Ok(p)
}

pub(crate) async fn conflict_with(
    ready: &ai::Ready,
    repo: &crate::git::repo::Repo,
    input: &conflict_hunks::Input,
    save: bool,
    cx: &Context,
) -> Result<Outcome, CliError> {
    let data = json!({
        "profile": ready.provider.profile().name,
        "files": input.prepared.files,
        "bytes": input.prepared.bytes(),
        "conflicts": input.doc.conflicts(),
    });
    if cx.dry_run {
        let mut d = data;
        d["dry_run"] = json!(true);
        return Ok(Outcome::new(d, "dry run: nothing was sent"));
    }
    cx.confirm(
        format!(
            "this sends the {} conflict(s) of {} and the lines around them to {}",
            input.doc.conflicts(),
            input.path,
            receiver(ready)
        ),
        data,
    )?;
    let out = ready
        .provider
        .run(
            &conflict_hunks::request(input),
            &mut |_| {},
            &crate::git::runner::Progress::default(),
        )
        .await
        .map_err(ai_error)?;
    let sug = conflict_hunks::parse(&out.json, input.doc.conflicts()).map_err(ai_error)?;
    let all: Vec<usize> = sug.iter().map(|s| s.index).collect();
    let bytes = conflict_hunks::apply(&input.doc, &sug, &all);
    let left = input.doc.conflicts() - sug.len();
    if save {
        repo.save_resolution(&input.path, &bytes, false)
            .await
            .map_err(CliError::git)?;
    }
    let human = sug
        .iter()
        .map(|s| {
            format!(
                "conflict {}{}:\n{}",
                s.index + 1,
                if s.low { " (unsure)" } else { "" },
                s.text
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut d = json!({
        "path": input.path,
        "suggestions": sug.iter().map(|s| json!({
            "index": s.index,
            "resolution": s.text,
            "low_confidence": s.low,
            "explanation": s.explanation,
        })).collect::<Vec<_>>(),
        "saved": save,
        "conflicts_left": left,
    });
    if ready.sign_in.bills_by_key() {
        d["cost_usd"] = json!(out.cost_usd);
    }
    Ok(Outcome::new(d, human))
}

/// What would be sent, as `data`.
fn preview(input: &commit_message::Input, profile: &str) -> Value {
    json!({
        "profile": profile,
        "files": input.staged.files,
        "skipped": input.staged.skipped,
        "bytes": input.staged.bytes(),
        "recent_subjects": input.subjects.len(),
    })
}

pub(crate) async fn commit_message_with(
    ready: &ai::Ready,
    input: &commit_message::Input,
    cx: &Context,
) -> Result<Outcome, CliError> {
    let data = preview(input, &ready.provider.profile().name);
    if cx.dry_run {
        let mut d = data;
        d["dry_run"] = json!(true);
        return Ok(Outcome::new(d, "dry run: nothing was sent"));
    }
    let names: Vec<String> = input
        .staged
        .files
        .iter()
        .map(|f| {
            format!(
                "{} ({} bytes{})",
                f.path,
                f.bytes,
                if f.summarised { ", stat line only" } else { "" }
            )
        })
        .collect();
    let held: Vec<String> = input
        .staged
        .skipped
        .iter()
        .map(|s| match &s.reason {
            crate::ai::context::SkipReason::Secret(kind) => {
                format!("{} (looks like a secret: {kind})", s.path)
            }
            other => format!(
                "{} ({})",
                s.path,
                serde_json::to_value(other)
                    .ok()
                    .and_then(|v| v["reason"].as_str().map(str::to_string))
                    .unwrap_or_default()
            ),
        })
        .collect();
    cx.confirm(
        format!(
            "this sends {} to {}{}",
            names.join(", "),
            receiver(ready),
            if held.is_empty() {
                String::new()
            } else {
                format!("; held back: {}", held.join(", "))
            }
        ),
        data,
    )?;
    let out = ready
        .provider
        .run(
            &commit_message::request(input),
            &mut |_| {},
            &crate::git::runner::Progress::default(),
        )
        .await
        .map_err(ai_error)?;
    let m = commit_message::parse(&out.json).map_err(ai_error)?;
    let mut d = json!({"subject": m.subject, "body": m.body, "message": m.text()});
    // D6: cost only for API-key and console sign-ins.
    if ready.sign_in.bills_by_key() {
        d["cost_usd"] = json!(out.cost_usd);
    }
    Ok(Outcome::new(d, m.text()))
}

async fn status(cx: &Context) -> Result<Outcome, CliError> {
    let (_, settings) = cx.settings()?;
    let repo = cx.repo(&settings).await.ok().map(|r| r.root);
    let prefs = repo
        .as_ref()
        .map(|r| settings.repo(r).ai)
        .unwrap_or_default();
    let found = ai::Found::look(&settings.ai);
    let resolved = ai::profile_found(&settings.ai, &prefs, found);
    let who = match &resolved {
        ai::Resolved::Use { profile, .. } => profile.provider,
        ai::Resolved::Off(_) => settings.ai.default_choice().provider,
    };
    let program = match who {
        ai::ProviderKind::Codex => ai::locate::codex(settings.ai.codex_path.as_deref()),
        _ => ai::locate::claude(settings.ai.claude_path.as_deref()),
    };
    let mut d = json!({
        "enabled": settings.ai.enabled,
        "found": program.is_some(),
        "signed_in": false,
        "provider": who.id(),
    });
    match &resolved {
        ai::Resolved::Off(r) => {
            d["off_reason"] = json!(match r {
                ai::OffReason::Disabled => "disabled",
                ai::OffReason::RepoOff => "repo_off",
            });
        }
        ai::Resolved::Use { profile, missing } => {
            d["profile"] = json!(profile.name);
            if let Some(m) = missing {
                d["missing_profile"] = json!(m);
            }
        }
    }
    let hosted = match &resolved {
        ai::Resolved::Use { profile, .. } => ai::hosted::service(profile.provider),
        ai::Resolved::Off(_) => None,
    };
    if let Some(service) = hosted {
        return super::ai_key::status(service, d).await;
    }
    if let Some(p) = &program {
        d["program"] = json!(p);
        let profile = match &resolved {
            ai::Resolved::Use { profile, .. } => profile.clone(),
            ai::Resolved::Off(_) => settings.ai.default_choice(),
        };
        let (version, sign_in) = if who == ai::ProviderKind::Codex {
            let cli = ai::codex::CodexCli {
                program: p.clone(),
                profile,
                app_dir: std::env::temp_dir(),
                log: cx.log.clone(),
            };
            (cli.version().await, cli.status().await)
        } else {
            let cli = ai::claude::ClaudeCli {
                program: p.clone(),
                profile,
                app_dir: std::env::temp_dir(),
                repo_dir: None,
                cap_cost: false,
                log: cx.log.clone(),
            };
            (cli.version().await, cli.status().await)
        };
        if let Ok(v) = version {
            d["version"] = json!(v);
        }
        if let Ok(s) = sign_in {
            d["signed_in"] = json!(s.logged_in);
            if s.logged_in {
                d["email"] = json!(s.email);
                // Codex does not say which kind of account it is.
                if who != ai::ProviderKind::Codex {
                    let key = s.bills_by_key();
                    d["billing"] = json!(if key { "api-key" } else { "subscription" });
                }
            }
        }
    }
    let human = format!(
        "AI assistance: {}\n{}: {}\nSigned in: {}",
        match &resolved {
            ai::Resolved::Off(_) => "off".to_string(),
            ai::Resolved::Use { profile, .. } => format!("on ({})", profile.name),
        },
        who.program(),
        d["version"].as_str().unwrap_or(if program.is_some() {
            "found"
        } else {
            "not found"
        }),
        d["email"]
            .as_str()
            .unwrap_or(if d["signed_in"] == true { "yes" } else { "no" }),
    );
    Ok(Outcome::new(d, human))
}

/// An AI failure as a command-line error with a stable code.
pub(crate) fn ai_error(e: AiError) -> CliError {
    let codex = e.who == ai::ProviderKind::Codex;
    let (exit, code, hint) = match e.kind {
        ErrorKind::NotInstalled if codex => (
            exit::TOOL_MISSING,
            "codex_missing",
            Some("install Codex (codex) or set ai.codex_path"),
        ),
        ErrorKind::SignedOut if codex => (
            exit::PRECONDITION,
            "signed_out",
            Some("run `codex login` in a terminal"),
        ),
        ErrorKind::UsedTool => (exit::REFUSED, "used_tool", None),
        ErrorKind::Unsupported => (
            exit::PRECONDITION,
            "program_unsupported",
            Some("update it, and Git-eze (`git-eze-cli update check`)"),
        ),
        ErrorKind::NotInstalled => (
            exit::TOOL_MISSING,
            "claude_missing",
            Some("install Claude Code (claude) or set ai.claude_path"),
        ),
        ErrorKind::SignedOut => (
            exit::PRECONDITION,
            "signed_out",
            Some("run `claude auth login` in a terminal"),
        ),
        ErrorKind::KeyMissing => (
            exit::PRECONDITION,
            "key_missing",
            Some("`git-eze-cli ai key-set` with the key on standard input, or Settings in the app"),
        ),
        ErrorKind::KeyRefused => (exit::REFUSED, "key_refused", None),
        ErrorKind::KeyScope => (exit::REFUSED, "key_scope", None),
        ErrorKind::Off => (
            exit::PRECONDITION,
            "ai_off",
            Some("`git-eze-cli settings set ai.enabled true`, or the repository's ai.off"),
        ),
        ErrorKind::RateLimited => (exit::REFUSED, "rate_limited", Some("try again later")),
        ErrorKind::Billing => (exit::REFUSED, "billing", None),
        ErrorKind::Timeout => (exit::REFUSED, "timeout", None),
        ErrorKind::Cancelled => (exit::REFUSED, "cancelled", None),
        ErrorKind::InputTooLarge => (exit::PRECONDITION, "too_large", None),
        ErrorKind::Refused | ErrorKind::NoStructuredOutput => (exit::REFUSED, "no_answer", None),
        ErrorKind::Other => (exit::REFUSED, "ai_failed", None),
    };
    let err = CliError::new(exit, code, e.detail);
    match hint {
        Some(h) => err.hint(h),
        None => err,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::fake::FakeClaude;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    fn cx(yes: bool, dry_run: bool) -> Context {
        Context {
            repo_arg: None,
            log: crate::git::CommandLog::default(),
            echo: false,
            yes,
            dry_run,
            interactive_auth: false,
            quiet_progress: true,
        }
    }

    #[test]
    fn commit_message_previews_without_yes_and_sends_with_it() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("r");
        std::fs::create_dir(&d).unwrap();
        init(&d);
        std::fs::write(d.join("a.txt"), "hello\n").unwrap();
        std::fs::write(d.join("id_rsa"), "key\n").unwrap();
        git(&d, &["add", "a.txt", "id_rsa"]);
        let repo = user_repo(&d);
        let input = commit_message::gather(&repo, &Limits::default(), false, "")
            .wait()
            .unwrap();
        let fake = FakeClaude::new();
        fake.reply(include_str!("../../ai/claude/fixtures/stream-ok.jsonl"));
        let ready = ai::Ready {
            provider: ai::Backend::Program(ai::claude::ClaudeCli {
                program: fake.program.clone(),
                profile: ai::Profile::default(),
                app_dir: fake.dir.path().join("work"),
                repo_dir: Some(d.clone()),
                cap_cost: false,
                log: repo.git.log.clone(),
            }),
            sign_in: ai::SignIn {
                logged_in: true,
                auth_method: Some("claude.ai".into()),
                ..ai::SignIn::default()
            },
            missing_profile: None,
        };
        // Without --yes: exit 3 with the preview, and nothing ran.
        let Err(e) = commit_message_with(&ready, &input, &cx(false, false)).wait() else {
            panic!("sent without --yes")
        };
        assert_eq!(e.exit, exit::NEEDS_CONFIRM);
        let data = e.data.clone().unwrap();
        assert_eq!(data["files"][0]["path"], "a.txt");
        assert_eq!(data["skipped"][0]["path"], "id_rsa");
        assert_eq!(fake.args(), "");
        // A dry run answers the same preview with exit 0.
        let o = commit_message_with(&ready, &input, &cx(false, true))
            .wait()
            .unwrap();
        assert_eq!(o.data["dry_run"], true);
        assert_eq!(fake.args(), "");
        // With --yes: sent, the message comes back, no cost for a subscription.
        let o = commit_message_with(&ready, &input, &cx(true, false))
            .wait()
            .unwrap();
        assert_eq!(o.data["subject"], "Add the status parser");
        assert!(o.data.get("cost_usd").is_none());
        assert!(!fake.stdin().contains("key\n"));
    }

    #[test]
    fn errors_map_to_stable_codes() {
        assert_eq!(
            ai_error(AiError::new(ErrorKind::NotInstalled, "x")).exit,
            exit::TOOL_MISSING
        );
        assert_eq!(
            ai_error(AiError::new(ErrorKind::SignedOut, "x")).code,
            "signed_out"
        );
        assert_eq!(ai_error(AiError::new(ErrorKind::Off, "x")).code, "ai_off");
    }

    #[test]
    fn conflict_previews_then_saves_suggestions_unmarked() {
        let t = tempfile::tempdir().unwrap();
        let d = conflict_hunks::conflicted_repo(&t);
        let repo = user_repo(&d);
        let c = repo.conflict("f.txt").wait().unwrap();
        let input = conflict_hunks::gather("f.txt", &c).unwrap();
        let fake = FakeClaude::new();
        let answer = json!({"type": "result", "subtype": "success", "is_error": false, "duration_ms": 1,
        "structured_output": {"hunks": [
            {"index": 0, "resolution": "ONE-both", "confidence": "high", "explanation": ""}
        ]}});
        fake.reply(&format!("{answer}\n"));
        let ready = ai::Ready {
            provider: ai::Backend::Program(ai::claude::ClaudeCli {
                program: fake.program.clone(),
                profile: ai::Profile::default(),
                app_dir: fake.dir.path().join("work"),
                repo_dir: None,
                cap_cost: false,
                log: repo.git.log.clone(),
            }),
            sign_in: ai::SignIn {
                logged_in: true,
                ..ai::SignIn::default()
            },
            missing_profile: None,
        };
        let Err(e) = conflict_with(&ready, &repo, &input, true, &cx(false, false)).wait() else {
            panic!("sent without --yes")
        };
        assert_eq!(e.exit, exit::NEEDS_CONFIRM);
        assert_eq!(fake.args(), "");
        let o = conflict_with(&ready, &repo, &input, true, &cx(true, false))
            .wait()
            .unwrap();
        assert_eq!(o.data["conflicts_left"], 1);
        let on_disk = std::fs::read_to_string(d.join("f.txt")).unwrap();
        assert!(on_disk.contains("ONE-both"));
        assert!(on_disk.contains("<<<<<<<"));
        // Still unmerged: --save never marks it resolved.
        assert!(
            repo.unmerged()
                .wait()
                .unwrap()
                .iter()
                .any(|u| u.path == "f.txt")
        );
    }

    #[test]
    fn send_needs_yes_and_a_dry_run_sends_nothing() {
        use crate::ai::tasks::explain_error;
        let fake = FakeClaude::new();
        fake.reply(&format!(
            "{}\n",
            json!({"type": "result", "subtype": "success", "is_error": false, "duration_ms": 1,
                "total_cost_usd": 0.02,
                "structured_output": {"explanation": "Behind.", "steps": ["Pull first"], "command": "git pull"}})
        ));
        let mut ready = ai::Ready {
            provider: ai::Backend::Program(ai::claude::ClaudeCli {
                program: fake.program.clone(),
                profile: ai::Profile::default(),
                app_dir: fake.dir.path().join("work"),
                repo_dir: None,
                cap_cost: false,
                log: crate::git::CommandLog::default(),
            }),
            sign_in: ai::SignIn {
                logged_in: true,
                auth_method: Some("api_key".into()),
                ..ai::SignIn::default()
            },
            missing_profile: None,
        };
        let req = explain_error::request(&explain_error::Input {
            command: "git push".into(),
            stderr: "rejected".into(),
            ..Default::default()
        });
        assert!(
            send(&ready, &req, "x".into(), json!({}), &cx(false, true))
                .wait()
                .unwrap()
                .is_none()
        );
        let Err(e) = send(&ready, &req, "x".into(), json!({}), &cx(false, false)).wait() else {
            panic!("sent without --yes")
        };
        assert_eq!(e.exit, exit::NEEDS_CONFIRM);
        assert_eq!(fake.args(), "");
        let (v, cost) = send(&ready, &req, "x".into(), json!({}), &cx(true, false))
            .wait()
            .unwrap()
            .unwrap();
        assert_eq!(
            explain_error::parse(&v).unwrap().command.as_deref(),
            Some("git pull")
        );
        assert_eq!(cost, Some(0.02), "API-key sign-ins see the cost (D6)");
        ready.sign_in.auth_method = Some("claude.ai".into());
        let (_, cost) = send(&ready, &req, "x".into(), json!({}), &cx(true, false))
            .wait()
            .unwrap()
            .unwrap();
        assert_eq!(cost, None, "subscriptions do not");
        // The suggested command was printed, never run: the fake saw only claude calls.
        assert!(fake.args().lines().all(|l| l.starts_with("-p ")));
    }
}
