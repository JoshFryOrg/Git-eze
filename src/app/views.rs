//! Saved views (N2f): named sets of graph filters per repository ("my branches", `release/*`,
//! "last week"), switched from the graph's bar or the palette. Pure: a view becomes a `Walk`
//! against the refs and the day it is applied on.

use serde::{Deserialize, Serialize};

use crate::app::settings::{ColumnWidths, GraphColumn, LayoutPrefs};
use crate::git::log::Walk;

/// One saved view. `only` and `hide` hold full ref names or patterns with `*`
/// (`refs/heads/release/*`); `since_days` is relative ("the last 7 days") so a view stays
/// useful tomorrow.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedView {
    pub name: String,
    pub only: Vec<String>,
    pub hide: Vec<String>,
    pub author: Option<String>,
    pub since_days: Option<u32>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub first_parent: bool,
    pub merges_only: bool,
    /// The graph columns as they were when saved; `None` in views saved before columns were
    /// kept (and from the command line), which leave the columns as they are.
    pub columns: Option<ViewColumns>,
    /// The graph search open when the view was saved, reopened with it.
    pub search: Option<crate::git::search::Query>,
}

/// A view's graph columns: widths, which are hidden, and their order left to right.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewColumns {
    pub widths: ColumnWidths,
    pub hidden: Vec<GraphColumn>,
    pub order: Vec<GraphColumn>,
}

impl ViewColumns {
    /// The columns in `layout`.
    pub fn from_layout(layout: &LayoutPrefs) -> Self {
        ViewColumns {
            widths: layout.columns(),
            hidden: layout.hidden_columns.clone(),
            order: GraphColumn::ordered(&layout.column_order),
        }
    }

    /// `layout` with these columns in place of its own (panel widths kept).
    pub fn apply(&self, layout: LayoutPrefs) -> LayoutPrefs {
        let mut l = layout.with_columns(self.widths);
        l.hidden_columns = self.hidden.clone();
        l.column_order = self.order.clone();
        l
    }
}

/// `*` matches any run of characters (slashes included). Pure.
pub fn glob(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !text.starts_with(first) || !text.ends_with(last) || text.len() < first.len() + last.len() {
        return false;
    }
    let mut rest = &text[first.len()..text.len() - last.len()];
    for p in &parts[1..parts.len() - 1] {
        match rest.find(p) {
            Some(i) => rest = &rest[i + p.len()..],
            None => return false,
        }
    }
    true
}

/// Patterns expanded against the full ref names that exist; plain names pass through.
fn expand(patterns: &[String], refs: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for p in patterns {
        if p.contains('*') {
            out.extend(refs.iter().filter(|r| glob(p, r)).cloned());
        } else {
            out.push(p.clone());
        }
    }
    out.dedup();
    out
}

/// The day `days` before `today` (`YYYY-MM-DD`, both as days since 1970-01-01). Pure.
pub fn day_string(days_since_epoch: i64) -> String {
    // Howard Hinnant's civil-from-days.
    let z = days_since_epoch + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

impl SavedView {
    /// The view as of the current filters.
    pub fn from_walk(name: &str, w: &Walk) -> Self {
        SavedView {
            name: name.to_string(),
            only: w.only.clone(),
            hide: w.hide.clone(),
            author: w.author.clone(),
            since_days: None,
            since: w.since.clone(),
            until: w.until.clone(),
            first_parent: w.first_parent,
            merges_only: w.merges_only,
            columns: None,
            search: None,
        }
    }

    /// The walk this view means today (`today` in days since 1970-01-01), its patterns
    /// expanded against `refs` (full names); `private_refs` is kept from the setting.
    pub fn to_walk(&self, refs: &[String], today: i64, private_refs: bool) -> Walk {
        let mut only = expand(&self.only, refs);
        // A pattern that matches nothing must not turn into "show everything".
        if only.is_empty() && !self.only.is_empty() {
            only = self.only.clone();
        }
        Walk {
            only,
            hide: expand(&self.hide, refs),
            author: self.author.clone(),
            since: self
                .since_days
                .map(|d| day_string(today - i64::from(d)))
                .or_else(|| self.since.clone()),
            until: self.until.clone(),
            first_parent: self.first_parent,
            merges_only: self.merges_only,
            private_refs,
        }
    }
}

/// A view needs a name with something other than spaces in it.
pub fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
}

/// Today in days since 1970-01-01 (UTC).
pub fn today() -> i64 {
    crate::app::time::now().div_euclid(86_400)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_are_kept_and_restored_and_old_views_still_load() {
        let mut l = LayoutPrefs {
            hidden_columns: vec![GraphColumn::Sha],
            author_width: 200.,
            column_order: vec![GraphColumn::Message, GraphColumn::Graph],
            ..Default::default()
        };
        let c = ViewColumns::from_layout(&l);
        assert_eq!(
            c.order[..3],
            [GraphColumn::Message, GraphColumn::Graph, GraphColumn::Refs]
        );
        l = LayoutPrefs::default();
        let back = c.apply(l);
        assert_eq!(back.author_width, 200.);
        assert_eq!(back.hidden_columns, [GraphColumn::Sha]);
        assert_eq!(back.column_order, c.order);
        let old: SavedView =
            toml::from_str("name = \"mine\"\nonly = [\"refs/heads/main\"]").unwrap();
        assert_eq!(old.columns, None);
        assert_eq!(old.only, ["refs/heads/main"]);
    }

    #[test]
    fn a_view_needs_a_name_beyond_spaces() {
        assert!(valid_name("mine"));
        assert!(!valid_name(""));
        assert!(!valid_name("  	 "));
    }

    #[test]
    fn globs_match_ref_names() {
        assert!(glob("refs/heads/release/*", "refs/heads/release/1.2"));
        assert!(glob("refs/heads/*/fix", "refs/heads/a/b/fix"));
        assert!(!glob("refs/heads/release/*", "refs/heads/main"));
        assert!(glob("refs/heads/main", "refs/heads/main"));
        assert!(!glob("a*a", "a"));
    }

    #[test]
    fn days_print_as_dates() {
        assert_eq!(day_string(0), "1970-01-01");
        assert_eq!(day_string(20_439), "2025-12-17");
        assert_eq!(day_string(11_016), "2000-02-29");
    }

    #[test]
    fn a_view_becomes_a_walk_with_patterns_and_relative_days() {
        let refs: Vec<String> = [
            "refs/heads/main",
            "refs/heads/release/1",
            "refs/heads/release/2",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let v = SavedView {
            name: "releases, last week".into(),
            only: vec!["refs/heads/release/*".into()],
            since_days: Some(7),
            ..Default::default()
        };
        let w = v.to_walk(&refs, 10, true);
        assert_eq!(w.only, ["refs/heads/release/1", "refs/heads/release/2"]);
        assert_eq!(w.since.as_deref(), Some("1970-01-04"));
        assert!(w.private_refs);
        // Nothing matching keeps the pattern, so the graph is empty rather than everything.
        let none = SavedView {
            only: vec!["refs/heads/nope/*".into()],
            ..Default::default()
        };
        assert_eq!(none.to_walk(&refs, 0, false).only, ["refs/heads/nope/*"]);
    }

    #[test]
    fn the_current_filters_round_trip() {
        let w = Walk {
            only: vec!["refs/heads/main".into()],
            author: Some("ann".into()),
            first_parent: true,
            ..Walk::default()
        };
        let v = SavedView::from_walk("mine", &w);
        assert_eq!(v.to_walk(&[], 0, false), w);
    }
}
