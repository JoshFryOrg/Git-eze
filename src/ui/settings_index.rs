//! What the Settings page holds: its groups, the one-line settings in each, and the search that
//! filters them by label, hint and keywords across every group (phase S3). Pure, so the filter
//! is tested without a window; `ui::tab::tools` draws each item.

use super::strings as s;

/// A group in Settings' side list, in the order it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Group {
    #[default]
    General,
    Appearance,
    Accounts,
    Repository,
    Advanced,
    About,
}

impl Group {
    pub const ALL: [Group; 6] = [
        Group::General,
        Group::Appearance,
        Group::Accounts,
        Group::Repository,
        Group::Advanced,
        Group::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Group::General => s::SETG_GENERAL.get(),
            Group::Appearance => s::SETG_APPEARANCE.get(),
            Group::Accounts => s::SETG_ACCOUNTS.get(),
            Group::Repository => s::SETG_REPOSITORY.get(),
            Group::Advanced => s::SETG_ADVANCED.get(),
            Group::About => s::SETG_ABOUT.get(),
        }
    }

    /// The next group down the side list (`down`) or up, wrapping at the ends.
    pub fn step(self, down: bool) -> Group {
        let i = Group::ALL.iter().position(|&g| g == self).unwrap_or(0);
        let n = Group::ALL.len();
        Group::ALL[if down { (i + 1) % n } else { (i + n - 1) % n }]
    }
}

/// One setting row (or, for Accounts and the repository's "More options", one block).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Pull,
    UpdateSubmodules,
    Fetch,
    PrBase,
    ReposFolder,
    Restore,
    Ai,
    AiMore,
    Theme,
    Scale,
    UiFont,
    MonoFont,
    Unusual,
    Avatars,
    BodyPictures,
    OsNotes,
    AccountList,
    Identity,
    Signin,
    Lfs,
    RepoAi,
    RepoMore,
    UpdateCheck,
    AutoCommitGraph,
    PrivateRefs,
    TerminalShell,
    TerminalsFollow,
    Josh,
    Programs,
    ForgeHosts,
    RepoForges,
    Backups,
    About,
    Licences,
}

/// An item's group and the words search looks through.
pub struct Entry {
    pub item: Item,
    pub group: Group,
    pub label: &'static str,
    pub hint: &'static str,
    /// Extra words someone might type for it, never shown.
    pub keywords: &'static str,
}

/// Every item, in the order it shows within its group.
pub fn entries() -> Vec<Entry> {
    use Group::*;
    use Item::*;
    let e = |item, group, label, hint, keywords| Entry {
        item,
        group,
        label,
        hint,
        keywords,
    };
    vec![
        e(
            Pull,
            General,
            s::SET_PULL.get(),
            s::SETH_PULL.get(),
            s::SETK_PULL.get(),
        ),
        e(
            Fetch,
            General,
            s::SET_FETCH.get(),
            s::SETH_FETCH.get(),
            s::SETK_FETCH.get(),
        ),
        e(
            TerminalShell,
            General,
            s::SET_TERM_SHELL.get(),
            s::SETH_TERM_SHELL.get(),
            s::SETK_TERM_SHELL.get(),
        ),
        e(
            PrBase,
            General,
            s::SET_PR_BASE.get(),
            "",
            s::SETK_PR_BASE.get(),
        ),
        e(
            ReposFolder,
            General,
            s::SET_REPOS_FOLDER.get(),
            s::SETH_REPOS_FOLDER.get(),
            s::SETK_REPOS_FOLDER.get(),
        ),
        e(
            Restore,
            General,
            s::SET_RESTORE.get(),
            "",
            s::SETK_RESTORE.get(),
        ),
        e(
            Ai,
            General,
            s::SET_AI.get(),
            s::SETH_AI.get(),
            s::SETK_AI.get(),
        ),
        e(
            AiMore,
            General,
            s::SET_MORE.get(),
            s::SET_AI.get(),
            s::SETK_AI.get(),
        ),
        e(
            Theme,
            Appearance,
            s::SET_THEME.get(),
            "",
            s::SETK_THEME.get(),
        ),
        e(
            Scale,
            Appearance,
            s::SET_SCALE.get(),
            "",
            s::SETK_SCALE.get(),
        ),
        e(
            UiFont,
            Appearance,
            s::SET_UI_FONT.get(),
            "",
            s::SETK_FONT.get(),
        ),
        e(
            MonoFont,
            Appearance,
            s::SET_MONO_FONT.get(),
            "",
            s::SETK_FONT.get(),
        ),
        e(
            UpdateSubmodules,
            General,
            s::SET_SUBMODULES.get(),
            s::SETH_SUBMODULES.get(),
            s::SETK_SUBMODULES.get(),
        ),
        e(
            Unusual,
            Appearance,
            s::SET_UNUSUAL.get(),
            s::SETH_UNUSUAL.get(),
            s::SETK_UNUSUAL.get(),
        ),
        e(
            Avatars,
            Appearance,
            s::SET_AVATARS.get(),
            s::SETH_AVATARS.get(),
            s::SETK_AVATARS.get(),
        ),
        e(
            BodyPictures,
            Appearance,
            s::SET_BODY_PICTURES.get(),
            s::SETH_BODY_PICTURES.get(),
            s::SETK_BODY_PICTURES.get(),
        ),
        e(
            OsNotes,
            General,
            s::SET_OS_NOTES.get(),
            s::SETH_OS_NOTES.get(),
            s::SETK_OS_NOTES.get(),
        ),
        e(
            AccountList,
            Accounts,
            s::ACCTS_HEADING.get(),
            "",
            s::SETK_ACCOUNTS.get(),
        ),
        e(
            Identity,
            Repository,
            s::ACCT_IDENTITY.get(),
            "",
            s::SETK_IDENTITY.get(),
        ),
        e(
            Signin,
            Repository,
            s::ACCT_GITHUB.get(),
            "",
            s::SETK_SIGNIN.get(),
        ),
        e(Lfs, Repository, s::RS_LFS.get(), "", s::SETK_LFS.get()),
        e(
            RepoAi,
            Repository,
            s::SET_REPO_AI.get(),
            "",
            s::SETK_REPO_AI.get(),
        ),
        e(
            RepoForges,
            Repository,
            s::SET_REPO_FORGES.get(),
            "",
            s::SETK_FORGES.get(),
        ),
        e(
            RepoMore,
            Repository,
            s::SET_MORE.get(),
            "",
            s::SETK_REPO_MORE.get(),
        ),
        e(
            UpdateCheck,
            Advanced,
            s::SET_UPDATE_CHECK.get(),
            "",
            s::SETK_UPDATES.get(),
        ),
        e(
            AutoCommitGraph,
            Advanced,
            s::SET_AUTO_COMMIT_GRAPH.get(),
            s::SETH_AUTO_CG.get(),
            s::SETK_AUTO_CG.get(),
        ),
        e(
            PrivateRefs,
            Advanced,
            s::SET_PRIVATE_REFS.get(),
            s::SETH_PRIVATE_REFS.get(),
            s::SETK_PRIVATE_REFS.get(),
        ),
        e(
            TerminalsFollow,
            Advanced,
            s::SET_TERMINALS_FOLLOW.get(),
            s::SETH_TERMINALS_FOLLOW.get(),
            s::SETK_TERMINALS.get(),
        ),
        e(
            ForgeHosts,
            Advanced,
            s::SET_FORGE_HOSTS.get(),
            s::SETH_FORGE_HOSTS.get(),
            s::SETK_FORGES.get(),
        ),
        e(
            Josh,
            Advanced,
            s::SET_JOSH.get(),
            s::SETH_JOSH.get(),
            s::SETK_JOSH.get(),
        ),
        e(
            Backups,
            Advanced,
            s::SET_BACKUPS.get(),
            s::SETH_BACKUPS.get(),
            s::SETK_BACKUPS.get(),
        ),
        e(
            Programs,
            Advanced,
            s::SET_PROGRAMS.get(),
            s::SETH_PROGRAMS.get(),
            s::SETK_PROGRAMS.get(),
        ),
        e(
            Item::About,
            Group::About,
            s::SET_ABOUT.get(),
            s::SETH_ABOUT.get(),
            s::SETK_ABOUT.get(),
        ),
        e(
            Licences,
            Group::About,
            s::SET_LICENCES.get(),
            s::SETH_LICENCES.get(),
            s::SETK_LICENCES.get(),
        ),
    ]
}

/// The items of one group, in order.
pub fn items_in(group: Group) -> Vec<Item> {
    entries()
        .into_iter()
        .filter(|e| e.group == group)
        .map(|e| e.item)
        .collect()
}

/// Whether every word of `query` appears (ignoring case) in the entry's label, hint, keywords
/// or group name. An empty query matches everything.
pub fn matches(query: &str, e: &Entry) -> bool {
    let hay = format!("{} {} {} {}", e.label, e.hint, e.keywords, e.group.label()).to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|w| hay.contains(w))
}

/// The items matching `query` across every group, grouped in side-list order.
pub fn filter(query: &str) -> Vec<(Group, Item)> {
    let all = entries();
    Group::ALL
        .iter()
        .flat_map(|&g| {
            all.iter()
                .filter(move |e| e.group == g)
                .filter(|e| matches(query, e))
                .map(move |e| (g, e.item))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Group, Item, entries, filter, items_in};

    fn items(q: &str) -> Vec<Item> {
        filter(q).into_iter().map(|(_, i)| i).collect()
    }

    #[test]
    fn an_empty_query_shows_everything_in_group_order() {
        assert_eq!(filter("").len(), entries().len());
        assert_eq!(filter("   ").len(), entries().len());
        let groups: Vec<Group> = filter("").into_iter().map(|(g, _)| g).collect();
        let mut sorted = groups.clone();
        sorted.sort_by_key(|g| Group::ALL.iter().position(|x| x == g));
        assert_eq!(groups, sorted);
    }

    #[test]
    fn search_finds_labels_ignoring_case_across_groups() {
        assert_eq!(items("THEME"), [Item::Theme]);
        // "font" is in two labels.
        assert_eq!(items("font"), [Item::UiFont, Item::MonoFont]);
    }

    #[test]
    fn search_finds_keywords_and_hints() {
        assert!(items("dark").contains(&Item::Theme));
        assert!(items("zoom").contains(&Item::Scale));
        assert!(items("gravatar").contains(&Item::Avatars));
        assert!(items("email").contains(&Item::Identity));
        assert!(items("commit-graph").contains(&Item::AutoCommitGraph));
        assert!(items("path").contains(&Item::Programs));
        assert!(items("claude").contains(&Item::Ai));
        assert!(items("claude").contains(&Item::RepoAi));
    }

    #[test]
    fn every_word_must_match() {
        assert_eq!(items("code font"), [Item::MonoFont]);
        assert!(items("theme gravatar").is_empty());
        assert!(items("no such setting").is_empty());
    }

    #[test]
    fn a_group_name_finds_its_items() {
        assert_eq!(items("advanced"), items_in(Group::Advanced));
        assert_eq!(items("appearance"), items_in(Group::Appearance));
    }

    #[test]
    fn every_group_has_items_and_steps_wrap() {
        for g in Group::ALL {
            assert!(!items_in(g).is_empty(), "{g:?}");
        }
        assert_eq!(Group::General.step(false), Group::About);
        assert_eq!(Group::About.step(true), Group::General);
        assert_eq!(Group::General.step(true), Group::Appearance);
    }
}
