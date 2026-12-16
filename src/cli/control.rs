//! The client side of the control channel to the running app.

/// Whether the app is running. Until the control channel lands (phase 4) this cannot be known
/// and is false.
pub fn app_running() -> bool {
    false
}
