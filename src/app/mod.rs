//! App-level state that is not tied to drawing: settings, the session, which views show which
//! repository, one open repository, time formatting, fuzzy matching.

pub mod autocomplete;
pub mod catch_up;
pub mod commit_help;
pub mod diff_rows;
pub mod drop;
pub mod file_edit;
pub mod file_preview;
pub mod file_tree;
pub mod find;
pub mod finder;
pub mod github_state;
pub mod hub;
pub mod licences;
pub mod links;
pub mod markdown;
pub mod name_tree;
pub mod nav;
pub mod notify;
pub mod palette;
pub mod picked;
pub mod ref_labels;
pub mod repo_sets;
pub mod repo_view;
pub mod review;
pub mod session;
pub mod settings;
pub mod suggest;
pub mod syntax;
pub mod tab_drag;
pub mod time;
pub mod unusual;
pub mod version_order;
pub mod views;
pub mod watch_filter;
pub mod word_diff;
