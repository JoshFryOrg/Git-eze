use super::{
    InProgress, Ref, RefKind, choice_label, incoming_label, preview, s, short_names, side_names,
};

#[test]
fn choice_buttons_carry_the_real_branch_names() {
    let (o, t) = short_names(Some(InProgress::Merge), Some("main"), Some("feature"));
    assert_eq!(
        choice_label(s::TAKE_OURS.get(), o.as_deref()),
        "Keep current (main)"
    );
    assert_eq!(
        choice_label(s::TAKE_THEIRS.get(), t.as_deref()),
        "Take incoming (feature)"
    );
    let (o, t) = short_names(Some(InProgress::CherryPick), None, Some("HEAD"));
    assert_eq!((o, t), (None, None));
    assert_eq!(choice_label(s::TAKE_OURS.get(), None), "Keep current");
    let (_, t) = short_names(None, Some("main"), Some("Stashed changes"));
    assert_eq!(t.as_deref(), Some(s::STASH_THEIRS.get()));
    let (o, _) = short_names(Some(InProgress::Rebase), None, Some("abc"));
    assert_eq!(o.as_deref(), Some(s::REBASE_OURS.get()));
}

#[test]
fn previews_are_short() {
    assert_eq!(preview(b"", 3), s::CONFLICT_NOTHING);
    assert_eq!(preview(b"a\r\nb\r\n", 3), "a\nb");
    assert_eq!(preview(b"1\n2\n3\n4\n5\n", 3), "1\n2\n3\n+2 more lines");
}

#[test]
fn names_the_sides_for_each_operation() {
    let (o, t) = side_names(Some(InProgress::Merge), Some("main"), Some("feature"));
    assert_eq!(
        (o.as_str(), t.as_str()),
        ("main (current branch)", "feature")
    );
    let (o, t) = side_names(Some(InProgress::Rebase), None, Some("abc1234 (add x)"));
    assert_eq!(o, s::REBASE_OURS);
    assert_eq!(t, "your commit abc1234 (add x)");
    let (_, t) = side_names(None, Some("main"), Some("Stashed changes"));
    assert_eq!(t, s::STASH_THEIRS);
    let (o, t) = side_names(Some(InProgress::CherryPick), None, None);
    assert_eq!(
        (o.as_str(), t.as_str()),
        (s::CURRENT_BRANCH.get(), s::INCOMING.get())
    );
}

#[test]
fn a_bare_id_is_named_by_its_branch() {
    let id = "6bf502173e2b6e0a7c4261fe487cb0143c80bb57";
    let on = |kind, name: &str| Ref {
        kind,
        name: name.into(),
        target: id.into(),
        is_head: false,
        upstream: None,
        ahead: 0,
        behind: 0,
        gone: false,
    };
    let refs = [
        on(RefKind::Branch, "topic"),
        on(RefKind::Remote, "origin/main"),
    ];
    assert_eq!(incoming_label(id, &refs, 7), "origin/main");
    assert_eq!(incoming_label(id, &refs[..1], 7), "topic");
    assert_eq!(incoming_label(id, &[], 7), "6bf5021");
    assert_eq!(incoming_label("feature", &refs, 7), "feature");
}
