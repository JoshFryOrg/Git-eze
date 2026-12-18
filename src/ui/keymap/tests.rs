use super::{Area, area_of, by_area, commands, pretty};

#[test]
fn the_sheet_groups_every_command_under_an_area() {
    let cmds = commands();
    let general: Vec<&str> = cmds
        .iter()
        .filter(|c| c.area == Area::General)
        .map(|c| c.id)
        .collect();
    assert_eq!(
        general,
        [
            "command-palette",
            "shortcut-sheet",
            "refresh",
            "open-settings",
            "settings-search",
            "settings-next-group",
            "settings-prev-group",
            "open-updates",
            "show-welcome",
        ],
        "a new command is filed under an area in area_of"
    );
    let all: Vec<usize> = (0..cmds.len()).collect();
    let groups = by_area(&cmds, &all);
    assert_eq!(groups[0].0, Area::General);
    assert!(groups.windows(2).all(|w| w[0].0 < w[1].0));
    assert_eq!(groups.iter().map(|g| g.1.len()).sum::<usize>(), cmds.len());
    assert_eq!(area_of("ai-review"), Area::Ai);
}

#[test]
fn no_key_is_bound_twice_in_one_context() {
    let mut seen = std::collections::HashSet::new();
    for c in commands() {
        for k in c.keys {
            assert!(
                seen.insert((k.to_string(), c.context)),
                "{k} in {:?} is bound twice",
                c.context
            );
        }
    }
    // The rebase editor's own keys live in the "Rebase" context only.
    assert!(commands().iter().all(|c| c.context != Some("Rebase")));
}

#[test]
fn every_command_has_a_label_and_distinct_labels() {
    let mut labels = std::collections::HashSet::new();
    for c in commands() {
        assert!(!c.label.is_empty());
        assert!(labels.insert(c.label), "{} listed twice", c.label);
    }
}

#[test]
fn every_command_has_a_stable_unique_id_and_a_command_line_side() {
    use super::{Cli, cli};
    let mut ids = std::collections::HashSet::new();
    for c in commands() {
        assert!(!c.id.is_empty(), "{} has no id", c.label);
        assert!(
            c.id.chars().all(|ch| ch.is_ascii_lowercase() || ch == '-'),
            "{} is not kebab-case",
            c.id
        );
        assert!(ids.insert(c.id), "{} is used twice", c.id);
        match cli(c.id) {
            None => panic!(
                "{} has neither a command line nor a UiOnly reason in keymap::cli",
                c.id
            ),
            Some(Cli::UiOnly(why)) => assert!(!why.is_empty()),
            Some(Cli::Command(words)) => {
                let w: Vec<&str> = words.split_whitespace().collect();
                let two = w.get(1).map(|v| format!("{}.{v}", w[0]));
                let found = two
                    .as_deref()
                    .and_then(crate::cli::table::find)
                    .or_else(|| crate::cli::table::find(w[0]));
                assert!(
                    found.is_some(),
                    "{} names `{words}`, not a CLI command",
                    c.id
                );
            }
        }
    }
}

/// The ids are a promise to scripts and agents: renaming one is a deliberate change here.
#[test]
fn ids_are_stable() {
    let ids: Vec<&str> = commands().iter().map(|c| c.id).collect();
    let want: Vec<&str> = include_str!("../keymap_ids.txt").lines().collect();
    assert_eq!(
        ids, want,
        "a keymap id changed: update src/ui/keymap_ids.txt on purpose"
    );
}

#[test]
fn keys_read_as_people_write_them() {
    assert_eq!(pretty("ctrl-shift-p"), "Ctrl+Shift+P");
    assert_eq!(pretty("ctrl--"), "Ctrl+-");
    assert_eq!(pretty("alt-left"), "Alt+←");
    assert_eq!(pretty("f1"), "F1");
    assert_eq!(pretty("ctrl-/"), "Ctrl+/");
}
