//! The one way into signing in to GitHub. Phase 18b (S1) replaces this body with the sign-in
//! flow; until then it opens the Settings page, where the Accounts section signs in.

use gpui_kit::*;

/// Opens the sign-in to GitHub (the welcome's step 2, and later Push and the PR panel).
pub fn open_sign_in(window: &mut Window, cx: &mut App) {
    window.dispatch_action(Box::new(super::keymap::OpenSettings), cx);
}
