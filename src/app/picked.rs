//! Commits picked in the graph with Ctrl+click or Shift+click: which run of commits they stand
//! for. Any two or more picks, with gaps or not, mean everything from the oldest to the newest
//! (plans/multi-commit-diff.md, D1 and D2).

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
}
