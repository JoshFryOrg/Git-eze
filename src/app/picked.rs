//! Commits picked in the graph with Ctrl+click or Shift+click: which run of commits they stand
//! for. Any two or more picks, with gaps or not, mean everything from the oldest to the newest
//! (decisions/multi-commit-diff.md, D1 and D2).

use crate::git::log::Commit;

/// The oldest and newest of the picked commits, by their place in `commits` (the graph's order,
/// newest first). `None` unless at least two picks are among `commits`.
pub fn span<'a>(picked: &[String], commits: &'a [Commit]) -> Option<(&'a Commit, &'a Commit)> {
    let mut places = commits
        .iter()
        .enumerate()
        .filter(|(_, c)| picked.contains(&c.id))
        .map(|(i, _)| i);
    let newest = places.next()?;
    let oldest = places.next_back()?;
    Some((&commits[oldest], &commits[newest]))
}

/// The picked commits in the graph's order (newest first), for the cards in the right panel.
pub fn in_order<'a>(picked: &[String], commits: &'a [Commit]) -> Vec<&'a Commit> {
    commits.iter().filter(|c| picked.contains(&c.id)).collect()
}

/// How many commits the run from `newest` back to `oldest` holds, following first parents
/// through `commits`; `None` when `oldest` is not reached that way (or not loaded).
pub fn run_len(newest: &str, oldest: &str, commits: &[Commit]) -> Option<usize> {
    let mut id = newest;
    let mut len = 1;
    while id != oldest {
        let c = commits.iter().find(|c| c.id == id)?;
        id = c.parents.first()?;
        len += 1;
    }
    Some(len)
}

/// The commits of a Shift+click run between graph rows `a` and `b` (indexes into `commits`, in
/// either order): the rows between them that the newer one reaches through its parents, so a
/// commit of another branch drawn in between is left out and a merged branch's commits are in.
/// Both ends are always in, since both rows were clicked.
pub fn run_between(a: usize, b: usize, commits: &[Commit]) -> Vec<String> {
    let (newest, oldest) = (a.min(b), a.max(b));
    let Some(slice) = commits.get(newest..=oldest) else {
        return Vec::new();
    };
    let mut reached = vec![false; slice.len()];
    reached[0] = true;
    for i in 0..slice.len() {
        if !reached[i] {
            continue;
        }
        for p in &slice[i].parents {
            if let Some(j) = slice.iter().position(|c| c.id == *p) {
                reached[j] = true;
            }
        }
    }
    reached[slice.len() - 1] = true;
    slice
        .iter()
        .zip(reached)
        .filter(|(_, r)| *r)
        .map(|(c, _)| c.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commits(ids: &[&str]) -> Vec<Commit> {
        ids.iter()
            .map(|id| Commit {
                id: id.to_string(),
                ..Commit::default()
            })
            .collect()
    }

    fn picks(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn two_or_more_picks_span_the_oldest_to_the_newest() {
        let list = commits(&["e", "d", "c", "b", "a"]);
        let ids = |s: Option<(&Commit, &Commit)>| s.map(|(o, n)| (o.id.clone(), n.id.clone()));
        // Picked in any order, with gaps.
        assert_eq!(
            ids(span(&picks(&["b", "d"]), &list)),
            Some(("b".into(), "d".into()))
        );
        assert_eq!(
            ids(span(&picks(&["a", "e", "c"]), &list)),
            Some(("a".into(), "e".into()))
        );
        // One pick, or picks no longer in the list, are not a span.
        assert_eq!(ids(span(&picks(&["c"]), &list)), None);
        assert_eq!(ids(span(&picks(&["x", "c"]), &list)), None);
        assert_eq!(ids(span(&[], &list)), None);
    }

    #[test]
    fn cards_follow_the_graph_order() {
        let list = commits(&["e", "d", "c"]);
        let order: Vec<&str> = in_order(&picks(&["c", "e"]), &list)
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(order, ["e", "c"]);
    }

    #[test]
    fn a_run_follows_first_parents_not_the_graph_order() {
        let c = |id: &str, parent: &str| Commit {
            id: id.into(),
            parents: if parent.is_empty() {
                vec![]
            } else {
                vec![parent.into()]
            },
            ..Commit::default()
        };
        // Graph order: d, side (another branch), c, b, a.
        let list = vec![
            c("d", "c"),
            c("side", "b"),
            c("c", "b"),
            c("b", "a"),
            c("a", ""),
        ];
        assert_eq!(run_len("d", "c", &list), Some(2));
        assert_eq!(run_len("d", "b", &list), Some(3));
        assert_eq!(run_len("d", "d", &list), Some(1));
        assert_eq!(run_len("d", "side", &list), None);
    }

    #[test]
    fn a_shift_run_keeps_the_clicked_end_on_another_branch() {
        let c = |id: &str, parent: &str| Commit {
            id: id.into(),
            parents: vec![parent.into()],
            ..Commit::default()
        };
        // d and c on one branch, side on another: each end was clicked, so each is picked.
        let list = vec![c("d", "c"), c("c", "b"), c("side", "b"), c("b", "a")];
        assert_eq!(run_between(0, 2, &list), ["d", "c", "side"]);
        assert_eq!(run_between(2, 0, &list), ["d", "c", "side"]);
    }

    #[test]
    fn a_shift_run_leaves_out_other_branches_and_keeps_merged_ones() {
        let c = |id: &str, parents: &[&str]| Commit {
            id: id.into(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            ..Commit::default()
        };
        // Graph order: top, other (another branch off base), merge, side (merged), main1, base.
        let list = vec![
            c("top", &["merge"]),
            c("other", &["base"]),
            c("merge", &["main1", "side"]),
            c("side", &["base"]),
            c("main1", &["base"]),
            c("base", &[]),
        ];
        assert_eq!(
            run_between(0, 5, &list),
            ["top", "merge", "side", "main1", "base"]
        );
        assert_eq!(run_between(5, 0, &list), run_between(0, 5, &list));
        // Starting from the other branch: only it and the base.
        assert_eq!(run_between(1, 5, &list), ["other", "base"]);
        assert!(run_between(0, 9, &list).is_empty());
    }
}
