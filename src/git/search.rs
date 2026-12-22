//! Commit search: which commits of the graph's walk match a message, author, id, change or path.
//! The search runs `git log` over the same revisions as the graph, in the same order, printing
//! only ids, so the results line up with the graph's rows.

use super::log::Walk;
use super::repo::Repo;
use super::runner::Progress;
use super::{GitError, Mode};

/// Matches read per page of results.
pub const PAGE: usize = 500;

/// What the search text is matched against.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Field {
    /// The whole commit message (`--grep`).
    #[default]
    Message,
    /// Author name or email (`--author`).
    Author,
    /// The start of the commit id.
    Id,
    /// Commits that change how many times the text appears in a file (`-S`).
    Changes,
    /// Commits whose changed lines match a pattern (`-G`, always a regular expression).
    ChangedLines,
    /// Commits that touch a file or folder (a pathspec after `--`).
    Path,
}

impl Field {
    pub const ALL: [Field; 6] = [
        Field::Message,
        Field::Author,
        Field::Id,
        Field::Changes,
        Field::ChangedLines,
        Field::Path,
    ];
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Query {
    pub text: String,
    pub field: Field,
    pub match_case: bool,
    /// Read the text as an extended regular expression rather than literally.
    pub regex: bool,
    /// Match whole words only (message and author; git has no portable word boundary, so git
    /// finds the text and [`keep_whole_words`] drops the rest).
    pub whole_word: bool,
}

impl Query {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// Whole-word matching applies (literal message or author search).
    pub fn words(&self) -> bool {
        self.whole_word && !self.regex && matches!(self.field, Field::Message | Field::Author)
    }

    /// An id search only takes hex digits.
    pub fn id_prefix(&self) -> Option<String> {
        let t = self.text.trim().to_ascii_lowercase();
        (self.field == Field::Id && !t.is_empty() && super::oid::is_id_prefix(&t)).then_some(t)
    }
}

/// Arguments for one page of results: matching ids, newest first in the graph's order,
/// `skip`..`skip+count`. An id search lists every id in the walk (git cannot match an id prefix
/// itself) and is filtered by [`parse_ids`]; it is not paged.
pub fn args(
    q: &Query,
    walk: &Walk,
    with_head: bool,
    extra: &[String],
    skip: usize,
    count: usize,
) -> Vec<String> {
    let mut a: Vec<String> = vec!["-c".into(), "core.quotepath=false".into(), "log".into()];
    a.extend(walk.revs(with_head, extra));
    a.extend(walk.limits());
    let words = q.words();
    a.extend([
        "--date-order".into(),
        if words {
            // Id, author, message, separated by NUL; records end with RS.
            "--format=%H%x00%an <%ae>%x00%B%x1e".into()
        } else {
            "--format=%H".into()
        },
    ]);
    let text = q.text.trim().to_string();
    let case = |a: &mut Vec<String>| {
        if !q.match_case {
            a.push("--regexp-ignore-case".into());
        }
    };
    let kind = |a: &mut Vec<String>| {
        a.push(if q.regex {
            "--extended-regexp".into()
        } else {
            "--fixed-strings".into()
        });
    };
    let mut path = None;
    match q.field {
        Field::Message => {
            a.push(format!("--grep={text}"));
            case(&mut a);
            kind(&mut a);
        }
        Field::Author => {
            a.push(format!("--author={text}"));
            case(&mut a);
            kind(&mut a);
        }
        Field::Id => {}
        Field::Changes => {
            a.push(format!("-S{text}"));
            if q.regex {
                a.push("--pickaxe-regex".into());
            }
            case(&mut a);
        }
        Field::ChangedLines => {
            a.push(format!("-G{text}"));
            case(&mut a);
        }
        Field::Path => {
            path = Some(if q.match_case {
                text
            } else {
                format!(":(icase){text}")
            });
        }
    }
    if q.field != Field::Id {
        a.push(format!("--skip={skip}"));
        a.push(format!("--max-count={count}"));
    }
    a.push("--".into());
    a.extend(path);
    a
}

/// Reads whole-word search output (`%H NUL author NUL message RS`) into the ids whose author or
/// message holds the text as a whole word.
pub fn keep_whole_words(bytes: &[u8], q: &Query) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let needle = q.text.trim();
    text.split('\x1e')
        .filter_map(|rec| {
            let mut parts = rec.trim_start_matches(['\n', '\r']).splitn(3, '\0');
            let id = parts.next()?.trim();
            let author = parts.next()?;
            let message = parts.next().unwrap_or("");
            let hay = if q.field == Field::Author {
                author
            } else {
                message
            };
            (super::oid::is_full_id(id)
                && crate::app::find::contains_word(hay, needle, q.match_case))
            .then(|| id.to_string())
        })
        .collect()
}

/// Reads `--format=%H` output into ids, keeping only those starting with `prefix` when given.
pub fn parse_ids(bytes: &[u8], prefix: Option<&str>) -> Result<Vec<String>, GitError> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !super::oid::is_full_id(line) {
            return Err(GitError::Parse {
                what: "search",
                detail: line.chars().take(80).collect(),
            });
        }
        if prefix.is_none_or(|p| line.starts_with(p)) {
            out.push(line.to_string());
        }
    }
    Ok(out)
}

impl Repo {
    /// The one commit whose id starts with `prefix` (hex digits), wherever it is; `None` when
    /// there is none, or more than one. A branch named like the prefix is not an answer.
    pub async fn commit_by_prefix(&self, prefix: &str) -> Option<super::log::Commit> {
        let args = ["log", "-1", super::log::FORMAT, prefix, "--"];
        let out = self.git.run_async(args, Mode::Background).await.ok()?;
        let found = super::log::parse(&out).ok()?.into_iter().next()?;
        found.id.starts_with(prefix).then_some(found)
    }

    /// One page of matching ids in the graph's order, and whether more may follow. Runs through
    /// `progress` so a newer search can cancel it.
    pub async fn search(
        &self,
        q: &Query,
        walk: &Walk,
        extra: &[String],
        skip: usize,
        progress: &Progress,
    ) -> Result<(Vec<String>, bool), GitError> {
        let prefix = q.id_prefix();
        if q.field == Field::Id && prefix.is_none() {
            return Ok((Vec::new(), false));
        }
        let run = async |with_head| {
            self.git
                .run_streaming_async(
                    args(q, walk, with_head, extra, skip, PAGE),
                    Mode::Background,
                    progress,
                )
                .await
        };
        let out = match run(true).await {
            Err(GitError::Failed { stderr, .. })
                if stderr.contains("unknown revision") || stderr.contains("bad revision") =>
            {
                run(false).await?
            }
            other => other?,
        };
        let (ids, more) = if q.words() {
            // Pages count git's matches; whole-word filtering drops some of them.
            let raw = out.iter().filter(|b| **b == 0x1e).count();
            (keep_whole_words(&out, q), raw == PAGE)
        } else {
            let ids = parse_ids(&out, prefix.as_deref())?;
            let more = q.field != Field::Id && ids.len() == PAGE;
            (ids, more)
        };
        Ok((ids, more))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;

    fn q(text: &str, field: Field) -> Query {
        Query {
            text: text.into(),
            field,
            ..Default::default()
        }
    }

    #[test]
    fn builds_args_per_field() {
        let w = Walk::default();
        let a = args(&q(" fix bug ", Field::Message), &w, true, &[], 0, 50);
        assert!(a.contains(&"--grep=fix bug".to_string()));
        assert!(a.contains(&"--regexp-ignore-case".to_string()));
        assert!(a.contains(&"--fixed-strings".to_string()));
        assert!(a.contains(&"--max-count=50".to_string()));
        assert_eq!(a.last().unwrap(), "--");

        let mut r = q("^feat", Field::Author);
        r.regex = true;
        r.match_case = true;
        let a = args(&r, &w, true, &[], 0, 50);
        assert!(a.contains(&"--author=^feat".to_string()));
        assert!(a.contains(&"--extended-regexp".to_string()));
        assert!(!a.contains(&"--regexp-ignore-case".to_string()));

        let a = args(&q("needle", Field::Changes), &w, true, &[], 10, 5);
        assert!(a.contains(&"-Sneedle".to_string()));
        assert!(a.contains(&"--skip=10".to_string()));
        let a = args(&q("a+b", Field::ChangedLines), &w, true, &[], 0, 5);
        assert!(a.contains(&"-Ga+b".to_string()));

        let a = args(&q("src/ui", Field::Path), &w, true, &[], 0, 5);
        assert_eq!(&a[a.len() - 2..], ["--", ":(icase)src/ui"]);

        let a = args(&q("abc", Field::Id), &w, true, &[], 0, 5);
        assert!(!a.iter().any(|x| x.starts_with("--max-count")));
        assert!(a.contains(&"--branches".to_string()));

        let solo = Walk {
            only: vec!["refs/heads/x".into()],
            author: Some("ann".into()),
            ..Default::default()
        };
        let a = args(&q("m", Field::Message), &solo, true, &[], 0, 5);
        assert_eq!(a[3], "refs/heads/x");
        assert!(a.contains(&"--author=ann".to_string()));
    }

    #[test]
    fn id_prefix_only_takes_hex() {
        assert_eq!(q("AbC1", Field::Id).id_prefix().as_deref(), Some("abc1"));
        assert_eq!(q("xyz", Field::Id).id_prefix(), None);
        assert_eq!(q("abc", Field::Message).id_prefix(), None);
    }

    #[test]
    fn searches_a_temp_repo() {
        use crate::git::repo::testutil::{git, init, user_repo};
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = user_repo(dir);
        std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "Add greeting"]);
        std::fs::create_dir(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub/b.txt"), "needle\n").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "fix: the bug"]);
        let head = git(dir, &["rev-parse", "HEAD"]).trim().to_string();
        let p = Progress::default();
        let w = Walk::default();
        let find = |text: &str, field| {
            repo.search(&q(text, field), &w, &[], 0, &p)
                .wait()
                .unwrap()
                .0
        };
        assert_eq!(find("FIX:", Field::Message), vec![head.clone()]);
        assert_eq!(find("greet", Field::Message).len(), 1);
        assert_eq!(find("test", Field::Author).len(), 2);
        assert_eq!(find(&head[..7], Field::Id), vec![head.clone()]);
        assert_eq!(find("needle", Field::Changes), vec![head.clone()]);
        assert_eq!(find("^need", Field::ChangedLines), vec![head.clone()]);
        assert_eq!(find("SUB", Field::Path), vec![head.clone()]);
        assert!(find("nothing like this", Field::Message).is_empty());

        // One commit by the start of its id; a branch of that name is not an answer.
        let found = repo.commit_by_prefix(&head[..7]).wait().unwrap();
        assert_eq!(found.id, head);
        git(dir, &["branch", "abcdef"]);
        assert!(repo.commit_by_prefix("abcdef").wait().is_none());
    }

    #[test]
    fn parses_ids() {
        let a = "a".repeat(40);
        let b = format!("ab{}", "c".repeat(38));
        let out = format!("{a}\n{b}\n");
        assert_eq!(parse_ids(out.as_bytes(), None).unwrap().len(), 2);
        assert_eq!(parse_ids(out.as_bytes(), Some("ab")).unwrap(), vec![b]);
        assert!(parse_ids(b"", None).unwrap().is_empty());
        assert!(parse_ids(b"not an id\n", None).is_err());
    }

    #[test]
    fn whole_word_search_filters_gits_matches() {
        let mut query = q("parser", Field::Message);
        query.whole_word = true;
        let a = args(&query, &Walk::default(), true, &[], 0, PAGE);
        assert!(a.contains(&"--format=%H%x00%an <%ae>%x00%B%x1e".to_string()));
        assert!(a.contains(&"--fixed-strings".to_string()));
        let one = "a".repeat(40);
        let two = "b".repeat(40);
        let out = format!(
            "{one}\0Ann <a@x>\0fix the parser\n\x1e\n{two}\0Bob <b@x>\0parsers galore\n\x1e\n"
        );
        assert_eq!(keep_whole_words(out.as_bytes(), &query), [one]);
        query.field = Field::Author;
        query.text = "bob".into();
        assert_eq!(keep_whole_words(out.as_bytes(), &query), [two]);
        // Regex and other fields ignore the switch.
        query.regex = true;
        assert!(!query.words());
    }
}
