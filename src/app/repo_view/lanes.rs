//! Which lanes the pinned branch's line and the uncommitted changes run in.

use super::{PAGE, RepoState};
use crate::git::log::Commit;

/// Where the lane kept for `tip` starts: the newest commit that only adds to it, following first
/// parents down to `tip`, or `tip` itself. A branch that builds on the pinned one so runs straight up from
/// it in the same lane and colour (maintainer, 2026-12-23); with several, the newest does. A
/// stash is not a branch and stays beside. Only the first page is looked at, so loading more
/// never moves the lines already drawn.
pub fn lane_top(commits: &[Commit], tip: String, stashes: &[String]) -> String {
    let first = &commits[..commits.len().min(PAGE)];
    let Some(at) = first.iter().position(|c| c.id == tip) else {
        return tip;
    };
    let mut on_top = std::collections::HashSet::from([tip.as_str()]);
    let mut top = tip.as_str();
    for c in first[..at].iter().rev() {
        if c.parents
            .first()
            .is_some_and(|p| on_top.contains(p.as_str()))
            && !stashes.contains(&c.id)
        {
            on_top.insert(&c.id);
            top = &c.id;
        }
    }
    top.to_string()
}

impl RepoState {
    /// The checked-out commit's index and the lane the work-in-progress line comes down in:
    /// that commit's own, unless newer commits are drawn there. Then it is the first lane right
    /// of every line above, so uncommitted changes never look like they sit on those commits.
    pub fn wip_lane(&self) -> Option<(usize, usize)> {
        let head = self.status.as_ref()?.branch.oid.as_deref()?;
        let h = self.commits.iter().position(|c| c.id == head)?;
        let own = self.rows[h].column;
        let above = &self.rows[..h];
        let taken = above.iter().any(|r| {
            r.column == own
                || r.top
                    .iter()
                    .chain(&r.bottom)
                    .any(|&(a, b)| a == own || b == own)
        });
        let lane = if taken {
            self.rows[..=h].iter().map(|r| r.width).max().unwrap_or(own)
        } else {
            own
        };
        Some((h, lane))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{branch, commit, state};
    use super::*;

    fn columns(s: &RepoState) -> Vec<usize> {
        s.rows.iter().map(|r| r.column).collect()
    }

    #[test]
    fn a_branch_on_top_of_the_pinned_one_goes_straight_up_in_its_lane() {
        let mut s = state();
        s.refs = vec![branch("feat", &"b".repeat(40), true)];
        s.pinned_branch = Some("refs/heads/feat".into());
        // e and d build on b, the pinned tip; c forks from a.
        let page = || {
            vec![
                commit("e", &["d"]),
                commit("c", &["a"]),
                commit("d", &["b"]),
                commit("b", &["a"]),
                commit("a", &[]),
            ]
        };
        s.reset_graph(page(), 5);
        assert_eq!(columns(&s), [0, 1, 0, 0, 0]);
        assert!(
            [0, 2, 3].iter().all(|&i| s.rows[i].color == 0),
            "one colour"
        );
        s.refresh_graph(page(), 5);
        assert_eq!(columns(&s), [0, 1, 0, 0, 0], "a refresh agrees");
        // Two branches build on it: the newest goes up, the other turns off.
        let two = vec![
            commit("e", &["b"]),
            commit("d", &["b"]),
            commit("b", &["a"]),
            commit("a", &[]),
        ];
        s.reset_graph(two, 4);
        assert_eq!(columns(&s), [0, 1, 0, 0]);
    }

    #[test]
    fn only_a_branch_carries_the_lane_up_never_a_stash_or_a_merge_of_it() {
        let id = |c: &str| c.repeat(40);
        let stash = [commit("s", &["b"]), commit("b", &["a"])];
        assert_eq!(lane_top(&stash, id("b"), &[id("s")]), id("b"));
        assert_eq!(lane_top(&stash, id("b"), &[]), id("s"));
        let merge = [
            commit("m", &["x", "b"]),
            commit("x", &["a"]),
            commit("b", &["a"]),
        ];
        assert_eq!(lane_top(&merge, id("b"), &[]), id("b"));
        assert_eq!(lane_top(&merge, id("z"), &[]), id("z"), "not loaded");
    }

    #[test]
    fn uncommitted_changes_keep_out_of_a_lane_that_goes_on_up() {
        let mut s = state();
        s.refs = vec![branch("feat", &"b".repeat(40), true)];
        s.status = Some(crate::git::status::Status {
            branch: crate::git::status::BranchInfo {
                oid: Some("b".repeat(40)),
                ..Default::default()
            },
            ..Default::default()
        });
        s.reset_graph(vec![commit("b", &["a"]), commit("a", &[])], 2);
        assert_eq!(s.wip_lane(), Some((0, 0)), "nothing above: its own lane");
        let above = vec![commit("d", &["b"]), commit("b", &["a"]), commit("a", &[])];
        s.reset_graph(above, 3);
        assert_eq!(s.wip_lane(), Some((1, 1)), "beside the branch above");
    }
}
