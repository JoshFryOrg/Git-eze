//! Folder views (a folder as its own repository) through the `josh` program, and updates through
//! `gh`: the same `josh::*` and `updates::*` calls the app makes.

use std::path::Path;

use serde_json::{Value, json};

use crate::cli::args::{FolderViewCmd, InstallArg, UpdateCmd};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::git::repo::Repo;
use crate::josh::{self, Josh, Sync, View, WriteBack};
use crate::updates::{self, Tool, UpdateError};

fn sync_json(s: Sync) -> Value {
    match s {
        Sync::Current { ahead } => json!({"state": "current", "ahead": ahead}),
        Sync::Updated => json!({"state": "updated"}),
        Sync::Diverged { ahead, behind } => {
            json!({"state": "diverged", "ahead": ahead, "behind": behind})
        }
    }
}

fn view_json(v: &View) -> Value {
    json!({"folders": v.folders, "branch": v.branch, "path": v.work()})
}

fn views_root() -> Result<std::path::PathBuf, CliError> {
    josh::views_root().ok_or_else(|| {
        CliError::new(
            exit::PRECONDITION,
            "no_data_dir",
            "no data folder could be found",
        )
        .hint("set GIT_EZE_DATA_DIR to a folder")
    })
}

async fn current_branch(repo: &Repo) -> Result<String, CliError> {
    let out = repo
        .git
        .run_async(
            ["symbolic-ref", "--short", "-q", "HEAD"],
            crate::git::Mode::Background,
        )
        .await
        .map_err(|_| {
            CliError::new(exit::PRECONDITION, "detached", "no branch is checked out")
                .hint("pass --branch")
        })?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

pub async fn folder_view(cmd: &FolderViewCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let root = views_root()?;
    let josh = match cmd {
        FolderViewCmd::List | FolderViewCmd::Clear => None,
        _ => Some(Josh::new(
            josh::locate().ok_or_else(|| {
                CliError::new(exit::TOOL_MISSING, "tool_missing", "josh is not installed")
                    .hint("run `git-eze-cli update install josh --yes`")
            })?,
            cx.log.clone(),
        )),
    };
    folder_view_with(cmd, &repo, josh.as_ref(), &root, cx).await
}

/// The view a command names: its folders at its branch, which must already exist (except `open`).
async fn named(
    repo: &Repo,
    root: &Path,
    folders: &[String],
    branch: &Option<String>,
) -> Result<View, CliError> {
    let branch = match branch {
        Some(b) => b.clone(),
        None => current_branch(repo).await?,
    };
    View::new(root, &repo.root, &branch, folders)
        .map_err(|e| CliError::usage("bad_folder", format!("{e:?}")))
}

pub(crate) async fn folder_view_with(
    cmd: &FolderViewCmd,
    repo: &Repo,
    josh: Option<&Josh>,
    root: &Path,
    cx: &Context,
) -> Result<Outcome, CliError> {
    let existing = |v: &View| -> Result<(), CliError> {
        if josh::list_views(root, &repo.root)
            .iter()
            .any(|w| w.dir == v.dir)
        {
            Ok(())
        } else {
            Err(CliError::new(
                exit::NOT_FOUND,
                "not_found",
                format!("there is no view of {} at {}", v.label(), v.branch),
            )
            .hint("open it first with `git-eze-cli folder-view open`"))
        }
    };
    let dry = |v: &View| {
        Ok(Outcome::new(
            json!({"folders": v.folders, "branch": v.branch, "path": v.work(), "dry_run": true}),
            format!("(dry run) would run josh for {}", v.label()),
        ))
    };
    match cmd {
        FolderViewCmd::List => {
            let views = josh::list_views(root, &repo.root);
            let human = views
                .iter()
                .map(|v| format!("{} @ {} ({})", v.label(), v.branch, v.work().display()))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(
                json!({"views": views.iter().map(view_json).collect::<Vec<_>>()}),
                human,
            ))
        }
        FolderViewCmd::Open { folders, branch } => {
            let v = named(repo, root, folders, branch).await?;
            if cx.dry_run {
                return dry(&v);
            }
            let josh = josh.expect("josh located");
            let (v, sync) = josh
                .open_view(repo, root, &v.branch, &v.folders)
                .await
                .map_err(CliError::git)?;
            let mut data = view_json(&v);
            data["sync"] = sync_json(sync);
            Ok(Outcome::new(data, format!("{}", v.work().display())))
        }
        FolderViewCmd::Update { folders, branch } => {
            let v = named(repo, root, folders, branch).await?;
            existing(&v)?;
            if cx.dry_run {
                return dry(&v);
            }
            let sync = josh
                .expect("josh located")
                .update(repo, &v)
                .await
                .map_err(CliError::git)?;
            let mut data = view_json(&v);
            data["sync"] = sync_json(sync);
            Ok(Outcome::new(data, format!("updated {}", v.label())))
        }
        FolderViewCmd::WriteBack { folders, branch } => {
            let v = named(repo, root, folders, branch).await?;
            existing(&v)?;
            if cx.dry_run {
                return dry(&v);
            }
            let commits = match josh
                .expect("josh located")
                .write_back(repo, &v)
                .await
                .map_err(CliError::git)?
            {
                WriteBack::Nothing => 0,
                WriteBack::Written { commits } => commits,
            };
            Ok(Outcome::new(
                json!({"folders": v.folders, "branch": v.branch, "commits": commits}),
                format!("wrote back {commits} commits to {}", v.branch),
            ))
        }
        FolderViewCmd::Clear => {
            let refs = josh::josh_refs(repo).await.map_err(CliError::git)?;
            let views = josh::list_views(root, &repo.root);
            let data = json!({"refs": refs.len(), "views": views.iter().map(view_json).collect::<Vec<_>>()});
            cx.confirm(
                format!(
                    "{} josh refs and {} folder views (with commits not written back) would be deleted",
                    refs.len(),
                    views.len()
                ),
                data.clone(),
            )?;
            if cx.dry_run {
                let mut d = data;
                d["dry_run"] = json!(true);
                return Ok(Outcome::new(d, "(dry run) nothing deleted"));
            }
            let n = josh::clear(repo, Some(root)).await.map_err(CliError::git)?;
            Ok(Outcome::new(
                json!({"refs": n, "views": views.len(), "dry_run": false}),
                format!("deleted {n} refs and {} views", views.len()),
            ))
        }
    }
}

fn tool_word(t: Tool) -> &'static str {
    match t {
        Tool::App => "git-eze",
        Tool::Git => "git",
        Tool::Gh => "gh",
        Tool::Josh => "josh",
        Tool::Claude => "claude",
        Tool::Codex => "codex",
    }
}

fn update_err(e: UpdateError) -> CliError {
    let (code, word) = match e {
        UpdateError::GhMissing => (exit::TOOL_MISSING, "tool_missing"),
        UpdateError::GhSignedOut => (exit::PRECONDITION, "signed_out"),
        UpdateError::NoRelease | UpdateError::NoAsset(_) => (exit::NOT_FOUND, "not_found"),
        UpdateError::Offline => (exit::REFUSED, "offline"),
        UpdateError::RateLimited(_) => (exit::REFUSED, "rate_limited"),
        _ => (exit::REFUSED, "refused"),
    };
    CliError::new(code, word, e.to_string())
}

/// The report of [`updates::check`] as the envelope's data.
pub(crate) fn report_json(r: &updates::Report) -> Value {
    json!({
        "gh": match r.gh {
            updates::GhState::Missing => "missing",
            updates::GhState::SignedOut => "signed_out",
            updates::GhState::Ready => "ready",
        },
        "tools": r.tools.iter().map(|t| json!({
            "tool": tool_word(t.tool), "installed": t.installed, "latest": t.latest_version(),
            "waiting": t.update_waiting(), "note": t.latest_note,
        })).collect::<Vec<_>>(),
    })
}

pub async fn update(cmd: &UpdateCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, settings) = cx.settings()?;
    let (git, gh) = (settings.git(), settings.gh());
    let os = updates::release::Platform::current().os;
    match cmd {
        UpdateCmd::Check => {
            let data = crate::app::settings::data_dir();
            let acct = updates::account_dir(&gh, &cx.log, data.as_deref()).await;
            let josh = josh::locate();
            let claude = crate::ai::locate::claude(settings.ai.claude_path.as_deref());
            let codex = crate::ai::locate::codex(settings.ai.codex_path.as_deref());
            let r = updates::check(
                updates::Programs {
                    git: &git,
                    gh: &gh,
                    josh: josh.as_deref(),
                    claude: claude.as_deref(),
                    codex: codex.as_deref(),
                },
                &cx.log,
                acct.as_deref(),
            )
            .await;
            let human = r
                .tools
                .iter()
                .map(|t| {
                    format!(
                        "{:<8} {:<12} latest {}{}",
                        tool_word(t.tool),
                        t.installed.as_deref().unwrap_or("(missing)"),
                        t.latest_version()
                            .or_else(|| t.latest_note.clone())
                            .unwrap_or_else(|| "-".into()),
                        if t.update_waiting() {
                            "  (update waiting)"
                        } else {
                            ""
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(report_json(&r), human))
        }
        UpdateCmd::Commands => {
            let rows: Vec<Value> = [Tool::Git, Tool::Gh]
                .into_iter()
                .filter_map(|t| {
                    updates::update_command(t, os).map(|c| {
                        json!({"tool": tool_word(t), "program": c.program, "args": c.args,
                            "command": c.display(), "runnable": c.runnable})
                    })
                })
                .collect();
            let human = rows
                .iter()
                .map(|r| {
                    format!(
                        "{}: {}",
                        r["tool"].as_str().unwrap_or(""),
                        r["command"].as_str().unwrap_or("")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(json!({"commands": rows}), human))
        }
        UpdateCmd::Install { what } => {
            let word = match what {
                InstallArg::App => "git-eze",
                InstallArg::Josh => "josh",
            };
            cx.confirm(
                format!("the latest {word} would be downloaded and installed"),
                json!({"what": word}),
            )?;
            if cx.dry_run {
                return Ok(Outcome::new(
                    json!({"what": word, "dry_run": true}),
                    format!("(dry run) would install the latest {word}"),
                ));
            }
            match what {
                InstallArg::Josh => {
                    let path = josh::request_install(&gh, &cx.log)
                        .await
                        .map_err(update_err)?;
                    Ok(Outcome::new(
                        json!({"what": word, "path": path, "dry_run": false}),
                        format!("installed josh at {}", path.display()),
                    ))
                }
                InstallArg::App => install_app(&gh, cx).await,
            }
        }
    }
}

/// Updates Git-eze itself, as the app's Updates page does; refused while the app runs (it would
/// be replaced under itself).
async fn install_app(gh: &Path, cx: &Context) -> Result<Outcome, CliError> {
    use updates::release::Platform;
    if crate::cli::control::app_running() {
        return Err(CliError::new(
            exit::PRECONDITION,
            "app_running",
            "Git-eze is running; it cannot be replaced under itself",
        )
        .hint("quit Git-eze (or update from its Updates page), then run this again"));
    }
    let data = crate::app::settings::data_dir();
    let from = updates::direct::source(gh, &cx.log, data.clone()).await;
    let (repo, rel) = from
        .latest_app_release()
        .await
        .map_err(update_err)?
        .ok_or_else(|| update_err(UpdateError::NoRelease))?;
    // The app's program sits beside this one.
    let me = std::env::current_exe()
        .map_err(|e| CliError::new(exit::REFUSED, "refused", e.to_string()))?;
    let app = me.with_file_name(format!("git-eze{}", std::env::consts::EXE_SUFFIX));
    let work = data
        .unwrap_or_else(std::env::temp_dir)
        .join("update-download");
    let done = updates::self_update(
        &from,
        repo,
        &rel,
        Platform::current(),
        &app,
        &work,
        &updates::tar_program(),
    )
    .await
    .map_err(update_err)?;
    let how = match &done {
        updates::SelfUpdate::Installer(msi) => {
            updates::start_installer(msi, &cx.log)
                .await
                .map_err(update_err)?;
            "installer started"
        }
        updates::SelfUpdate::Swapped => "replaced",
    };
    Ok(Outcome::new(
        json!({"what": "git-eze", "version": rel.version(), "path": app, "how": how, "dry_run": false}),
        format!("Git-eze {}: {how}", rel.version()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::CommandLog;
    use crate::git::Wait;
    use crate::git::repo::testutil;
    use crate::josh::fake::FakeJosh;

    fn repo() -> (tempfile::TempDir, Repo) {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("r");
        std::fs::create_dir(&dir).unwrap();
        testutil::init(&dir);
        std::fs::create_dir(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/a.txt"), "a\n").unwrap();
        testutil::git(&dir, &["add", "."]);
        testutil::git(
            &dir,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@e",
                "commit",
                "-qm",
                "one",
            ],
        );
        let repo = testutil::user_repo(&dir);
        (d, repo)
    }

    fn cx() -> Context {
        Context {
            repo_arg: None,
            log: CommandLog::default(),
            echo: false,
            yes: false,
            dry_run: false,
            interactive_auth: false,
            quiet_progress: true,
        }
    }

    #[test]
    fn folder_views_list_refuse_unknown_and_clear_needs_yes() {
        let (_d, repo) = repo();
        let views = tempfile::tempdir().unwrap();
        let fake = FakeJosh::new();
        let josh = Josh::new(&fake.program, CommandLog::default());
        let c = cx();
        let out = folder_view_with(&FolderViewCmd::List, &repo, None, views.path(), &c)
            .wait()
            .unwrap();
        assert_eq!(out.data["views"].as_array().unwrap().len(), 0);
        let upd = FolderViewCmd::Update {
            folders: vec!["src".into()],
            branch: Some("main".into()),
        };
        let e = folder_view_with(&upd, &repo, Some(&josh), views.path(), &c)
            .wait()
            .err()
            .unwrap();
        assert_eq!(e.exit, exit::NOT_FOUND);
        let e = folder_view_with(&FolderViewCmd::Clear, &repo, None, views.path(), &c)
            .wait()
            .err()
            .unwrap();
        assert_eq!(e.exit, exit::NEEDS_CONFIRM);
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn a_dry_run_open_runs_no_josh() {
        let (_d, repo) = repo();
        let views = tempfile::tempdir().unwrap();
        let fake = FakeJosh::new();
        let josh = Josh::new(&fake.program, CommandLog::default());
        let mut c = cx();
        c.dry_run = true;
        let open = FolderViewCmd::Open {
            folders: vec!["src".into()],
            branch: Some("main".into()),
        };
        let out = folder_view_with(&open, &repo, Some(&josh), views.path(), &c)
            .wait()
            .unwrap();
        assert_eq!(out.data["dry_run"], true);
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn a_failing_josh_is_refused_with_its_words() {
        let (_d, repo) = repo();
        let views = tempfile::tempdir().unwrap();
        let fake = FakeJosh::new();
        fake.fail("clone", "josh: boom");
        let josh = Josh::new(&fake.program, CommandLog::default());
        let open = FolderViewCmd::Open {
            folders: vec!["src".into()],
            branch: Some("main".into()),
        };
        let e = folder_view_with(&open, &repo, Some(&josh), views.path(), &cx())
            .wait()
            .err()
            .unwrap();
        assert_eq!(e.exit, exit::REFUSED, "{:?}", e.message);
    }

    #[test]
    fn update_check_reads_through_the_fake_gh() {
        let f = crate::forge::github::fake::FakeGh::new();
        f.answer(
            "auth-status",
            include_str!("../../forge/github/fixtures/auth_ok.json"),
        );
        f.answer(
            "release-view",
            include_str!("../../updates/fixtures/gh_release.json"),
        );
        let log = CommandLog::default();
        let r = updates::check(
            updates::Programs::needed(Path::new("git"), &f.program),
            &log,
            None,
        )
        .wait();
        let data = report_json(&r);
        assert_eq!(data["gh"], "ready");
        assert_eq!(data["tools"][0]["tool"], "git-eze");
        assert!(data["tools"][0]["latest"].is_string(), "{data}");
    }
}
