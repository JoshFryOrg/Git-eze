//! The neutral types every [`Forge`](super::Forge) backend speaks. Today their shape is the one
//! GitHub's `gh --json` gives (the first backend); a new backend's parser fills the same structs,
//! and a field it has no value for stays empty. Names follow the glossary: a "change request" is
//! GitHub's pull request and GitLab's merge request.

pub use super::github::args::{MergeMethod, NewPr as NewChangeRequest, ReviewKind};
pub use super::github::model::{
    Check, CheckState, Issue, Login as ForgeUser, PrDetail as ChangeRequestDetail,
    PullRequest as ChangeRequest, Review, Run as CheckRun, rollup,
};
