//! The ref labels drawn on a graph row: which refs point at a commit, in the order a long-time user
//! of the reference client expects (HEAD's branch, local branches, remote branches, tags), with a
//! local branch and its upstream merged into one label when they sit on the same commit ("pushed and
//! in sync"). Pure, so it is tested without a window.

use std::collections::HashSet;

use crate::git::refs::{Ref, RefKind, split_remote};

/// Where a label's ref exists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// On this computer (a local branch, or a tag).
    Local,
    /// On a remote, by name (`origin`).
    Remote(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LabelKind {
    Branch,
    Tag,
    Stash,
    /// A detached HEAD: the commit checked out with no branch (during a rebase, the commit just
    /// rebuilt). Shown first, with no places.
    Head,
    /// A worktree whose folder is named unlike its branch (or that is detached), shown as its own
    /// entry by folder name (maintainer, 2026-12-18).
    Worktree,
}

/// One label on a graph row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub kind: LabelKind,
    /// The name shown: a branch or tag name, without the remote for a remote branch.
    pub text: String,
    /// Where it exists; a local branch merged with its upstream has both.
    pub places: Vec<Place>,
    /// The checked-out branch.
    pub is_head: bool,
    /// Shown on a local branch whose upstream is elsewhere (↑ahead ↓behind).
    pub ahead: u32,
    pub behind: u32,
    /// A local branch with no upstream, or with commits not pushed yet.
    pub unpushed: bool,
    /// A tag the default remote does not have (only known after a fetch).
    pub local_only: bool,
    /// The folder of another worktree that has this branch checked out (filled by the view).
    pub elsewhere: Option<String>,
    /// How many files are changed in that other worktree (filled by the view; 0 when clean or
    /// not known yet), so its work in flight shows on the graph (maintainer, 2026-12-18).
    pub elsewhere_changes: usize,
    /// The checked-out branch of a linked worktree, open here: its label shows the worktree
    /// mark in place of the local one, so you can see you are in a worktree (filled by the view).
    pub in_worktree: bool,
    /// Checked out in the main folder while a linked worktree is open here: a home mark, and a
    /// double-click goes back there (filled by the view).
    pub home: bool,
    /// The ref the label stands for (its menu acts on this one): the local branch when merged.
    pub r#ref: Ref,
}

impl Label {
    /// Whether the label stands for a real ref a menu, a drag or a checkout can act on (a
    /// detached HEAD's label only shows where HEAD is).
    pub fn acts(&self) -> bool {
        !matches!(self.kind, LabelKind::Head | LabelKind::Worktree)
    }
}

/// The label for a detached HEAD on `commit`.
pub fn head_label(commit: &str) -> Label {
    Label {
        kind: LabelKind::Head,
        text: "HEAD".into(),
        places: Vec::new(),
        is_head: true,
        ahead: 0,
        behind: 0,
        unpushed: false,
        local_only: false,
        elsewhere: None,
        elsewhere_changes: 0,
        in_worktree: false,
        home: false,
        r#ref: Ref {
            kind: RefKind::Branch,
            name: "HEAD".into(),
            target: commit.into(),
            is_head: true,
            upstream: None,
            ahead: 0,
            behind: 0,
            gone: false,
        },
    }
}

/// A worktree whose HEAD is on the commit being labelled.
pub struct PlacedWorktree<'a> {
    /// The folder's last name.
    pub name: String,
    pub path: String,
    /// The branch it has checked out; `None` when detached.
    pub branch: Option<&'a str>,
    /// Files changed in it (0 when clean or not known yet).
    pub changes: usize,
    /// The worktree open in this tab.
    pub here: bool,
    /// The repository's main folder, which is not a worktree to a user.
    pub main: bool,
}

/// Adds the worktrees on a commit to its labels (maintainer, 2026-12-18): a worktree named like
/// its branch marks that branch's label; any other is an entry of its own, by folder name, right
/// after its branch, so several worktrees on one commit are several entries. The main folder always
/// marks its branch, whatever it is called (maintainer, 2026-12-30: "the main repo isn't what you
/// think of as a worktree"); only with no branch checked out is it an entry.
pub fn place_worktrees(labels: &mut Vec<Label>, worktrees: &[PlacedWorktree], commit: &str) {
    for w in worktrees {
        let at = w.branch.and_then(|b| {
            labels.iter().position(|l| {
                l.kind == LabelKind::Branch && l.places.contains(&Place::Local) && l.text == b
            })
        });
        if let Some(i) = at.filter(|_| w.main || w.branch == Some(w.name.as_str())) {
            let l = &mut labels[i];
            if w.here {
                l.in_worktree = true;
            } else {
                l.elsewhere = Some(w.path.clone());
                l.elsewhere_changes = w.changes;
                l.home = w.main;
            }
            continue;
        }
        let entry = Label {
            kind: LabelKind::Worktree,
            text: w.name.clone(),
            places: Vec::new(),
            is_head: false,
            ahead: 0,
            behind: 0,
            unpushed: false,
            local_only: false,
            elsewhere: (!w.here).then(|| w.path.clone()),
            elsewhere_changes: w.changes,
            in_worktree: true,
            home: w.main,
            r#ref: Ref {
                kind: RefKind::Branch,
                name: w.path.clone(),
                target: commit.into(),
                is_head: w.here,
                upstream: None,
                ahead: 0,
                behind: 0,
                gone: false,
            },
        };
        let after = at.map_or(labels.len(), |i| {
            i + 1
                + labels[i + 1..]
                    .iter()
                    .take_while(|l| l.kind == LabelKind::Worktree)
                    .count()
        });
        labels.insert(after, entry);
    }
}

/// Names a remote's branch in full (`fork/docker`) where another label on the commit has the same
/// words, such as a worktree folder `docker`: side by side they read as one branch shown twice
/// (maintainer, 2026-12-28).
pub fn tell_apart(labels: &mut [Label]) {
    let same: Vec<bool> = labels
        .iter()
        .map(|l| {
            l.kind == LabelKind::Branch
                && l.r#ref.kind == RefKind::Remote
                && labels.iter().filter(|o| o.text == l.text).count() > 1
        })
        .collect();
    for (l, same) in labels.iter_mut().zip(same) {
        if same {
            l.text = l.r#ref.name.clone();
        }
    }
}

/// The remote branch a local one stands beside in `refs`: its upstream, or, when it tracks
/// nothing, the default remote's branch of the same name on the same commit (maintainer,
/// 2026-12-22: "main" and "origin/main" on one commit are one branch, tracked or not; Push then
/// sets the tracking).
fn remote_copy<'a>(
    r: &Ref,
    refs: impl IntoIterator<Item = &'a Ref>,
    default_remote: Option<&str>,
) -> Option<&'a Ref> {
    let same_name = match &r.upstream {
        Some(up) => up.clone(),
        None => format!("{}/{}", default_remote?, r.name),
    };
    refs.into_iter().find(|o| {
        o.kind == RefKind::Remote
            && o.name == same_name
            && (r.upstream.is_some() || o.target == r.target)
    })
}

/// The remote branch a local one syncs with, when that has a different name: work pushed from it
/// could land somewhere the user did not mean (maintainer, 2026-12-31).
pub fn syncs_with_other_name<'a>(r: &'a Ref, remotes: &[String]) -> Option<&'a str> {
    let up = r
        .upstream
        .as_deref()
        .filter(|_| r.kind == RefKind::Branch)?;
    let (_, there) = split_remote(up, remotes)?;
    (there != r.name).then_some(up)
}

/// Whether a local branch has work its remote does not. `refs` are the repository's.
pub fn is_unpushed(r: &Ref, refs: &[Ref], default_remote: Option<&str>) -> bool {
    r.kind == RefKind::Branch
        && match r.upstream {
            Some(_) => r.gone || r.ahead > 0,
            None => remote_copy(r, refs, default_remote).is_none(),
        }
}

/// The labels for the refs on one commit, most relevant first. `remote_tags` is the default
/// remote's tag list when known (`None` until the first fetch).
pub fn labels_for(
    refs: &[Ref],
    remotes: &[String],
    default_remote: Option<&str>,
    remote_tags: Option<&HashSet<String>>,
) -> Vec<Label> {
    let mut merged_remote: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();

    let mut locals: Vec<&Ref> = refs.iter().filter(|r| r.kind == RefKind::Branch).collect();
    locals.sort_by(|a, b| b.is_head.cmp(&a.is_head).then(a.name.cmp(&b.name)));
    for r in locals {
        let mut places = vec![Place::Local];
        // The upstream on this same commit means pushed and in sync: one label, both places.
        let in_sync = remote_copy(r, refs, default_remote).map(|o| o.name.as_str());
        if let Some(up) = in_sync {
            merged_remote.insert(up);
            if let Some((remote, _)) = split_remote(up, remotes) {
                places.push(Place::Remote(remote.to_string()));
            }
        }
        let show_counts = in_sync.is_none();
        out.push(Label {
            elsewhere: None,
            elsewhere_changes: 0,
            in_worktree: false,
            home: false,
            kind: LabelKind::Branch,
            text: r.name.clone(),
            places,
            is_head: r.is_head,
            ahead: if show_counts { r.ahead } else { 0 },
            behind: if show_counts { r.behind } else { 0 },
            unpushed: is_unpushed(r, refs, default_remote),
            local_only: false,
            r#ref: r.clone(),
        });
    }

    let mut remote_refs: Vec<&Ref> = refs
        .iter()
        .filter(|r| r.kind == RefKind::Remote && !merged_remote.contains(r.name.as_str()))
        .collect();
    remote_refs.sort_by(|a, b| a.name.cmp(&b.name));
    for r in remote_refs {
        let (remote, short) = split_remote(&r.name, remotes)
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .unwrap_or_else(|| (String::new(), r.name.clone()));
        out.push(Label {
            elsewhere: None,
            elsewhere_changes: 0,
            in_worktree: false,
            home: false,
            kind: LabelKind::Branch,
            text: short,
            places: vec![Place::Remote(remote)],
            is_head: false,
            ahead: 0,
            behind: 0,
            unpushed: false,
            local_only: false,
            r#ref: r.clone(),
        });
    }

    let mut tags: Vec<&Ref> = refs.iter().filter(|r| r.kind == RefKind::Tag).collect();
    tags.sort_by(|a, b| a.name.cmp(&b.name));
    for r in tags {
        let mut places = vec![Place::Local];
        let mut local_only = false;
        if let (Some(known), Some(remote)) = (remote_tags, default_remote) {
            if known.contains(&r.name) {
                places.push(Place::Remote(remote.to_string()));
            } else {
                local_only = true;
            }
        }
        out.push(Label {
            elsewhere: None,
            elsewhere_changes: 0,
            in_worktree: false,
            home: false,
            kind: LabelKind::Tag,
            text: r.name.clone(),
            places,
            is_head: false,
            ahead: 0,
            behind: 0,
            unpushed: false,
            local_only,
            r#ref: r.clone(),
        });
    }

    for r in refs.iter().filter(|r| r.kind == RefKind::Stash) {
        out.push(Label {
            elsewhere: None,
            elsewhere_changes: 0,
            in_worktree: false,
            home: false,
            kind: LabelKind::Stash,
            text: r.name.clone(),
            places: vec![Place::Local],
            is_head: false,
            ahead: 0,
            behind: 0,
            unpushed: false,
            local_only: false,
            r#ref: r.clone(),
        });
    }
    out
}

/// The upper-case initial drawn in a remote's circle (`origin` -> `O`).
pub fn remote_initial(remote: &str) -> String {
    remote
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_detached_head_label_shows_only() {
        let l = head_label("abc");
        assert_eq!(
            (l.kind.clone(), l.text.as_str(), l.r#ref.target.as_str()),
            (LabelKind::Head, "HEAD", "abc")
        );
        assert!(l.places.is_empty());
        assert!(!l.acts(), "no checkout, drag or branch menu on it");
    }

    #[test]
    fn a_branch_that_syncs_with_another_name_is_seen() {
        let remotes = ["origin".to_string()];
        for (name, upstream, other) in [
            ("fix", Some("origin/main"), Some("origin/main")),
            ("fix", Some("origin/fix"), None),
            ("team/fix", Some("origin/team/fix"), None),
            ("fix", None, None),
            // Following another branch here, not one on a server.
            ("fix", Some("main"), None),
        ] {
            let branch = r(RefKind::Branch, name, upstream, 0, true);
            assert_eq!(syncs_with_other_name(&branch, &remotes), other, "{name}");
        }
    }

    #[test]
    fn a_worktree_and_a_remote_branch_of_one_name_are_told_apart() {
        let refs = vec![
            r(RefKind::Branch, "next", Some("origin/next"), 0, true),
            r(RefKind::Remote, "origin/next", None, 0, false),
            r(RefKind::Remote, "fork/docker", None, 0, false),
        ];
        let remotes = ["fork".to_string(), "origin".to_string()];
        let mut l = labels_for(&refs, &remotes, Some("origin"), None);
        let texts = |l: &[Label]| l.iter().map(|l| l.text.clone()).collect::<Vec<_>>();
        tell_apart(&mut l);
        assert_eq!(texts(&l), ["next", "docker"], "nothing to tell apart");
        let folder = PlacedWorktree {
            name: "docker".into(),
            path: "/w/docker".into(),
            branch: Some("next"),
            changes: 0,
            here: false,
            main: false,
        };
        place_worktrees(&mut l, &[folder], "abc");
        tell_apart(&mut l);
        assert_eq!(texts(&l), ["next", "docker", "fork/docker"]);
        assert_eq!(l[1].kind, LabelKind::Worktree);
    }

    #[test]
    fn worktrees_named_like_their_branch_mark_it_and_others_are_entries() {
        let refs = vec![
            r(RefKind::Branch, "side", None, 0, false),
            r(RefKind::Branch, "main", None, 0, true),
        ];
        let mut l = labels_for(&refs, &[], None, None);
        let wt = |name: &str, branch: Option<&'static str>, changes, here| PlacedWorktree {
            name: name.into(),
            path: format!("/w/{name}"),
            branch,
            changes,
            here,
            main: false,
        };
        place_worktrees(
            &mut l,
            &[
                wt("side", Some("side"), 2, false),
                wt("main-wip", Some("main"), 0, true),
                wt("spike", None, 1, false),
                wt("fix-1", Some("main"), 3, false),
            ],
            &"a".repeat(40),
        );
        let names: Vec<&str> = l.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(names, ["main", "main-wip", "fix-1", "side", "spike"]);
        // Same name: the branch's own label carries the mark and the count, no extra entry.
        assert_eq!(l[3].elsewhere.as_deref(), Some("/w/side"));
        assert_eq!(l[3].elsewhere_changes, 2);
        // Different names: an entry each, by folder name, that no menu acts on.
        assert!(l[1].kind == LabelKind::Worktree && l[1].elsewhere.is_none() && !l[1].acts());
        assert_eq!((l[2].elsewhere_changes, l[4].elsewhere_changes), (3, 1));
        assert!(!l[0].in_worktree);
    }

    #[test]
    fn the_main_folder_marks_its_branch_and_is_no_worktree() {
        let refs = vec![r(RefKind::Branch, "topic", None, 0, false)];
        let main = |branch| PlacedWorktree {
            name: "repo".into(),
            path: "/w/repo".into(),
            branch,
            changes: 2,
            here: false,
            main: true,
        };
        let mut l = labels_for(&refs, &[], None, None);
        place_worktrees(&mut l, &[main(Some("topic"))], "abc");
        assert_eq!(l.len(), 1, "no entry of its own");
        assert!(l[0].home && l[0].acts());
        assert_eq!(l[0].elsewhere.as_deref(), Some("/w/repo"));
        assert_eq!(l[0].elsewhere_changes, 2);
        // On no branch there is no label to mark: the folder is named, with the home mark.
        let mut l = labels_for(&refs, &[], None, None);
        place_worktrees(&mut l, &[main(None)], "abc");
        assert_eq!((l[1].text.as_str(), l[1].home), ("repo", true));
        assert!(!l[0].home);
    }

    fn r(kind: RefKind, name: &str, upstream: Option<&str>, ahead: u32, head: bool) -> Ref {
        Ref {
            kind,
            name: name.into(),
            target: "a".repeat(40),
            is_head: head,
            upstream: upstream.map(str::to_string),
            ahead,
            behind: 0,
            gone: false,
        }
    }

    #[test]
    fn orders_head_local_remote_tag_and_merges_in_sync_upstream() {
        let remotes = vec!["origin".to_string(), "fork".to_string()];
        let refs = vec![
            r(RefKind::Stash, "stash@{0}", None, 0, false),
            r(RefKind::Tag, "v1", None, 0, false),
            r(RefKind::Remote, "fork/main", None, 0, false),
            r(RefKind::Branch, "zeta", None, 0, false),
            r(RefKind::Remote, "origin/main", None, 0, false),
            r(RefKind::Branch, "main", Some("origin/main"), 0, true),
            r(RefKind::Branch, "alpha", Some("origin/alpha"), 2, false),
        ];
        let tags: HashSet<String> = HashSet::new();
        let l = labels_for(&refs, &remotes, Some("origin"), Some(&tags));
        let names: Vec<&str> = l.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(names, ["main", "alpha", "zeta", "main", "v1", "stash@{0}"]);
        // HEAD's branch, in sync with origin/main: one label, both places, no counts.
        assert_eq!(l[0].places, [Place::Local, Place::Remote("origin".into())]);
        assert!(l[0].is_head && !l[0].unpushed);
        // alpha's upstream is elsewhere: its own place only, with counts, unpushed.
        assert_eq!(l[1].places, [Place::Local]);
        assert_eq!(l[1].ahead, 2);
        assert!(l[1].unpushed);
        assert!(l[2].unpushed, "no upstream");
        // fork/main stays its own label with the fork's place.
        assert_eq!(l[3].places, [Place::Remote("fork".into())]);
        assert_eq!(l[3].r#ref.name, "fork/main");
        // A tag the remote does not have is local only.
        assert!(l[4].local_only);
    }

    #[test]
    fn a_branch_that_tracks_nothing_joins_its_namesake_on_the_default_remote() {
        let remotes = vec!["origin".to_string(), "fork".to_string()];
        let mut refs = vec![
            r(RefKind::Branch, "main", None, 0, true),
            r(RefKind::Remote, "origin/main", None, 0, false),
        ];
        let l = labels_for(&refs, &remotes, Some("origin"), None);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].places, [Place::Local, Place::Remote("origin".into())]);
        assert!(!l[0].unpushed && !is_unpushed(&refs[0], &refs, Some("origin")));
        // Another remote's namesake is a different branch.
        assert_eq!(labels_for(&refs, &remotes, Some("fork"), None).len(), 2);
        // On another commit it has work of its own.
        refs[1].target = "b".repeat(40);
        assert!(is_unpushed(&refs[0], &refs, Some("origin")));
    }

    #[test]
    fn tags_on_the_remote_and_unknown_tag_lists() {
        let refs = vec![r(RefKind::Tag, "v2", None, 0, false)];
        let known: HashSet<String> = ["v2".to_string()].into();
        let l = labels_for(&refs, &[], Some("origin"), Some(&known));
        assert_eq!(l[0].places, [Place::Local, Place::Remote("origin".into())]);
        assert!(!l[0].local_only);
        let l = labels_for(&refs, &[], Some("origin"), None);
        assert!(!l[0].local_only, "unknown until a fetch");
        assert_eq!(remote_initial("origin"), "O");
        assert_eq!(remote_initial("_up"), "U");
    }
}
