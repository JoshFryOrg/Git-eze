//! The smallest GitLab personal access token scopes for what the user wants the app to do: one
//! pure table, like GitHub's. GitLab scopes are not levels of one permission but separate names;
//! `api` covers `read_api`, so the smaller one is dropped when both would be asked.
//! Scope names from GitLab's documentation ("Personal access token scopes", checked 2026-12-16).

use crate::forge::accounts::Feature;

/// The scopes the token page is opened with: the usual read-and-write set.
pub const DEFAULT_SCOPES: [&str; 3] = ["api", "read_user", "write_repository"];

/// The scopes one feature needs (`read_user` is always added, to read who is signed in).
pub fn needs(f: Feature) -> &'static [&'static str] {
    match f {
        Feature::Browse => &["read_repository"],
        Feature::Push => &["write_repository"],
        Feature::ViewPulls | Feature::ReadIssues | Feature::Checks => &["read_api"],
        Feature::WritePulls | Feature::WriteIssues | Feature::Runs => &["api"],
        // App updates come from GitHub, whatever the repository uses.
        Feature::Updates => &[],
    }
}

/// The smallest set for `features`, as (scope, what it allows) pairs, sorted by name.
pub fn minimum(features: &[Feature]) -> Vec<(&'static str, &'static str)> {
    let mut scopes: Vec<&'static str> = vec!["read_user"];
    for f in features {
        for s in needs(*f) {
            if !scopes.contains(s) {
                scopes.push(s);
            }
        }
    }
    if scopes.contains(&"api") {
        scopes.retain(|s| *s != "read_api");
    }
    if scopes.contains(&"write_repository") {
        scopes.retain(|s| *s != "read_repository");
    }
    scopes.sort_unstable();
    scopes.into_iter().map(|s| (s, allows(s))).collect()
}

fn allows(scope: &str) -> &'static str {
    match scope {
        "api" | "write_repository" => "Read and write",
        _ => "Read-only",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_scopes() {
        assert_eq!(
            minimum(&[Feature::Browse, Feature::ViewPulls]),
            [
                ("read_api", "Read-only"),
                ("read_repository", "Read-only"),
                ("read_user", "Read-only")
            ]
        );
        let rw = minimum(&[
            Feature::Browse,
            Feature::Push,
            Feature::ViewPulls,
            Feature::WritePulls,
        ]);
        let names: Vec<_> = rw.iter().map(|e| e.0).collect();
        assert_eq!(names, ["api", "read_user", "write_repository"]);
        assert_eq!(
            names, DEFAULT_SCOPES,
            "the token page's default is the usual set"
        );
        assert_eq!(minimum(&[Feature::Updates]), [("read_user", "Read-only")]);
    }
}
