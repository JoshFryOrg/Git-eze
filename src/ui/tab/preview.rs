//! The preview before a risky action (N1b): what a reset, merge, rebase or force-push would do,
//! worked out off the UI thread (`Repo::preview`, no working-tree change) and shown in the
//! confirmation before it runs.

use gpui_kit::component::button::ButtonVariant;

use super::branches::error_text;
use super::*;
use crate::git::oid;
use crate::git::preview::{Preview, Risky};

/// The most commits named in a preview; the rest are counted.
const NAMED: usize = 8;

/// The preview in plain words, for a confirmation. Pure.
pub(super) fn preview_text(action: &Risky, p: &Preview, abbrev: usize) -> String {
    let mut parts: Vec<String> = Vec::new();
    let list = |commits: &[crate::git::timeline::Commit]| {
        let mut lines: Vec<String> = commits
            .iter()
            .take(NAMED)
            .map(|c| format!("  {} {}", oid::short(&c.id, abbrev), c.subject))
            .collect();
        if commits.len() > NAMED {
            lines.push(crate::msg!("pv-more-lines", count = commits.len() - NAMED));
        }
        lines.join("\n")
    };
    if p.remote_moved {
        parts.push(s::PV_REMOTE_MOVED.to_string());
    }
    if !p.moved.is_empty() {
        let head = match action {
            Risky::Merge(_) | Risky::MergeInto { .. } => s::PV_COMING_IN,
            Risky::CherryPick(_) => s::PV_COPIED,
            _ => s::PV_REPLAYED,
        };
        parts.push(format!("{head} ({})\n{}", p.moved.len(), list(&p.moved)));
    }
    if !p.lost.is_empty() {
        let head = match action {
            Risky::ForcePush => s::PV_LOST_REMOTE,
            _ => s::PV_LOST,
        };
        parts.push(format!("{head} ({})\n{}", p.lost.len(), list(&p.lost)));
    }
    if !p.conflicts.is_empty() {
        let head = match action {
            Risky::Rebase(_) | Risky::RebaseBranch { .. } => s::PV_MAY_CONFLICT,
            _ => s::PV_CONFLICT,
        };
        let files: Vec<&str> = p.conflicts.iter().take(NAMED).map(String::as_str).collect();
        let more = p.conflicts.len().saturating_sub(NAMED);
        let mut t = match &p.stops_at {
            Some(c) => format!(
                "{}\n{head}\n  {}",
                crate::msg!(
                    "pv-stops-at-commit",
                    commit = oid::short(&c.id, abbrev),
                    subject = c.subject
                ),
                files.join("\n  ")
            ),
            None => format!("{head}\n  {}", files.join("\n  ")),
        };
        if more > 0 {
            t.push_str(&format!("\n{}", crate::msg!("pv-more-lines", count = more)));
        }
        parts.push(t);
    }
    if p.is_safe() && p.moved.is_empty() {
        parts.push(s::PV_SAFE.to_string());
    }
    parts.join("\n\n")
}

impl Tab {
    /// Works out `action`'s preview off the UI thread, then asks with `base` and the preview
    /// (`variant`: danger when something can be lost). `go` runs once the user agrees.
    pub(super) fn confirm_with_preview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: Risky,
        words: (&'static str, &'static str),
        base: String,
        go: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(repo) = self.repo.as_ref().map(|s| s.repo.clone()) else {
            return;
        };
        let abbrev = self.abbrev();
        cx.spawn_in(window, async move |this, cx| {
            let a = action.clone();
            let p = async move { repo.preview(&a).await.map_err(|e| error_text(&e)) }.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let (variant, text) = match &p {
                    Ok(p) if p.is_safe() => {
                        (ButtonVariant::Primary, preview_text(&action, p, abbrev))
                    }
                    Ok(p) => (ButtonVariant::Danger, preview_text(&action, p, abbrev)),
                    Err(e) => (ButtonVariant::Danger, crate::msg!("pv-failed-e", e)),
                };
                this.confirm_as(window, cx, variant, words, format!("{base}\n\n{text}"), go);
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Preview, Risky, preview_text, s};
    use crate::git::timeline::Commit;

    fn c(n: usize) -> Commit {
        Commit {
            id: format!("{n:040}"),
            time: 0,
            parents: 1,
            subject: format!("c{n}"),
        }
    }

    #[test]
    fn names_what_is_lost_moved_and_conflicting() {
        let safe = preview_text(&Risky::Reset("x".into()), &Preview::default(), 7);
        assert_eq!(safe, s::PV_SAFE);
        let p = Preview {
            lost: (0..10).map(c).collect(),
            conflicts: vec!["a.txt".into()],
            ..Default::default()
        };
        let t = preview_text(&Risky::Merge("x".into()), &p, 7);
        assert!(t.contains(s::PV_LOST.get()) && t.contains("(10)"));
        assert!(
            t.contains(&crate::msg!("pv-more-two")),
            "8 named, 2 counted"
        );
        assert!(t.contains(s::PV_CONFLICT.get()) && t.contains("a.txt"));
        let rebase = Preview {
            moved: vec![c(1)],
            conflicts: vec!["b".into()],
            ..Default::default()
        };
        let t = preview_text(&Risky::Rebase("x".into()), &rebase, 7);
        assert!(t.contains(s::PV_REPLAYED.get()) && t.contains(s::PV_MAY_CONFLICT.get()));
        assert!(!t.contains(s::PV_STOPS_AT.get()));
        let stops = Preview {
            stops_at: Some(c(3)),
            ..rebase.clone()
        };
        let t = preview_text(&Risky::Rebase("x".into()), &stops, 7);
        assert!(t.contains(s::PV_STOPS_AT.get()) && t.contains("c3"));
        let push = Preview {
            lost: vec![c(2)],
            remote_moved: true,
            ..Default::default()
        };
        let t = preview_text(&Risky::ForcePush, &push, 7);
        assert!(t.starts_with(s::PV_REMOTE_MOVED.get()) && t.contains(s::PV_LOST_REMOTE.get()));
    }
}
