//! One look for a file's change everywhere (file lists, the tree, folder counts, diffs, the
//! work-in-progress row): yellow modified, green added, red deleted, blue renamed or copied,
//! purple conflicted. The colours are the theme's `base.*` tokens, which every theme sets to pass
//! WCAG AA as text on its backgrounds; each kind also has its own icon, so colour is never the only
//! sign.

use crate::ui::zoom::px;
use gpui_kit::assets::IconName;
use gpui_kit::component::Theme;
use gpui_kit::*;

/// What happened to a file, from git's one-letter status (`M`, `A`, `D`, `R`, `C`, `T`, `U`, `?`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Change {
    Modified,
    Added,
    Deleted,
    Renamed,
    Conflicted,
    /// Not a change (an unchanged file when browsing a commit's whole tree).
    Unchanged,
}

impl Change {
    pub fn from_letter(c: &str) -> Change {
        match c.chars().next() {
            Some('A' | '?') => Change::Added,
            Some('D') => Change::Deleted,
            Some('R' | 'C') => Change::Renamed,
            Some('U') => Change::Conflicted,
            Some('M' | 'T') => Change::Modified,
            _ => Change::Unchanged,
        }
    }

    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Change::Modified => theme.yellow,
            Change::Added => theme.green,
            Change::Deleted => theme.red,
            Change::Renamed => theme.blue,
            Change::Conflicted => theme.magenta,
            Change::Unchanged => theme.muted_foreground,
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Change::Modified => crate::ui::icons::FILE_MODIFIED,
            Change::Added => crate::ui::icons::FILE_ADDED,
            Change::Deleted => crate::ui::icons::FILE_DELETED,
            Change::Renamed => crate::ui::icons::FILE_RENAMED,
            Change::Conflicted => crate::ui::icons::FILE_CONFLICTED,
            Change::Unchanged => crate::ui::icons::FILE_UNCHANGED,
        }
    }
}

/// The status mark at the start of a file row: the kind's icon in its colour.
pub fn mark(letter: &str, theme: &Theme) -> AnyElement {
    let change = Change::from_letter(letter);
    div()
        .flex_none()
        .w(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .child(crate::ui::icons::row(change.icon()).text_color(change.color(theme)))
        .into_any_element()
}

/// Per-kind counts for a collapsed folder or a summary: "✎ 3  + 2  − 1", each in its colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub modified: usize,
    pub added: usize,
    pub deleted: usize,
    pub renamed: usize,
    pub conflicted: usize,
}

impl Counts {
    pub fn add(&mut self, letter: &str) {
        match Change::from_letter(letter) {
            Change::Modified => self.modified += 1,
            Change::Added => self.added += 1,
            Change::Deleted => self.deleted += 1,
            Change::Renamed => self.renamed += 1,
            Change::Conflicted => self.conflicted += 1,
            Change::Unchanged => {}
        }
    }

    pub fn total(&self) -> usize {
        self.modified + self.added + self.deleted + self.renamed + self.conflicted
    }

    /// Small coloured chips, one per kind present.
    pub fn chips(&self, theme: &Theme) -> Vec<AnyElement> {
        [
            (Change::Conflicted, self.conflicted),
            (Change::Modified, self.modified),
            (Change::Added, self.added),
            (Change::Deleted, self.deleted),
            (Change::Renamed, self.renamed),
        ]
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .map(|(c, n)| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap_0p5()
                .text_xs()
                .text_color(c.color(theme))
                .child(crate::ui::icons::inline(c.icon()).text_color(c.color(theme)))
                .child(n.to_string())
                .into_any_element()
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Change, Counts};

    #[test]
    fn letters_map_to_kinds_and_counts_add_up() {
        assert_eq!(Change::from_letter("M"), Change::Modified);
        assert_eq!(Change::from_letter("?"), Change::Added);
        assert_eq!(Change::from_letter("R100"), Change::Renamed);
        assert_eq!(Change::from_letter("D"), Change::Deleted);
        assert_eq!(Change::from_letter("U"), Change::Conflicted);
        assert_eq!(Change::from_letter(""), Change::Unchanged);
        let mut c = Counts::default();
        for l in ["M", "M", "A", "D", "R", " "] {
            c.add(l);
        }
        assert_eq!((c.modified, c.added, c.deleted, c.renamed), (2, 1, 1, 1));
        assert_eq!(c.total(), 5);
    }
}
