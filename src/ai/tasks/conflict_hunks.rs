//! Conflict help (plan feature 2, D2): a suggested resolution for each conflict in one file,
//! from its ours / base / theirs text and the lines around it. Suggestions are shown for the user
//! to accept one by one, or all at once after one confirm ("Resolve all with AI"); only then does
//! the app write the file through `Repo::save_resolution`.

use serde_json::Value;

use crate::ai::context::{Prepared, Sent, SkipReason, Skipped};
use crate::ai::{AiError, ErrorKind, Request, Task, secrets};
use crate::git::conflict::{Conflict, ConflictKind, Doc, Segment};

pub const SCHEMA: &str = r#"{"type":"object","properties":{"hunks":{"type":"array","items":{"type":"object","properties":{"index":{"type":"integer","minimum":0},"resolution":{"type":"string"},"confidence":{"type":"string","enum":["high","low"]},"explanation":{"type":"string"}},"required":["index","resolution","confidence","explanation"],"additionalProperties":false}}},"required":["hunks"],"additionalProperties":false}"#;

pub const INSTRUCTIONS: &str = "Resolve the merge conflicts in one file. Each <conflict index=N> \
holds <ours>, optionally <base> (the common ancestor), <theirs>, and the unchanged lines just \
before and after it. For each conflict return the text that should replace the whole conflict, \
keeping the intent of both sides where they are compatible, with no conflict markers. Keep the \
file's indentation and line style. Set confidence to low when the sides truly contradict or you \
are unsure, and say why in one sentence in explanation.";

/// Lines of context on each side of a conflict.
pub const CONTEXT_LINES: usize = 20;
/// A file larger than this is not sent.
pub const MAX_FILE: usize = 256 * 1024;

/// What one call sends for one file.
#[derive(Clone, Debug, Default)]
pub struct Input {
    pub path: String,
    pub doc: Doc,
    pub prepared: Prepared,
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// The last `n` lines of `b`, or the first `n` (`tail` false).
fn edge_lines(b: &[u8], n: usize, tail: bool) -> String {
    let t = text(b);
    let lines: Vec<&str> = t.split_inclusive('\n').collect();
    if tail {
        lines[lines.len().saturating_sub(n)..].concat()
    } else {
        lines[..n.min(lines.len())].concat()
    }
}

/// Builds the input for one conflicted file, applying the privacy filter: a binary, oversized
/// or secret-looking file is refused with the reason (nothing of it is sent).
pub fn gather(path: &str, c: &Conflict) -> Result<Input, Skipped> {
    let skip = |reason| Skipped {
        path: path.to_string(),
        reason,
    };
    if !matches!(c.kind, ConflictKind::Text) {
        return Err(skip(SkipReason::Binary));
    }
    let Some(bytes) = c.worktree.as_ref() else {
        return Err(skip(SkipReason::Binary));
    };
    if crate::git::conflict::looks_binary(bytes) {
        return Err(skip(SkipReason::Binary));
    }
    if bytes.len() > MAX_FILE {
        return Err(skip(SkipReason::TooLarge));
    }
    if secrets::secret_path(path) {
        return Err(skip(SkipReason::Secret("secret file name".into())));
    }
    if let Some(kind) = secrets::scan(&text(bytes)) {
        return Err(skip(SkipReason::Secret(kind.into())));
    }
    let doc = Doc::parse(bytes, c.marker_size);
    let mut body = String::new();
    let segs = &doc.segments;
    let mut ix = 0;
    for (i, seg) in segs.iter().enumerate() {
        let Segment::Conflict(h) = seg else {
            continue;
        };
        let before = match i.checked_sub(1).map(|j| &segs[j]) {
            Some(Segment::Text(t)) => edge_lines(t, CONTEXT_LINES, true),
            _ => String::new(),
        };
        let after = match segs.get(i + 1) {
            Some(Segment::Text(t)) => edge_lines(t, CONTEXT_LINES, false),
            _ => String::new(),
        };
        body.push_str(&format!("<conflict index={ix}>\n"));
        body.push_str(&format!("<before>\n{before}</before>\n"));
        body.push_str(&format!(
            "<ours label=\"{}\">\n{}</ours>\n",
            h.ours_label,
            text(&h.ours)
        ));
        if let Some(b) = &h.base {
            body.push_str(&format!("<base>\n{}</base>\n", text(b)));
        }
        body.push_str(&format!(
            "<theirs label=\"{}\">\n{}</theirs>\n",
            h.theirs_label,
            text(&h.theirs)
        ));
        body.push_str(&format!("<after>\n{after}</after>\n</conflict>\n"));
        ix += 1;
    }
    let prepared = Prepared {
        files: vec![Sent {
            path: path.to_string(),
            bytes: body.len(),
            summarised: false,
        }],
        skipped: Vec::new(),
        text: body,
    };
    Ok(Input {
        path: path.to_string(),
        doc,
        prepared,
    })
}

pub fn request(input: &Input) -> Request {
    Request {
        task: Task::ConflictHunks,
        input: super::compose(
            INSTRUCTIONS,
            &[("path", &input.path), ("conflicts", &input.prepared.text)],
        ),
        schema: SCHEMA,
    }
}

/// One conflict's suggested text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub index: usize,
    pub text: String,
    /// Claude was unsure: shown highlighted.
    pub low: bool,
    pub explanation: String,
}

/// Reads the answer for a file with `conflicts` conflicts: an index out of range or given twice
/// is refused; fewer suggestions than conflicts is fine (the rest stay for the user).
pub fn parse(v: &Value, conflicts: usize) -> Result<Vec<Suggestion>, AiError> {
    let bad = |d: String| AiError::new(ErrorKind::NoStructuredOutput, d);
    let list = v
        .get("hunks")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("Claude's answer has no \"hunks\".".into()))?;
    let mut out: Vec<Suggestion> = Vec::new();
    for h in list {
        let index = h
            .get("index")
            .and_then(Value::as_u64)
            .ok_or_else(|| bad("a suggestion has no index".into()))? as usize;
        if index >= conflicts {
            return Err(bad(format!(
                "Claude answered for conflict {index}, which does not exist."
            )));
        }
        if out.iter().any(|s| s.index == index) {
            return Err(bad(format!("Claude answered twice for conflict {index}.")));
        }
        out.push(Suggestion {
            index,
            text: super::str_field(h, "resolution")?.to_string(),
            low: h.get("confidence").and_then(Value::as_str) != Some("high"),
            explanation: h
                .get("explanation")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string(),
        });
    }
    out.sort_by_key(|s| s.index);
    Ok(out)
}

/// The suggestion's text as bytes for conflict `index` of `doc`: the file's line ending, and a
/// final newline when the sides had one.
fn as_bytes(doc: &Doc, index: usize, text: &str) -> Vec<u8> {
    let Some(h) = doc.hunks().nth(index) else {
        return text.as_bytes().to_vec();
    };
    let eol = std::str::from_utf8(h.eol).unwrap_or("\n");
    let mut t = text.replace("\r\n", "\n");
    let ends = h.ours.ends_with(b"\n") || h.theirs.ends_with(b"\n");
    if ends && !t.is_empty() && !t.ends_with('\n') {
        t.push('\n');
    }
    if eol != "\n" {
        t = t.replace('\n', eol);
    }
    t.into_bytes()
}

/// `doc` with the suggestions whose index is in `accepted` written in; other conflicts keep
/// their markers. Nothing is written to disk here.
pub fn apply(doc: &Doc, suggestions: &[Suggestion], accepted: &[usize]) -> Vec<u8> {
    let mut d = doc.clone();
    // Resolve from the last so earlier indexes still count conflicts left.
    let mut chosen: Vec<&Suggestion> = suggestions
        .iter()
        .filter(|s| accepted.contains(&s.index))
        .collect();
    chosen.sort_by_key(|s| std::cmp::Reverse(s.index));
    for s in chosen {
        let bytes = as_bytes(doc, s.index, &s.text);
        d.resolve_with(s.index, bytes);
    }
    d.render()
}

/// A repository stopped in a merge with two conflicts in `f.txt` (tests).
#[cfg(test)]
pub(crate) fn conflicted_repo(t: &tempfile::TempDir) -> std::path::PathBuf {
    use crate::git::repo::testutil::{git, init};
    let d = t.path().join("r");
    std::fs::create_dir(&d).unwrap();
    init(&d);
    let id = ["-c", "user.name=T", "-c", "user.email=t@e"];
    let commit = |msg: &str| {
        let mut a = id.to_vec();
        a.extend(["commit", "-q", "-am", msg]);
        git(&d, &a);
    };
    std::fs::write(d.join("f.txt"), "top\none\nm1\nm2\nm3\nm4\nm5\ntwo\nend\n").unwrap();
    git(&d, &["add", "f.txt"]);
    commit("base");
    git(&d, &["checkout", "-q", "-b", "side"]);
    std::fs::write(
        d.join("f.txt"),
        "top\nONE-side\nm1\nm2\nm3\nm4\nm5\nTWO-side\nend\n",
    )
    .unwrap();
    commit("side");
    git(&d, &["checkout", "-q", "main"]);
    std::fs::write(
        d.join("f.txt"),
        "top\nONE-main\nm1\nm2\nm3\nm4\nm5\nTWO-main\nend\n",
    )
    .unwrap();
    commit("main");
    let out = std::process::Command::new("git")
        .env(crate::git::runner::CEILING, crate::git::runner::ceiling())
        .current_dir(&d)
        .args(id)
        .args(["merge", "side"])
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(!out.status.success());
    d
}

#[cfg(test)]
mod tests {
    use super::conflicted_repo;
    use super::*;
    use crate::ai::claude::ClaudeCli;
    use crate::ai::fake::FakeClaude;
    use crate::ai::{Profile, Provider};
    use crate::git::Wait;
    use crate::git::repo::testutil::user_repo;
    use serde_json::json;

    #[test]
    fn parse_refuses_bad_indexes_and_accepts_fewer() {
        let v = json!({"hunks": [
            {"index": 1, "resolution": "b\n", "confidence": "high", "explanation": ""},
            {"index": 0, "resolution": "a\n", "confidence": "low", "explanation": "unsure"}
        ]});
        let s = parse(&v, 3).unwrap();
        assert_eq!(s[0].index, 0);
        assert!(s[0].low);
        assert!(!s[1].low);
        assert!(parse(&json!({"hunks": [{"index": 3, "resolution": "", "confidence": "high", "explanation": ""}]}), 3).is_err());
        assert!(
            parse(
                &json!({"hunks": [
                    {"index": 0, "resolution": "", "confidence": "high", "explanation": ""},
                    {"index": 0, "resolution": "", "confidence": "high", "explanation": ""}
                ]}),
                3
            )
            .is_err()
        );
        assert!(parse(&json!({}), 1).is_err());
    }

    #[test]
    fn suggestion_for_one_hunk_changes_nothing_until_saved() {
        let t = tempfile::tempdir().unwrap();
        let d = conflicted_repo(&t);
        let repo = user_repo(&d);
        let c = repo.conflict("f.txt").wait().unwrap();
        let input = gather("f.txt", &c).unwrap();
        assert_eq!(input.doc.conflicts(), 2);
        let req = request(&input);
        assert!(req.input.contains("ONE-main") && req.input.contains("TWO-side"));

        let fake = FakeClaude::new();
        let answer = json!({"type": "result", "subtype": "success", "is_error": false, "duration_ms": 1,
        "structured_output": {"hunks": [
            {"index": 0, "resolution": "ONE-both", "confidence": "high", "explanation": "merged"},
            {"index": 1, "resolution": "TWO-both\n", "confidence": "low", "explanation": "?"}
        ]}});
        fake.reply(&format!("{answer}\n"));
        let cli = ClaudeCli {
            program: fake.program.clone(),
            profile: Profile::default(),
            app_dir: fake.dir.path().join("work"),
            repo_dir: None,
            cap_cost: false,
            log: repo.git.log.clone(),
        };
        let out = cli
            .run(&req, &mut |_| {}, &crate::git::runner::Progress::default())
            .wait()
            .unwrap();
        let s = parse(&out.json, input.doc.conflicts()).unwrap();
        let before = std::fs::read(d.join("f.txt")).unwrap();
        // Accept hunk 0 only: the file on disk is untouched until saved.
        let bytes = apply(&input.doc, &s, &[0]);
        assert_eq!(std::fs::read(d.join("f.txt")).unwrap(), before);
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("ONE-both\nm1\n"), "{text}");
        assert!(text.contains("<<<<<<<"), "hunk 1 keeps its markers");
        repo.save_resolution("f.txt", &bytes, false).wait().unwrap();
        assert_eq!(std::fs::read(d.join("f.txt")).unwrap(), bytes);
        // Resolve all: no markers left.
        let all = String::from_utf8(apply(&input.doc, &s, &[0, 1])).unwrap();
        assert_eq!(all, "top\nONE-both\nm1\nm2\nm3\nm4\nm5\nTWO-both\nend\n");
    }

    #[test]
    fn binary_and_secret_files_are_refused() {
        let t = tempfile::tempdir().unwrap();
        let d = conflicted_repo(&t);
        let repo = user_repo(&d);
        let mut c = repo.conflict("f.txt").wait().unwrap();
        assert!(gather(".env", &c).is_err());
        c.worktree = Some(vec![0, 1, 2, 0]);
        assert_eq!(gather("f.txt", &c).unwrap_err().reason, SkipReason::Binary);
        c.worktree = Some(b"<<<<<<< a\nAKIAIOSFODNN7EXAMPLE\n=======\nx\n>>>>>>> b\n".to_vec());
        assert!(matches!(
            gather("f.txt", &c).unwrap_err().reason,
            SkipReason::Secret(_)
        ));
    }
}
