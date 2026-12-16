//! What a backend can do. The UI asks these, never which provider it is talking to: a missing
//! capability hides its control (or greys it out with the reason).

/// One backend's features. `NONE` is a remote with no provider (plain git).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    /// Change requests can be listed, opened, checked out and commented on.
    pub change_requests: bool,
    /// A change request can be opened as a draft, and marked ready.
    pub drafts: bool,
    /// Approve / request changes.
    pub reviews: bool,
    /// Merge, squash and rebase from the app.
    pub merge: bool,
    /// CI results for a commit or change request.
    pub checks: bool,
    /// Failed CI jobs can be run again.
    pub check_reruns: bool,
    pub issues: bool,
    /// The provider has its own accounts that the app can sign in to (through its CLI).
    pub accounts: bool,
}

impl Capabilities {
    pub const NONE: Capabilities = Capabilities {
        change_requests: false,
        drafts: false,
        reviews: false,
        merge: false,
        checks: false,
        check_reruns: false,
        issues: false,
        accounts: false,
    };
    pub const ALL: Capabilities = Capabilities {
        change_requests: true,
        drafts: true,
        reviews: true,
        merge: true,
        checks: true,
        check_reruns: true,
        issues: true,
        accounts: true,
    };

    /// Any provider feature at all: false means the UI shows git features only.
    pub fn any(&self) -> bool {
        *self != Self::NONE
    }
}
