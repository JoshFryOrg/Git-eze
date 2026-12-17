//! Review in the app (N3a): which lines of a change request's diff a comment is on, and how the
//! comments are listed. Pure; the window and the command line both call these.

use crate::forge::ReviewComment;
use crate::git::patch::PatchLine;

/// The new-version lines a selection covers: first and last line number, and their text (what a
/// suggested change starts from). Removed lines have no new number and are skipped; `None` when
/// nothing selected is on the new side.
pub fn new_side(lines: &[&PatchLine]) -> Option<(u32, u32, String)> {
    let on_new: Vec<(usize, &str)> = lines
        .iter()
        .filter_map(|l| Some((l.new_no?, l.text.trim_end_matches('\r'))))
        .collect();
    let first = on_new.first()?.0 as u32;
    let last = on_new.last()?.0 as u32;
    let text = on_new
        .iter()
        .map(|(_, t)| *t)
        .collect::<Vec<_>>()
        .join("\n");
    Some((first, last, text))
}

/// The comments in reading order: by file, then line (outdated ones last in their file), each
/// thread's answers right after the comment they answer.
pub fn threads(comments: &[ReviewComment]) -> Vec<&ReviewComment> {
    let mut roots: Vec<&ReviewComment> = comments
        .iter()
        .filter(|c| {
            c.in_reply_to
                .is_none_or(|p| !comments.iter().any(|o| o.id == p))
        })
        .collect();
    roots.sort_by(|a, b| {
        (a.path.as_str(), a.line.unwrap_or(u32::MAX), a.id).cmp(&(
            b.path.as_str(),
            b.line.unwrap_or(u32::MAX),
            b.id,
        ))
    });
    let mut out = Vec::new();
    for r in roots {
        out.push(r);
        let mut answers: Vec<&ReviewComment> = comments
            .iter()
            .filter(|c| c.in_reply_to == Some(r.id))
            .collect();
        answers.sort_by_key(|c| c.id);
        out.extend(answers);
    }
    out
}

/// The comments on one line of the new version of `path`.
pub fn on_line(comments: &[ReviewComment], path: &str, line: u32) -> usize {
    comments
        .iter()
        .filter(|c| c.path == path && c.line == Some(line))
        .count()
}

/// The comments on each line of the new version of `path`, as the words a marker beside the
/// line shows: one "author: first line" per comment, in thread order. Pure.
pub fn marks(comments: &[ReviewComment], path: &str) -> std::collections::HashMap<u32, String> {
    let mut out: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
    for c in threads(comments).into_iter().filter(|c| c.path == path) {
        let Some(line) = c.line else {
            continue;
        };
        let first = c
            .body
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or_default();
        let entry = out.entry(line).or_default();
        if !entry.is_empty() {
            entry.push('\n');
        }
        entry.push_str(&format!("{}: {first}", c.author.login));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::patch::LineKind;

    fn line(kind: LineKind, old: Option<usize>, new: Option<usize>, t: &str) -> PatchLine {
        PatchLine {
            kind,
            text: t.into(),
            no_newline: false,
            old_no: old,
            new_no: new,
        }
    }

    #[test]
    fn a_selection_comments_on_its_new_lines_only() {
        let a = line(LineKind::Removed, Some(3), None, "old");
        let b = line(LineKind::Added, None, Some(3), "new\r");
        let c = line(LineKind::Context, Some(4), Some(4), "same");
        assert_eq!(new_side(&[&a, &b, &c]), Some((3, 4, "new\nsame".into())));
        assert_eq!(new_side(&[&a]), None);
    }

    #[test]
    fn marks_gather_each_lines_comments_in_thread_order() {
        let c = |id, path: &str, line, reply, who: &str, body: &str| ReviewComment {
            id,
            path: path.into(),
            line,
            in_reply_to: reply,
            author: crate::forge::ForgeUser::new(who.to_string()),
            body: body.into(),
            ..Default::default()
        };
        let all = vec![
            c(2, "a.rs", Some(3), Some(1), "bob", "Done"),
            c(1, "a.rs", Some(3), None, "ann", "\nRename\nmore"),
            c(3, "a.rs", None, None, "ann", "gone"),
            c(4, "b.rs", Some(3), None, "ann", "other file"),
        ];
        let m = marks(&all, "a.rs");
        assert_eq!(m.len(), 1);
        assert_eq!(m[&3], "ann: Rename\nbob: Done");
    }

    #[test]
    fn threads_read_by_file_and_line_with_answers_after_their_comment() {
        let c = |id, path: &str, line, reply| ReviewComment {
            id,
            path: path.into(),
            line,
            in_reply_to: reply,
            ..Default::default()
        };
        let all = vec![
            c(1, "b.rs", Some(2), None),
            c(2, "a.rs", None, None),
            c(3, "a.rs", Some(9), None),
            c(4, "a.rs", Some(9), Some(3)),
            c(5, "b.rs", Some(2), Some(1)),
        ];
        let ids: Vec<u64> = threads(&all).iter().map(|c| c.id).collect();
        assert_eq!(ids, vec![3, 4, 2, 1, 5]);
        assert_eq!(on_line(&all, "a.rs", 9), 2);
    }
}
