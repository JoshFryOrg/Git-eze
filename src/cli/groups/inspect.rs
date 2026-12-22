//! Conflicts, submodules, Git LFS, commit search, blame, compare and a file's preview summary:
//! the same `git::conflict`, `git::submodule`, `git::lfs`, `git::search`, `git::blame`,
//! `git::compare` and `app::file_preview` calls the app makes.

use serde_json::{Value, json};

use crate::cli::args::{
    BlameArgs, ConflictCmd, LfsCmd, SearchArgs, SearchField, ShowArgs, SideArg, SubmoduleCmd,
};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::groups::work::{check_rev, commit_json, one_commit};
use crate::cli::output::{CliError, Outcome};
use crate::git::conflict::{ConflictKind, Doc, Side};
use crate::git::repo::Repo;
use crate::git::runner::Progress;
use crate::git::submodule::SubState;

fn done(cx: &Context, mut data: Value, human: String) -> Result<Outcome, CliError> {
    data["dry_run"] = json!(cx.dry_run);
    Ok(Outcome::new(data, human))
}

fn check_path(path: &str) -> Result<(), CliError> {
    if path.is_empty() || path.starts_with('-') {
        return Err(CliError::usage(
            "bad_path",
            format!("{path:?} is not a path"),
        ));
    }
    Ok(())
}

fn kind_word(k: ConflictKind) -> &'static str {
    match k {
        ConflictKind::Text => "text",
        ConflictKind::Binary => "binary",
        ConflictKind::DeletedByUs => "deleted_by_us",
        ConflictKind::DeletedByThem => "deleted_by_them",
        ConflictKind::AddedByUs => "added_by_us",
        ConflictKind::AddedByThem => "added_by_them",
        ConflictKind::BothDeleted => "both_deleted",
        ConflictKind::Submodule => "submodule",
    }
}

/// The path must be in conflict now.
async fn in_conflict(repo: &Repo, path: &str) -> Result<(), CliError> {
    check_path(path)?;
    let list = repo.unmerged().await.map_err(CliError::git)?;
    if !list.iter().any(|u| u.path == path) {
        return Err(CliError::new(
            exit::NOT_FOUND,
            "not_in_conflict",
            format!("{path} is not in conflict"),
        )
        .hint("`git-eze-cli conflict list` names the files in conflict"));
    }
    Ok(())
}

pub async fn conflict(cmd: &ConflictCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    match cmd {
        ConflictCmd::List => {
            let list = repo.unmerged().await.map_err(CliError::git)?;
            let mut rows = Vec::new();
            let mut human = Vec::new();
            for u in &list {
                let c = repo.conflict(&u.path).await.map_err(CliError::git)?;
                let markers = match (&c.kind, &c.worktree) {
                    (ConflictKind::Text, Some(bytes)) => {
                        Doc::parse(bytes, c.marker_size).conflicts()
                    }
                    _ => 0,
                };
                human.push(format!(
                    "{} ({}, {markers} left)",
                    u.path,
                    kind_word(c.kind)
                ));
                rows.push(json!({
                    "path": u.path, "kind": kind_word(c.kind), "markers": markers,
                    "base": u.base.is_some(), "ours": u.ours.is_some(), "theirs": u.theirs.is_some(),
                }));
            }
            let human = if human.is_empty() {
                "no conflicts".to_string()
            } else {
                human.join("\n")
            };
            Ok(Outcome::new(json!({"conflicts": rows}), human))
        }
        ConflictCmd::Take { side, path } => {
            in_conflict(&repo, path).await?;
            let (side, word) = match side {
                SideArg::Ours => (Side::Ours, "ours"),
                SideArg::Theirs => (Side::Theirs, "theirs"),
            };
            repo.take_side(path, side).await.map_err(CliError::git)?;
            done(
                cx,
                json!({"path": path, "side": word}),
                format!("took {word} for {path}"),
            )
        }
        ConflictCmd::Resolve { path } => {
            in_conflict(&repo, path).await?;
            let marked = repo
                .read_worktree_file(path)
                .is_some_and(|t| crate::git::ops::has_conflict_markers(&t));
            if marked && !cx.yes {
                return Err(CliError::new(
                    exit::PRECONDITION,
                    "conflict_markers",
                    format!("{path} still has conflict markers"),
                )
                .hint("resolve them, or add --yes to mark it resolved anyway"));
            }
            repo.keep_file(path).await.map_err(CliError::git)?;
            done(cx, json!({"path": path}), format!("resolved {path}"))
        }
        ConflictCmd::Unresolve { path } => {
            check_path(path)?;
            cx.confirm(
                format!("{path}'s content would be replaced by the conflict markers"),
                json!({"path": path}),
            )?;
            repo.reopen_conflict(path).await.map_err(CliError::git)?;
            done(
                cx,
                json!({"path": path}),
                format!("{path} is in conflict again"),
            )
        }
    }
}

fn sub_state(s: SubState) -> &'static str {
    match s {
        SubState::UpToDate => "up_to_date",
        SubState::NotInitialised => "not_initialised",
        SubState::OutOfDate => "out_of_date",
        SubState::Conflicted => "conflicted",
    }
}

pub async fn submodule(cmd: &SubmoduleCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    match cmd {
        SubmoduleCmd::List => {
            let list = repo.submodules().await.map_err(CliError::git)?;
            let human = list
                .iter()
                .map(|s| {
                    format!(
                        "{} {} ({})",
                        s.path,
                        crate::git::oid::short(&s.commit, repo.abbrev),
                        sub_state(s.state)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            let rows: Vec<Value> = list
                .iter()
                .map(|s| json!({"path": s.path, "commit": s.commit, "state": sub_state(s.state)}))
                .collect();
            Ok(Outcome::new(json!({"submodules": rows}), human))
        }
        SubmoduleCmd::Update { path } => {
            if let Some(p) = path {
                check_path(p)?;
            }
            repo.update_submodules(path.as_deref(), &Progress::default())
                .await
                .map_err(CliError::git)?;
            done(cx, json!({"path": path}), "submodules updated".into())
        }
    }
}

/// git lfs must be installed for everything but `status`.
async fn need_lfs(repo: &Repo) -> Result<String, CliError> {
    repo.lfs_version().await.ok_or_else(|| {
        CliError::new(
            exit::TOOL_MISSING,
            "tool_missing",
            "git lfs is not installed",
        )
        .hint("install Git LFS (https://git-lfs.com), then run `git lfs install`")
    })
}

fn attributes(repo: &Repo) -> String {
    std::fs::read_to_string(repo.root.join(".gitattributes")).unwrap_or_default()
}

pub async fn lfs(cmd: &LfsCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    match cmd {
        LfsCmd::Status => {
            let version = repo.lfs_version().await;
            let patterns = crate::git::lfs::tracked_patterns(&attributes(&repo));
            let used = repo.uses_lfs();
            let files: Vec<Value> = if version.is_some() && used {
                repo.lfs_files().await
                    .map_err(CliError::git)?
                    .iter()
                    .map(|f| json!({"path": f.name, "oid": f.oid, "size": f.size, "downloaded": f.downloaded}))
                    .collect()
            } else {
                Vec::new()
            };
            let human = match &version {
                None => "git lfs is not installed".to_string(),
                Some(v) => format!(
                    "{v}\nused here: {}\npatterns: {}\nfiles: {}",
                    if used { "yes" } else { "no" },
                    if patterns.is_empty() {
                        "(none)".into()
                    } else {
                        patterns.join(" ")
                    },
                    files.len()
                ),
            };
            Ok(Outcome::new(
                json!({"installed": version.is_some(), "version": version, "used": used,
                    "patterns": patterns, "files": files}),
                human,
            ))
        }
        LfsCmd::Track { pattern } | LfsCmd::Untrack { pattern } => {
            need_lfs(&repo).await?;
            check_path(pattern)?;
            let track = matches!(cmd, LfsCmd::Track { .. });
            let had = crate::git::lfs::tracked_patterns(&attributes(&repo)).contains(pattern);
            let changed = had != track;
            if changed {
                if track {
                    repo.lfs_track(pattern).await
                } else {
                    repo.lfs_untrack(pattern).await
                }
                .map_err(CliError::git)?;
            }
            let verb = if track { "tracking" } else { "not tracking" };
            done(
                cx,
                json!({"pattern": pattern, "changed": changed}),
                format!("{verb} {pattern}"),
            )
        }
        LfsCmd::Locks => {
            need_lfs(&repo).await?;
            let locks = repo.lfs_locks().await.map_err(CliError::git)?;
            let human = locks
                .iter()
                .map(|l| {
                    format!(
                        "{} ({}{})",
                        l.path,
                        l.owner,
                        if l.ours { ", yours" } else { "" }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            let rows: Vec<Value> = locks
                .iter()
                .map(|l| json!({"id": l.id, "path": l.path, "owner": l.owner, "ours": l.ours}))
                .collect();
            Ok(Outcome::new(json!({"locks": rows}), human))
        }
        LfsCmd::Lock { path } => {
            need_lfs(&repo).await?;
            check_path(path)?;
            repo.lfs_lock(path).await.map_err(CliError::git)?;
            done(cx, json!({"path": path}), format!("locked {path}"))
        }
        LfsCmd::Unlock { path, force } => {
            need_lfs(&repo).await?;
            check_path(path)?;
            if *force {
                cx.confirm(
                    format!("someone else's lock on {path} would be broken"),
                    json!({"path": path, "force": true}),
                )?;
            }
            repo.lfs_unlock(path, *force).await.map_err(CliError::git)?;
            done(
                cx,
                json!({"path": path, "force": force}),
                format!("unlocked {path}"),
            )
        }
    }
}

fn field(a: &SearchArgs) -> crate::git::search::Field {
    use crate::git::search::Field;
    if a.author {
        return Field::Author;
    }
    match a.field {
        SearchField::Message => Field::Message,
        SearchField::Author => Field::Author,
        SearchField::Id => Field::Id,
        SearchField::Changes => Field::Changes,
        SearchField::ChangedLines => Field::ChangedLines,
        SearchField::Path => Field::Path,
    }
}

pub async fn search(a: &SearchArgs, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let q = crate::git::search::Query {
        text: a.text.clone(),
        field: field(a),
        match_case: a.match_case,
        regex: a.regex,
        whole_word: a.whole_word,
    };
    if q.is_empty() {
        return Err(CliError::usage("empty_search", "the search text is empty"));
    }
    let walk = crate::git::log::Walk::default();
    let (ids, more) = repo
        .search(&q, &walk, &[], 0, &Progress::default())
        .await
        .map_err(CliError::git)?;
    let more = more || ids.len() > a.limit;
    let mut commits = Vec::new();
    for id in ids.iter().take(a.limit) {
        if let Some(c) = one_commit(&repo, id).await {
            commits.push(c);
        }
    }
    let human = commits
        .iter()
        .map(|c| {
            format!(
                "{} {}",
                crate::git::oid::short(&c.id, repo.abbrev),
                c.subject
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Outcome::new(
        json!({"query": a.text, "commits": commits.iter().map(commit_json).collect::<Vec<_>>(), "more": more}),
        human,
    ))
}

pub async fn blame(a: &BlameArgs, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    check_path(&a.path)?;
    if let Some(r) = &a.rev {
        check_rev(r)?;
    }
    let b = repo
        .blame(a.rev.as_deref(), &a.path, a.ignore_whitespace)
        .await
        .map_err(CliError::git)?;
    let mut human = Vec::new();
    let lines: Vec<Value> = b
        .lines
        .iter()
        .map(|l| {
            let c = &b.commits[l.commit];
            human.push(format!(
                "{} {:>5} {}",
                crate::git::oid::short(&c.id, repo.abbrev),
                l.line,
                l.text
            ));
            json!({"line": l.line, "id": c.id, "author": c.author, "author_time": c.author_time,
                "summary": c.summary, "text": l.text})
        })
        .collect();
    Ok(Outcome::new(
        json!({"path": a.path, "rev": a.rev, "lines": lines}),
        human.join("\n"),
    ))
}

/// One side of a preview, for `--json`: built here, never the internal type as is.
fn preview_json(side: &crate::app::file_preview::Side) -> Value {
    use crate::app::file_preview::Detail;
    let mut v = json!({"kind": side.kind.name(), "size": side.size, "complete": side.complete});
    match &side.detail {
        Detail::None => {}
        Detail::Lfs { oid, size } => v["lfs"] = json!({"oid": oid, "size": size}),
        Detail::Image { width, height } => v["image"] = json!({"width": width, "height": height}),
        Detail::Video(i) => {
            v["video"] = json!({"duration_ms": i.duration_ms, "width": i.width, "height": i.height})
        }
        Detail::Pdf(p) => {
            v["pdf"] = json!({"pages": p.pages, "title": p.title, "version": p.version})
        }
        Detail::Font(f) => {
            v["font"] =
                json!({"family": f.family, "style": f.style, "glyphs": f.glyphs, "fonts": f.fonts})
        }
        Detail::Archive(Ok(l)) => {
            v["archive"] = json!({"files": l.entries.len(), "cut_short": l.cut_short})
        }
        Detail::Archive(Err(e)) => {
            v["archive"] = json!({"error": match e {
                crate::app::file_preview::archive::ArchiveError::Truncated => "truncated",
                crate::app::file_preview::archive::ArchiveError::Damaged => "damaged",
            }})
        }
    }
    v
}

/// What one file's change in a commit is, as the app's preview summarises it.
pub async fn show(a: &ShowArgs, cx: &Context) -> Result<Outcome, CliError> {
    use crate::app::file_preview::archive::{Change, diff_entries};
    use crate::app::file_preview::load::{Source, load_pair_at};
    use crate::app::file_preview::{Detail, Side};
    let (_, repo) = cx.open().await?;
    check_rev(&a.rev)?;
    check_path(&a.path)?;
    let commit = one_commit(&repo, &a.rev).await.ok_or_else(|| {
        CliError::new(
            exit::NOT_FOUND,
            "not_found",
            format!("no commit {:?}", a.rev),
        )
    })?;
    let pair = load_pair_at(
        &repo,
        Some((Source::Rev(format!("{}^", commit.id)), a.path.clone())),
        Some((Source::Rev(commit.id.clone()), a.path.clone())),
        a.whole,
    )
    .await;
    let side = |s: &Option<Result<crate::app::file_preview::load::Loaded, _>>| -> Result<Option<Side>, CliError> {
        match s {
            None => Ok(None),
            Some(Ok(l)) => Ok(Some(l.side.clone())),
            Some(Err(crate::app::file_preview::load::ReadError::Git(e))) => {
                Err(CliError::new(exit::REFUSED, "refused", e.clone()))
            }
            Some(Err(crate::app::file_preview::load::ReadError::File(r))) => Err(CliError::new(
                exit::REFUSED,
                "refused",
                format!("{r:?}"),
            )),
        }
    };
    let (old, new) = (side(&pair.old)?, side(&pair.new)?);
    if old.is_none() && new.is_none() {
        return Err(CliError::new(
            exit::NOT_FOUND,
            "not_found",
            format!("{} is not in {} or its parent", a.path, a.rev),
        ));
    }
    let entries = match (
        old.as_ref().map(|s| &s.detail),
        new.as_ref().map(|s| &s.detail),
    ) {
        (Some(Detail::Archive(Ok(o))), Some(Detail::Archive(Ok(n)))) => Some(
            diff_entries(&o.entries, &n.entries)
                .into_iter()
                .map(|c| {
                    json!({"path": c.path, "change": match c.change {
                        Change::Added => "added",
                        Change::Removed => "removed",
                        Change::Modified => "modified",
                    }, "old_size": c.old_size, "new_size": c.new_size})
                })
                .collect::<Vec<_>>(),
        ),
        _ => None,
    };
    let line = |s: &Option<Side>| {
        s.as_ref().map_or("-".to_string(), |s| {
            format!("{} {}", s.kind.name(), crate::git::lfs::human_size(s.size))
        })
    };
    let human = format!("{}: {} -> {}", a.path, line(&old), line(&new));
    Ok(Outcome::new(
        json!({
            "rev": commit.id,
            "path": a.path,
            "old": old.as_ref().map(preview_json),
            "new": new.as_ref().map(preview_json),
            "entries": entries,
        }),
        human,
    ))
}

pub async fn compare(a: &str, b: &str, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    for r in [a, b] {
        check_rev(r)?;
        repo.resolve_commit(r).await.map_err(|_| {
            CliError::new(
                exit::NOT_FOUND,
                "not_found",
                format!("{r:?} names no commit"),
            )
        })?;
    }
    let c = repo.compare(a, b).await.map_err(CliError::git)?;
    let files: Vec<Value> = c
        .files
        .iter()
        .map(|f| json!({"status": f.status.to_string(), "path": f.path, "old_path": f.old_path}))
        .collect();
    let mut human = vec![format!(
        "{} only in {a}, {} only in {b}, {} files differ",
        c.count_a,
        c.count_b,
        c.files.len()
    )];
    human.extend(c.files.iter().map(|f| format!("{} {}", f.status, f.path)));
    Ok(Outcome::new(
        json!({"a": a, "b": b, "files": files,
            "only_a": c.only_a.iter().map(commit_json).collect::<Vec<_>>(),
            "only_b": c.only_b.iter().map(commit_json).collect::<Vec<_>>(),
            "count_a": c.count_a, "count_b": c.count_b}),
        human.join("\n"),
    ))
}
