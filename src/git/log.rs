//! Parser for the commit list behind the graph: `git log` with a fixed, separator-delimited format.

use super::GitError;

/// Field separator (ASCII unit separator) and record separator (ASCII record separator): neither can
/// appear in a hash, a name, an email, a timestamp or a ref list, and a subject never contains them in
/// practice. A subject that did would only shift its own record, which the parser rejects.
const FS: char = '\u{1f}';
const RS: char = '\u{1e}';

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    /// Author time, seconds since the Unix epoch.
    pub author_time: i64,
    pub subject: String,
}

/// `--format` producing what [`parse`] reads: `%H %P %an %ae %at %s`.
pub const FORMAT: &str = "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%s%x1e";

/// What the graph walks and shows: every branch, remote branch and tag (the default), or only
/// some refs ("show only this branch"), with refs hidden, and author and date limits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Walk {
    /// Show only these refs (full names, `refs/heads/main`); empty means every branch, remote
    /// branch and tag.
    pub only: Vec<String>,
    /// Refs left out of the walk (full names). Their commits still show when another ref reaches
    /// them.
    pub hide: Vec<String>,
    /// Only commits whose author name or email contains this text (any case).
    pub author: Option<String>,
    /// Only commits authored on or after this day (`YYYY-MM-DD`).
    pub since: Option<String>,
    /// Only commits authored on or before this day (`YYYY-MM-DD`).
    pub until: Option<String>,
    /// Follow only the first parent of merges (the mainline).
    pub first_parent: bool,
    /// Only merge commits.
    pub merges_only: bool,
    /// Also walk private refs other tools keep (from the `show_private_refs` setting).
    pub private_refs: bool,
}

impl Walk {
    /// No filter or mode in force (the private-refs setting is not a filter).
    pub fn is_default(&self) -> bool {
        *self
            == Walk {
                private_refs: self.private_refs,
                ..Walk::default()
            }
    }

    /// Author and date limits drop commits from the middle of history, so the rows no longer
    /// join up: the graph shows them as a plain list.
    pub fn keeps_lines(&self) -> bool {
        self.author.is_none() && self.since.is_none() && self.until.is_none() && !self.merges_only
    }

    /// The revisions to walk. HEAD is walked only when nothing is hidden or soloed, since it
    /// would bring a hidden branch back; `extra` tips (stashes) only for the full walk.
    pub fn revs(&self, with_head: bool, extra: &[String]) -> Vec<String> {
        if !self.only.is_empty() {
            return self.only.clone();
        }
        let mut args = Vec::new();
        if self.private_refs {
            // Every ref but the stash (its bookkeeping commits are added as `extra` tips and
            // trimmed); hidden refs are excluded by their full names, which `--all` takes.
            for h in &self.hide {
                args.push(format!("--exclude={h}"));
            }
            args.push("--exclude=refs/stash".into());
            // The app's own backups (`git::backup`) are listed in the timeline, never drawn.
            args.push(format!("--exclude={}*", super::backup::PREFIX));
            args.push("--all".into());
            args.extend(extra.iter().cloned());
            return args;
        }
        // `--exclude` applies to the next `--branches` / `--remotes` / `--tags` only, and takes
        // the name without that option's prefix.
        for (prefix, opt) in [
            ("refs/heads/", "--branches"),
            ("refs/remotes/", "--remotes"),
            ("refs/tags/", "--tags"),
        ] {
            for h in &self.hide {
                if let Some(short) = h.strip_prefix(prefix) {
                    args.push(format!("--exclude={short}"));
                }
            }
            args.push(opt.to_string());
        }
        if with_head && self.hide.is_empty() {
            args.push("HEAD".into());
        }
        args.extend(extra.iter().cloned());
        args
    }

    /// Author and date limits, as `git log` options.
    pub fn limits(&self) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(a) = &self.author {
            args.push(format!("--author={}", escape_regex(a)));
            args.push("--regexp-ignore-case".into());
        }
        if let Some(d) = &self.since {
            args.push(format!("--since={d} 00:00:00"));
        }
        if let Some(d) = &self.until {
            args.push(format!("--until={d} 23:59:59"));
        }
        if self.first_parent {
            args.push("--first-parent".into());
        }
        if self.merges_only {
            args.push("--merges".into());
        }
        args
    }
}

/// Escapes the characters git's basic regular expressions treat specially, so user text is
/// matched as typed.
pub fn escape_regex(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\.[]*^$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A day typed as `YYYY-MM-DD` (what the date filter takes).
pub fn is_day(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        && (1..=12).contains(&text[5..7].parse::<u32>().unwrap_or(0))
        && (1..=31).contains(&text[8..10].parse::<u32>().unwrap_or(0))
}

/// Arguments for one page of the graph: what `walk` shows, HEAD and `extra` tips (the stashes, so
/// each sits where it was made), date order (children still before parents; branches interleave by commit date, as the maintainer asked, 2026-12-17), `skip`..`skip+count`.
pub fn page_args(
    walk: &Walk,
    skip: usize,
    count: usize,
    with_head: bool,
    extra: &[String],
) -> Vec<String> {
    // Branches, remote branches, tags and HEAD: not `--all`, which would also walk private refs
    // other tools keep under refs/ (stash, notes, editor checkpoints).
    let mut args: Vec<String> = vec!["-c".into(), "core.quotepath=false".into(), "log".into()];
    args.extend(walk.revs(with_head, extra));
    args.extend(walk.limits());
    args.extend([
        "--date-order".into(),
        "--no-color".into(),
        FORMAT.into(),
        format!("--skip={skip}"),
        format!("--max-count={count}"),
        // Revisions end here, so a file named `HEAD` is never taken for one.
        "--".into(),
    ]);
    args
}

/// Arguments to count every commit the graph would list for `walk` (all pages together), so the
/// scrollbar can span the whole history before the later pages are read.
pub fn count_args(walk: &Walk, with_head: bool, extra: &[String]) -> Vec<String> {
    let mut args: Vec<String> = vec!["rev-list".into(), "--count".into()];
    args.extend(walk.revs(with_head, extra));
    args.extend(walk.limits());
    args.push("--".into());
    args
}

/// Drops a stash's bookkeeping commits (its staged state and untracked files) from a page, and
/// cuts the stash commit's parents down to the commit it was made on, so the graph shows each stash
/// as one node beside its base. Returns the commits kept.
pub fn hide_stash_internals(
    commits: Vec<Commit>,
    stashes: &[crate::git::stash::Stash],
) -> Vec<Commit> {
    if stashes.is_empty() {
        return commits;
    }
    let hidden: std::collections::HashSet<&str> = stashes
        .iter()
        .flat_map(|s| s.internal.iter().map(String::as_str))
        .collect();
    commits
        .into_iter()
        .filter(|c| !hidden.contains(c.id.as_str()))
        .map(|mut c| {
            if let Some(s) = stashes.iter().find(|s| s.id == c.id) {
                c.parents = vec![s.base.clone()];
            }
            c
        })
        .collect()
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Commit>, GitError> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    for rec in text.split(RS) {
        let rec = rec.trim_start_matches(['\n', '\r']);
        if rec.is_empty() {
            continue;
        }
        let f: Vec<&str> = rec.split(FS).collect();
        if f.len() != 6 || !super::oid::is_full_id(f[0]) {
            return Err(GitError::Parse {
                what: "log",
                detail: rec.chars().take(200).collect(),
            });
        }
        out.push(Commit {
            id: f[0].to_string(),
            parents: f[1]
                .split(' ')
                .filter(|p| !p.is_empty())
                .map(String::from)
                .collect(),
            author_name: f[2].to_string(),
            author_email: f[3].to_string(),
            author_time: f[4].parse().map_err(|_| GitError::Parse {
                what: "log",
                detail: format!("bad time {}", f[4]),
            })?,
            subject: f[5].to_string(),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(c: char) -> String {
        c.to_string().repeat(40)
    }

    #[test]
    fn count_args_count_what_the_pages_list() {
        let args = count_args(&Walk::default(), true, &["s1".to_string()]);
        assert_eq!(&args[..2], ["rev-list", "--count"]);
        assert!(args.contains(&"s1".to_string()));
        assert_eq!(args.last().map(String::as_str), Some("--"));
        assert!(!args.iter().any(|a| a.starts_with("--skip")));
    }

    #[test]
    fn parses_merges_and_roots() {
        let input = format!(
            "{a}\u{1f}{b} {c}\u{1f}Ann\u{1f}ann@x\u{1f}1700000000\u{1f}Merge it\u{1e}\n\
             {b}\u{1f}\u{1f}Bo B\u{1f}bo@x\u{1f}1600000000\u{1f}root: with | pipes\u{1e}\n",
            a = h('a'),
            b = h('b'),
            c = h('c')
        );
        let c = parse(input.as_bytes()).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].parents, vec![h('b'), h('c')]);
        assert!(c[1].parents.is_empty());
        assert_eq!(c[1].subject, "root: with | pipes");
        assert_eq!(c[1].author_time, 1_600_000_000);
    }

    #[test]
    fn stash_bookkeeping_is_hidden() {
        let c = |id: &str, parents: &[&str]| Commit {
            id: id.into(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            author_name: String::new(),
            author_email: String::new(),
            author_time: 0,
            subject: String::new(),
        };
        let stash = crate::git::stash::Stash {
            id: "w".into(),
            base: "b".into(),
            internal: vec!["i".into(), "u".into()],
            selector: "stash@{0}".into(),
            time: 0,
            message: "On main: x".into(),
        };
        let page = vec![
            c("w", &["b", "i", "u"]),
            c("i", &["b"]),
            c("u", &[]),
            c("b", &[]),
        ];
        let kept = hide_stash_internals(page, &[stash]);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].parents, ["b"]);
    }

    #[test]
    fn walk_args() {
        let all = Walk::default();
        assert_eq!(
            all.revs(true, &["s".into()]),
            ["--branches", "--remotes", "--tags", "HEAD", "s"]
        );
        let all = Walk {
            hide: vec!["refs/heads/x".into()],
            private_refs: true,
            first_parent: true,
            merges_only: true,
            ..Default::default()
        };
        assert_eq!(
            all.revs(true, &["s".into()]),
            [
                "--exclude=refs/heads/x",
                "--exclude=refs/stash",
                "--exclude=refs/git-eze/backup/*",
                "--all",
                "s"
            ]
        );
        assert_eq!(all.limits(), ["--first-parent", "--merges"]);
        assert!(!all.keeps_lines(), "merges only drops the commits between");
        assert!(
            Walk {
                private_refs: true,
                ..Default::default()
            }
            .is_default()
        );
        assert!(
            Walk {
                first_parent: true,
                ..Default::default()
            }
            .keeps_lines()
        );
        let solo = Walk {
            only: vec!["refs/heads/feature/x".into()],
            ..Default::default()
        };
        assert_eq!(solo.revs(true, &["s".into()]), ["refs/heads/feature/x"]);
        let hide = Walk {
            hide: vec![
                "refs/heads/feature/x".into(),
                "refs/remotes/up/stream/main".into(),
                "refs/tags/v1".into(),
            ],
            ..Default::default()
        };
        assert_eq!(
            hide.revs(true, &[]),
            [
                "--exclude=feature/x",
                "--branches",
                "--exclude=up/stream/main",
                "--remotes",
                "--exclude=v1",
                "--tags"
            ]
        );
        let lim = Walk {
            author: Some("a.b[c]".into()),
            since: Some("2026-01-02".into()),
            until: Some("2026-03-04".into()),
            ..Default::default()
        };
        assert!(!lim.keeps_lines());
        assert_eq!(
            lim.limits(),
            [
                "--author=a\\.b\\[c\\]",
                "--regexp-ignore-case",
                "--since=2026-01-02 00:00:00",
                "--until=2026-03-04 23:59:59"
            ]
        );
        let args = page_args(&lim, 5, 10, true, &[]);
        assert_eq!(args.last().unwrap(), "--");
        assert!(args.contains(&"--skip=5".to_string()));
    }

    #[test]
    fn days() {
        assert!(is_day("2026-12-14"));
        assert!(!is_day("2026-13-01"));
        assert!(!is_day("26-12-14"));
        assert!(!is_day("2026/12/14"));
    }

    #[test]
    fn empty_repo_gives_nothing() {
        assert!(parse(b"").unwrap().is_empty());
    }

    #[test]
    fn rejects_short_records() {
        assert!(parse("abc\u{1f}x\u{1e}".as_bytes()).is_err());
    }
}
