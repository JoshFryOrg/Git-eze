//! One module per command group: each parses nothing (clap did), calls the same typed function
//! the app calls, and shapes the answer.

pub mod ai;
pub mod ai_key;
pub mod ai_split;
pub mod branch;
pub mod ease;
pub mod flow;
pub mod folders;
pub mod git_login;
pub mod github;
pub mod history;
pub mod inspect;
pub mod large;
pub mod meta;
pub mod repo;
pub mod repo_sets;
pub mod safety;
pub mod settings;
pub mod signing;
pub mod sync;
pub mod work;
