//! The working tree: `status`, `log`, `diff`, `stage`, `unstage`, `discard`, `commit`. Each calls
//! the `Repo` method the app's staging panel calls (`git::ops`, `Repo::status`, `Repo::patch`).

use serde_json::{Value, json};

use crate::cli::args::{CommitArgs, DiffArgs, DiscardArgs, LogArgs, PathsArgs};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::git::diff::PatchSource;
use crate::git::log::{Commit, Walk};
use crate::git::repo::Repo;
use crate::git::runner::Progress;
use crate::git::status::{FileEntry, FileState, Status};

pub(crate) fn file_json(f: &FileEntry) -> Value {
    let (state, index, worktree, code) = match &f.state {
        FileState::Tracked { index, worktree } => (
            "tracked",
            index.letter().trim(),
            worktree.letter().trim(),
            "",
        ),
        FileState::Untracked => ("untracked", "", "", ""),
        FileState::Ignored => ("ignored", "", "", ""),
        FileState::Conflicted { code } => ("conflicted", "", "", code.as_str()),
    };
    json!({
        "path": f.path,
        "orig_path": f.orig_path,
        "state": state,
        "index": index,
        "worktree": worktree,
        "conflict": if code.is_empty() { Value::Null } else { json!(code) },
    })
}

async fn read_status(repo: &Repo) -> Result<Status, CliError> {
    repo.status().await.map_err(CliError::git)
}

pub async fn status(cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let st = read_status(&repo).await?;
    let b = &st.branch;
    let mut human = format!("on {}", b.head.as_deref().unwrap_or("(detached HEAD)"));
    if let Some(up) = &b.upstream {
        human.push_str(&format!(
            " (upstream {up}, ahead {}, behind {})",
            b.ahead, b.behind
        ));
    }
    for f in &st.files {
        let mark = match &f.state {
            FileState::Tracked { index, worktree } => {
                format!("{}{}", index.letter(), worktree.letter())
            }
            FileState::Untracked => "??".into(),
            FileState::Ignored => "!!".into(),
            FileState::Conflicted { code } => code.clone(),
        };
        human.push_str(&format!("\n{mark} {}", f.path));
    }
    let files: Vec<Value> = st.files.iter().map(file_json).collect();
    Ok(Outcome::new(
        json!({
            "branch": {
                "head": b.head, "oid": b.oid, "upstream": b.upstream,
                "ahead": b.ahead, "behind": b.behind,
            },
            "files": files,
        }),
        human,
    ))
}

/// A revision from the command line: never something git would read as an option.
pub(crate) fn check_rev(rev: &str) -> Result<(), CliError> {
    if rev.is_empty() || rev.starts_with('-') {
        return Err(CliError::usage(
            "bad_revision",
            format!("{rev:?} is not a revision"),
        ));
    }
    Ok(())
}

pub(crate) fn commit_json(c: &Commit) -> Value {
    json!({
        "id": c.id, "parents": c.parents, "author_name": c.author_name,
        "author_email": c.author_email, "author_time": c.author_time, "subject": c.subject,
    })
}

/// The commit `rev` names (`HEAD` for the new commit), read like a log page of one.
pub(crate) async fn one_commit(repo: &Repo, rev: &str) -> Option<Commit> {
    let walk = Walk {
        only: vec![rev.to_string()],
        ..Walk::default()
    };
    repo.log_page_with(&walk, 0, 1, &[])
        .await
        .ok()?
        .into_iter()
        .next()
}

pub async fn log(a: &LogArgs, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let mut walk = Walk::default();
    if !a.all {
        let rev = a.rev.clone().unwrap_or_else(|| "HEAD".into());
        check_rev(&rev)?;
        walk.only = vec![rev];
    }
    let commits = match repo.log_page_with(&walk, a.skip, a.limit, &[]).await {
        Ok(c) => c,
        // An unborn HEAD has no commits yet.
        Err(crate::git::GitError::Failed { stderr, .. })
            if a.rev.is_none() && stderr.contains("does not have any commits") =>
        {
            Vec::new()
        }
        Err(e) => return Err(CliError::git(e)),
    };
    let human = commits
        .iter()
        .map(|c| {
            format!(
                "{} {} ({})",
                crate::git::oid::short(&c.id, repo.abbrev),
                c.subject,
                c.author_name
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let list: Vec<Value> = commits.iter().map(commit_json).collect();
    Ok(Outcome::new(json!({ "commits": list }), human))
}

/// Status entries matching `path` (the file itself, or the files under a folder).
fn matching<'a>(st: &'a Status, path: &str) -> Vec<&'a FileEntry> {
    let path = path.trim_end_matches('/');
    let dir = format!("{path}/");
    st.files
        .iter()
        .filter(|f| path == "." || f.path == path || f.path.starts_with(&dir))
        .collect()
}

/// `diff --between A B`: the changes of the run of commits from A to B together, the same read
/// the app's right panel makes for picked commits (`Repo::files_across`).
async fn diff_between(
    repo: &Repo,
    a: &str,
    b: &str,
    paths: &[String],
    ws: crate::git::diff::Whitespace,
) -> Result<Outcome, CliError> {
    let (oldest, newest) = repo.run_of(a, b).await.map_err(CliError::git)?;
    let across = repo
        .files_across(&oldest, &newest)
        .await
        .map_err(CliError::git)?;
    let mut files = Vec::new();
    let mut human = String::new();
    for f in across
        .files
        .iter()
        .filter(|f| paths.is_empty() || paths.contains(&f.path))
    {
        let source = PatchSource::Between {
            from: across.from.clone(),
            to: across.to.clone(),
            file: f.clone(),
        };
        let patch = repo
            .patch_with_context(&source, None, ws)
            .await
            .map_err(CliError::git)?;
        human.push_str(&patch);
        files.push(json!({"path": f.path, "status": f.status.to_string(), "patch": patch}));
    }
    Ok(Outcome::new(
        json!({"from": across.from, "to": across.to, "files": files}),
        human,
    ))
}

pub async fn diff(a: &DiffArgs, cx: &Context) -> Result<Outcome, CliError> {
    let (settings, repo) = cx.open().await?;
    // The whitespace the app's diffs leave out in this repository.
    let ws = settings.repo(&repo.root).diff_whitespace;
    if let Some([from, to]) = a.between.as_deref() {
        return diff_between(&repo, from, to, &a.paths, ws).await;
    }
    let st = read_status(&repo).await?;
    let mut picked: Vec<&FileEntry> = if a.paths.is_empty() {
        st.files.iter().collect()
    } else {
        a.paths.iter().flat_map(|p| matching(&st, p)).collect()
    };
    picked.retain(|f| {
        if a.staged {
            f.is_staged()
        } else {
            f.is_unstaged()
        }
    });
    picked.dedup_by(|x, y| x.path == y.path);
    let mut files = Vec::new();
    let mut human = String::new();
    for f in picked {
        let source = match (&f.state, a.staged) {
            (_, true) => PatchSource::Staged {
                path: f.path.clone(),
            },
            (FileState::Untracked, false) => PatchSource::Untracked {
                path: f.path.clone(),
            },
            _ => PatchSource::Unstaged {
                path: f.path.clone(),
            },
        };
        let patch = repo
            .patch_with_context(&source, None, ws)
            .await
            .map_err(CliError::git)?;
        human.push_str(&patch);
        files.push(json!({"path": f.path, "patch": patch}));
    }
    Ok(Outcome::new(
        json!({"staged": a.staged, "files": files}),
        human.trim_end().to_string(),
    ))
}

pub async fn stage(a: &PathsArgs, stage: bool, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    if let Some(range) = &a.lines {
        return stage_lines(a, range, stage, &repo, cx).await;
    }
    if !a.all && a.paths.is_empty() {
        return Err(CliError::usage(
            "missing_paths",
            "name the files, or pass --all",
        ));
    }
    let st = read_status(&repo).await?;
    let wanted = |f: &&FileEntry| {
        if stage {
            f.is_unstaged()
        } else {
            f.is_staged()
        }
    };
    let affected: Vec<&FileEntry> = if a.all {
        st.files.iter().filter(wanted).collect()
    } else {
        let mut out = Vec::new();
        for p in &a.paths {
            let m = matching(&st, p);
            if m.is_empty() && !repo.root.join(p).exists() {
                return Err(CliError::new(
                    exit::NOT_FOUND,
                    "not_found",
                    format!("{p} is neither changed nor in the working folder"),
                ));
            }
            out.extend(m.into_iter().filter(wanted));
        }
        out
    };
    let paths: Vec<String> = affected.iter().map(|f| f.path.clone()).collect();
    if stage {
        // As the app asks before staging a file that still has conflict markers.
        let marked: Vec<&String> = paths
            .iter()
            .filter(|p| {
                repo.read_worktree_file(p)
                    .is_some_and(|t| crate::git::ops::has_conflict_markers(&t))
            })
            .collect();
        if !marked.is_empty() && !cx.yes {
            return Err(CliError::new(
                exit::PRECONDITION,
                "conflict_markers",
                format!(
                    "these files still have conflict markers: {}",
                    marked
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
            .hint("resolve them, or add --yes to stage them anyway"));
        }
    }
    let changed = !paths.is_empty();
    if changed {
        let r = match (stage, a.all) {
            (true, true) => repo.stage_all().await,
            (true, false) => repo.stage(&paths).await,
            (false, true) => repo.unstage_all().await,
            (false, false) => repo.unstage(&paths).await,
        };
        r.map_err(CliError::git)?;
    }
    let verb = if stage { "staged" } else { "unstaged" };
    let human = if changed {
        format!("{verb} {}", paths.join(", "))
    } else {
        format!("nothing to be {verb}")
    };
    Ok(Outcome::new(
        json!({"paths": paths, "changed": changed, "dry_run": cx.dry_run}),
        human,
    ))
}

pub async fn discard(a: &DiscardArgs, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let st = read_status(&repo).await?;
    let mut entries: Vec<&FileEntry> = Vec::new();
    for p in &a.paths {
        let m: Vec<&FileEntry> = matching(&st, p)
            .into_iter()
            .filter(|f| f.is_unstaged() || (a.staged && f.is_staged()))
            .filter(|f| !matches!(f.state, FileState::Ignored | FileState::Conflicted { .. }))
            .collect();
        if m.is_empty() {
            return Err(CliError::new(
                exit::NOT_FOUND,
                "not_found",
                format!("{p} has no changes to discard"),
            ));
        }
        entries.extend(m);
    }
    entries.dedup_by(|x, y| x.path == y.path);
    let lost: Vec<Value> = entries.iter().map(|f| file_json(f)).collect();
    let names: Vec<&str> = entries.iter().map(|f| f.path.as_str()).collect();
    cx.confirm(
        format!(
            "this throws away the changes to {} (untracked files are deleted)",
            names.join(", ")
        ),
        json!({"paths": names, "lost": lost}),
    )?;
    for f in &entries {
        repo.discard(f, a.staged).await.map_err(CliError::git)?;
    }
    Ok(Outcome::new(
        json!({"paths": names, "lost": lost, "dry_run": cx.dry_run}),
        format!(
            "{} {}",
            if cx.dry_run {
                "would discard"
            } else {
                "discarded"
            },
            names.join(", ")
        ),
    ))
}

pub async fn commit(a: &CommitArgs, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let message = match (&a.message, &a.file) {
        (Some(m), _) => m.clone(),
        (None, Some(f)) => std::fs::read_to_string(f).map_err(|e| {
            CliError::new(
                exit::NOT_FOUND,
                "not_found",
                format!("could not read {}: {e}", f.display()),
            )
        })?,
        (None, None) if a.amend => repo.last_message().await.map_err(CliError::git)?,
        (None, None) => {
            return Err(CliError::usage(
                "missing_message",
                "give the message with -m or --file",
            ));
        }
    };
    if message.trim().is_empty() {
        return Err(CliError::usage("missing_message", "the message is empty"));
    }
    if a.amend || a.no_verify {
        let what = match (a.amend, a.no_verify) {
            (true, true) => "this replaces the last commit and skips the commit hooks",
            (true, false) => "this replaces the last commit (a pushed one then needs a force push)",
            _ => "this skips the pre-commit and commit-msg hooks",
        };
        cx.confirm(what, json!({"amend": a.amend, "no_verify": a.no_verify}))?;
    }
    if a.all {
        repo.stage_all().await.map_err(CliError::git)?;
    }
    if !a.amend && !a.all && !cx.dry_run {
        let st = read_status(&repo).await?;
        if st.staged().next().is_none() {
            return Err(CliError::new(
                exit::PRECONDITION,
                "nothing_staged",
                "nothing is staged to commit",
            )
            .hint("stage files first, or pass --all"));
        }
    }
    let opts = crate::git::ops::CommitOptions {
        amend: a.amend,
        skip_hooks: a.no_verify,
    };
    let progress = Progress::default();
    repo.commit_streamed(&message, opts, &progress)
        .await
        .map_err(CliError::git)?;
    if cx.dry_run {
        return Ok(Outcome::new(
            json!({"id": null, "subject": message.lines().next(), "amend": a.amend, "dry_run": true}),
            "would commit",
        ));
    }
    let head = one_commit(&repo, "HEAD").await;
    let id = head.as_ref().map(|c| c.id.clone());
    let subject = head.as_ref().map(|c| c.subject.clone());
    let human = format!(
        "committed {} {}",
        id.as_deref()
            .map(|i| crate::git::oid::short(i, repo.abbrev))
            .unwrap_or(""),
        subject.as_deref().unwrap_or("")
    );
    Ok(Outcome::new(
        json!({"id": id, "subject": subject, "amend": a.amend, "dry_run": false}),
        human,
    ))
}

/// `A-B` or `A` as an inclusive line range. Pure.
pub fn parse_lines(s: &str) -> Option<(usize, usize)> {
    let (a, b) = s.split_once('-').unwrap_or((s, s));
    let (a, b) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (a >= 1 && a <= b).then_some((a, b))
}

/// `stage PATH --lines A-B` / `unstage PATH --lines A-B` (N2c): the same partial patch the
/// app's line selection applies.
async fn stage_lines(
    a: &PathsArgs,
    range: &str,
    stage: bool,
    repo: &crate::git::repo::Repo,
    cx: &Context,
) -> Result<Outcome, CliError> {
    let [path] = a.paths.as_slice() else {
        return Err(CliError::usage(
            "one_path",
            "--lines takes exactly one file",
        ));
    };
    let Some((from, to)) = parse_lines(range) else {
        return Err(CliError::usage(
            "bad_lines",
            "--lines takes A-B or A, line numbers from 1",
        ));
    };
    let n = repo
        .stage_lines(path, from, to, stage)
        .await
        .map_err(CliError::git)?;
    let verb = if stage { "staged" } else { "unstaged" };
    let data = serde_json::json!({
        "path": path,
        "from": from,
        "to": to,
        "lines": n,
        "changed": n > 0,
        "dry_run": cx.dry_run,
    });
    let human = if n == 0 {
        format!("no changed lines {from}-{to} in {path}")
    } else {
        format!("{verb} {n} changed line(s) of {path}")
    };
    Ok(Outcome::new(data, human))
}

#[cfg(test)]
mod line_tests {
    #[test]
    fn line_ranges_parse() {
        use super::parse_lines;
        assert_eq!(parse_lines("3"), Some((3, 3)));
        assert_eq!(parse_lines("3-7"), Some((3, 7)));
        assert_eq!(parse_lines("7-3"), None);
        assert_eq!(parse_lines("0"), None);
        assert_eq!(parse_lines("x"), None);
    }
}
