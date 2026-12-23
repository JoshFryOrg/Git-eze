//! The smallest Azure DevOps personal access token scopes for what the user wants the app to do:
//! one pure table, like GitHub's and GitLab's. Each scope is an area with a level (`Code: Read`,
//! `Code: Read & write`); the higher level of one area covers the lower.
//! Scope names from Microsoft's "Personal access tokens" and "OAuth scopes" pages (checked
//! 2026-12-16).

use crate::forge::accounts::Feature;

const READ: &str = "Read";
const WRITE: &str = "Read & write";

/// The (area, level) one feature needs.
pub fn needs(f: Feature) -> Option<(&'static str, &'static str)> {
    match f {
        Feature::Browse | Feature::ViewPulls => Some(("Code", READ)),
        Feature::Push | Feature::WritePulls => Some(("Code", WRITE)),
        Feature::ReadIssues => Some(("Work Items", READ)),
        Feature::WriteIssues => Some(("Work Items", WRITE)),
        Feature::Checks => Some(("Build", READ)),
        // The app starts no pipelines here (`Capabilities::start_runs`).
        Feature::Runs => None,
        // App updates come from GitHub, whatever the repository uses.
        Feature::Updates => None,
    }
}

/// The smallest set for `features`, as (area, level) pairs sorted by area; `User Profile: Read`
/// is always asked, to read who is signed in.
pub fn minimum(features: &[Feature]) -> Vec<(&'static str, &'static str)> {
    let mut out: Vec<(&'static str, &'static str)> = vec![("User Profile", READ)];
    for (area, level) in features.iter().filter_map(|f| needs(*f)) {
        match out.iter_mut().find(|(a, _)| *a == area) {
            Some(e) if level == WRITE => e.1 = WRITE,
            Some(_) => {}
            None => out.push((area, level)),
        }
    }
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_scopes() {
        assert_eq!(
            minimum(&[Feature::Browse, Feature::ViewPulls, Feature::Checks]),
            [("Build", READ), ("Code", READ), ("User Profile", READ)]
        );
        assert_eq!(
            minimum(&[Feature::ViewPulls, Feature::WritePulls, Feature::ReadIssues]),
            [
                ("Code", WRITE),
                ("User Profile", READ),
                ("Work Items", READ)
            ]
        );
        assert_eq!(minimum(&[Feature::Updates]), [("User Profile", READ)]);
    }
}
