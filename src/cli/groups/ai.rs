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

pub fn run(cmd: &AiCmd, cx: &Context) -> Result<Outcome, CliError> {
    match cmd {
        AiCmd::Status => status(cx),
        AiCmd::CommitMessage { draft } => {
            let (settings, repo) = cx.open()?;
            let prefs = settings.repo(&repo.root).ai;
            let conventional = ai::conventional(&settings.ai, &prefs);
            let input = commit_message::gather(
                &repo,
                &Limits::default(),
                conventional,
                draft.as_deref().unwrap_or(""),
            )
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
            let ready = ai::ready(&settings, Some(&repo.root), &cx.log).map_err(ai_error)?;
            commit_message_with(&ready, &input, cx)
        }
        AiCmd::Conflict { path, save } => {
            let (settings, repo) = cx.open()?;
            let c = repo.conflict(path).map_err(|e| {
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
            let ready = ai::ready(&settings, Some(&repo.root), &cx.log).map_err(ai_error)?;
            conflict_with(&ready, &repo, &input, *save, cx)
        }
    }
}

pub(crate) fn conflict_with(
    ready: &ai::Ready,
    repo: &crate::git::repo::Repo,
    input: &conflict_hunks::Input,
    save: bool,
    cx: &Context,
) -> Result<Outcome, CliError> {
    let data = json!({
        "profile": ready.cli.profile.name,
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
            ready.cli.profile.name
        ),
        data,
    )?;
    let out = ready
        .cli
        .run(
            &conflict_hunks::request(input),
            &mut |_| {},
            &crate::git::runner::Progress::default(),
        )
        .map_err(ai_error)?;
    let sug = conflict_hunks::parse(&out.json, input.doc.conflicts()).map_err(ai_error)?;
    let all: Vec<usize> = sug.iter().map(|s| s.index).collect();
    let bytes = conflict_hunks::apply(&input.doc, &sug, &all);
    let left = input.doc.conflicts() - sug.len();
    if save {
        repo.save_resolution(&input.path, &bytes, false)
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

pub(crate) fn commit_message_with(
    ready: &ai::Ready,
    input: &commit_message::Input,
    cx: &Context,
) -> Result<Outcome, CliError> {
    let data = preview(input, &ready.cli.profile.name);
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
            ready.cli.profile.name,
            if held.is_empty() {
                String::new()
            } else {
                format!("; held back: {}", held.join(", "))
            }
        ),
        data,
    )?;
    let out = ready
        .cli
        .run(
            &commit_message::request(input),
            &mut |_| {},
            &crate::git::runner::Progress::default(),
        )
        .map_err(ai_error)?;
    let m = commit_message::parse(&out.json).map_err(ai_error)?;
    let mut d = json!({"subject": m.subject, "body": m.body, "message": m.text()});
    // D6: cost only for API-key and console sign-ins.
    if ready.sign_in.bills_by_key() {
        d["cost_usd"] = json!(out.cost_usd);
    }
    Ok(Outcome::new(d, m.text()))
}

fn status(cx: &Context) -> Result<Outcome, CliError> {
    let (_, settings) = cx.settings()?;
    let repo = cx.repo(&settings).ok().map(|r| r.root);
    let prefs = repo
        .as_ref()
        .map(|r| settings.repo(r).ai)
        .unwrap_or_default();
    let resolved = ai::profile_for(&settings.ai, &prefs);
    let program = ai::locate::claude(settings.ai.claude_path.as_deref());
    let mut d = json!({
        "enabled": settings.ai.enabled,
        "found": program.is_some(),
        "signed_in": false,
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
    if let Some(p) = &program {
        d["program"] = json!(p);
        let profile = match &resolved {
            ai::Resolved::Use { profile, .. } => profile.clone(),
            ai::Resolved::Off(_) => settings.ai.default_choice(),
        };
        let cli = ai::claude::ClaudeCli {
            program: p.clone(),
            profile,
            app_dir: std::env::temp_dir(),
            repo_dir: None,
            cap_cost: false,
            log: cx.log.clone(),
        };
        if let Ok(v) = cli.version() {
            d["version"] = json!(v);
        }
        if let Ok(s) = cli.status() {
            d["signed_in"] = json!(s.logged_in);
            if s.logged_in {
                d["email"] = json!(s.email);
                d["billing"] = json!(if s.bills_by_key() {
                    "api-key"
                } else {
                    "subscription"
                });
            }
        }
    }
    let human = format!(
        "AI assistance: {}\nClaude Code: {}\nSigned in: {}",
        match &resolved {
            ai::Resolved::Off(_) => "off".to_string(),
            ai::Resolved::Use { profile, .. } => format!("on ({})", profile.name),
        },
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
    let (exit, code, hint) = match e.kind {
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
        let input = commit_message::gather(&repo, &Limits::default(), false, "").unwrap();
        let fake = FakeClaude::new();
        fake.reply(include_str!("../../ai/claude/fixtures/stream-ok.jsonl"));
        let ready = ai::Ready {
            cli: ai::claude::ClaudeCli {
                program: fake.program.clone(),
                profile: ai::Profile::default(),
                app_dir: fake.dir.path().join("work"),
                repo_dir: Some(d.clone()),
                cap_cost: false,
                log: repo.git.log.clone(),
            },
            sign_in: ai::SignIn {
                logged_in: true,
                auth_method: Some("claude.ai".into()),
                ..ai::SignIn::default()
            },
            missing_profile: None,
        };
        // Without --yes: exit 3 with the preview, and nothing ran.
        let Err(e) = commit_message_with(&ready, &input, &cx(false, false)) else {
            panic!("sent without --yes")
        };
        assert_eq!(e.exit, exit::NEEDS_CONFIRM);
        let data = e.data.clone().unwrap();
        assert_eq!(data["files"][0]["path"], "a.txt");
        assert_eq!(data["skipped"][0]["path"], "id_rsa");
        assert_eq!(fake.args(), "");
        // A dry run answers the same preview with exit 0.
        let o = commit_message_with(&ready, &input, &cx(false, true)).unwrap();
        assert_eq!(o.data["dry_run"], true);
        assert_eq!(fake.args(), "");
        // With --yes: sent, the message comes back, no cost for a subscription.
        let o = commit_message_with(&ready, &input, &cx(true, false)).unwrap();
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
        let c = repo.conflict("f.txt").unwrap();
        let input = conflict_hunks::gather("f.txt", &c).unwrap();
        let fake = FakeClaude::new();
        let answer = json!({"type": "result", "subtype": "success", "is_error": false, "duration_ms": 1,
        "structured_output": {"hunks": [
            {"index": 0, "resolution": "ONE-both", "confidence": "high", "explanation": ""}
        ]}});
        fake.reply(&format!("{answer}\n"));
        let ready = ai::Ready {
            cli: ai::claude::ClaudeCli {
                program: fake.program.clone(),
                profile: ai::Profile::default(),
                app_dir: fake.dir.path().join("work"),
                repo_dir: None,
                cap_cost: false,
                log: repo.git.log.clone(),
            },
            sign_in: ai::SignIn {
                logged_in: true,
                ..ai::SignIn::default()
            },
            missing_profile: None,
        };
        let Err(e) = conflict_with(&ready, &repo, &input, true, &cx(false, false)) else {
            panic!("sent without --yes")
        };
        assert_eq!(e.exit, exit::NEEDS_CONFIRM);
        assert_eq!(fake.args(), "");
        let o = conflict_with(&ready, &repo, &input, true, &cx(true, false)).unwrap();
        assert_eq!(o.data["conflicts_left"], 1);
        let on_disk = std::fs::read_to_string(d.join("f.txt")).unwrap();
        assert!(on_disk.contains("ONE-both"));
        assert!(on_disk.contains("<<<<<<<"));
        // Still unmerged: --save never marks it resolved.
        assert!(repo.unmerged().unwrap().iter().any(|u| u.path == "f.txt"));
    }
}
