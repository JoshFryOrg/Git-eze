//! Drag and drop in the graph (N2b): a branch label dropped onto another branch or a commit, and
//! what the drop may do. Pure, so the menu, its tests and its wording agree.
//!
//! Every choice works on the checked-out branch, so it goes through the same write, preview
//! (N1b) and confirmation as the branch menu's: nothing is checked out behind the user's back.

/// Where a label was dropped: a commit, and the branch label it was dropped on (if any).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub commit: String,
    /// The local or remote branch whose label received the drop.
    pub branch: Option<String>,
}

impl Target {
    /// The revision git is given: the branch when there is one, else the commit.
    pub fn rev(&self) -> &str {
        self.branch.as_deref().unwrap_or(&self.commit)
    }
}

/// One thing a drop can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropAction {
    /// Merge `from` into the checked-out branch.
    Merge { from: String },
    /// Replay the checked-out branch onto `onto`.
    Rebase { onto: String },
    /// Copy `commit` (the dragged branch's tip) onto the checked-out branch.
    CherryPick { commit: String, branch: String },
}

/// What dropping branch `dragged` (its tip `dragged_tip`) on `target` offers, with `current` the
/// checked-out branch and `head` HEAD's commit. Nothing when the drop is onto itself or when no
/// branch is checked out.
pub fn choices(
    dragged: &str,
    dragged_tip: &str,
    target: &Target,
    current: Option<&str>,
    head: Option<&str>,
) -> Vec<DropAction> {
    let Some(current) = current else {
        return Vec::new();
    };
    if target.branch.as_deref() == Some(dragged) || target.commit == dragged_tip {
        return Vec::new();
    }
    let onto_current = target.branch.as_deref() == Some(current)
        || (target.branch.is_none() && Some(target.commit.as_str()) == head);
    if dragged == current {
        // The checked-out branch dropped elsewhere: bring that in, or move on top of it.
        vec![
            DropAction::Merge {
                from: target.rev().to_string(),
            },
            DropAction::Rebase {
                onto: target.rev().to_string(),
            },
        ]
    } else if onto_current {
        // Another branch dropped on the checked-out one: bring it in, or copy its tip.
        vec![
            DropAction::Merge {
                from: dragged.to_string(),
            },
            DropAction::CherryPick {
                commit: dragged_tip.to_string(),
                branch: dragged.to_string(),
            },
        ]
    } else {
        // Two other branches: only the checked-out branch ever changes.
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(branch: Option<&str>, commit: &str) -> Target {
        Target {
            commit: commit.into(),
            branch: branch.map(str::to_string),
        }
    }

    #[test]
    fn the_current_branch_dropped_on_another_offers_merge_and_rebase() {
        let c = choices(
            "main",
            "m1",
            &on(Some("feature"), "f1"),
            Some("main"),
            Some("m1"),
        );
        assert_eq!(
            c,
            vec![
                DropAction::Merge {
                    from: "feature".into()
                },
                DropAction::Rebase {
                    onto: "feature".into()
                }
            ]
        );
        // On a bare commit, the commit is the revision.
        let c = choices("main", "m1", &on(None, "abc"), Some("main"), Some("m1"));
        assert_eq!(c[1], DropAction::Rebase { onto: "abc".into() });
    }

    #[test]
    fn another_branch_dropped_on_the_current_one_offers_merge_and_cherry_pick() {
        let c = choices(
            "feature",
            "f1",
            &on(Some("main"), "m1"),
            Some("main"),
            Some("m1"),
        );
        assert_eq!(
            c,
            vec![
                DropAction::Merge {
                    from: "feature".into()
                },
                DropAction::CherryPick {
                    commit: "f1".into(),
                    branch: "feature".into()
                }
            ]
        );
        // Dropped on HEAD's commit without a label: the same.
        let c = choices("feature", "f1", &on(None, "m1"), Some("main"), Some("m1"));
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn nothing_for_itself_two_other_branches_or_a_detached_head() {
        assert!(
            choices(
                "main",
                "m1",
                &on(Some("main"), "m1"),
                Some("main"),
                Some("m1")
            )
            .is_empty()
        );
        assert!(choices("main", "m1", &on(None, "m1"), Some("main"), Some("m1")).is_empty());
        assert!(choices("a", "a1", &on(Some("b"), "b1"), Some("main"), Some("m1")).is_empty());
        assert!(choices("a", "a1", &on(Some("main"), "m1"), None, Some("m1")).is_empty());
    }
}
