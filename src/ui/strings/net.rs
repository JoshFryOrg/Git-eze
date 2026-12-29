//! The words of signing in with a name and password, updates without gh, and AI through a hosted
//! service.

use super::Text;
use crate::msg;

// Signing in to git with a name and password or a token (`ui::tab::signin_git`)

pub const GL_WAY_PASSWORD: Text = Text::new("gl-way-password");
pub const GL_WITHOUT_GH: Text = Text::new("gl-without-gh");
pub const GL_WITHOUT_GH_NOTE: Text = Text::new("gl-without-gh-note");
pub const GL_NAME: Text = Text::new("gl-name");
pub const GL_NAME_HINT: Text = Text::new("gl-name-hint");
pub const GL_PASSWORD: Text = Text::new("gl-password");
pub const GL_TWO_STEP: Text = Text::new("gl-two-step");
pub const GL_USE_TOKEN: Text = Text::new("gl-use-token");
pub const GL_KEPT_HELPER: Text = Text::new("gl-kept-helper");
pub const GL_KEPT_FILE: Text = Text::new("gl-kept-file");
pub const GL_KEPT_MEMORY: Text = Text::new("gl-kept-memory");
pub const GL_NOBODY: Text = Text::new("gl-nobody");
pub const GL_NOT_HTTPS: Text = Text::new("gl-not-https");
pub const GL_NO_NAME: Text = Text::new("gl-no-name");
pub const GL_NO_SECRET: Text = Text::new("gl-no-secret");
pub const GL_BAD_TEXT: Text = Text::new("gl-bad-text");
pub const GL_NOT_KEPT: Text = Text::new("gl-not-kept");
pub const GL_REFUSED: Text = Text::new("gl-refused");
pub const GL_AGAIN: Text = Text::new("gl-again");
pub const GL_SAVED: Text = Text::new("gl-saved");
pub const GL_SIGN_IN: Text = Text::new("gl-sign-in");
pub const GL_FORGET: Text = Text::new("gl-forget");
pub const GL_FORGET_TITLE: Text = Text::new("gl-forget-title");
pub const GL_FORGET_BODY: Text = Text::new("gl-forget-body");
pub const GL_FORGOTTEN: Text = Text::new("gl-forgotten");

// Updates without gh (`updates::direct`)

pub const UPD_OFFLINE: Text = Text::new("upd-offline");
pub const UPD_LIMITED: Text = Text::new("upd-limited");

// AI through a hosted service (`ai::hosted`)

/// A one-time notice for the provider the request goes to: a hosted service is named, and that
/// it charges is said.
pub fn ai_notice(notice: Text, kind: crate::ai::ProviderKind) -> String {
    let who = match crate::ai::hosted::service(kind) {
        None if kind == crate::ai::ProviderKind::Codex => msg!("ai-by-codex"),
        None => msg!("ai-by-claude-code"),
        Some(s) => msg!("ai-by-hosted", company = s.company),
    };
    crate::app::i18n::fill(notice.id(), &[("who", crate::app::i18n::Slot::slot(&who))])
}

/// "Send to …?", naming who receives it.
pub fn ai_preview_title(kind: crate::ai::ProviderKind) -> &'static str {
    use crate::ui::strings as s;
    match kind {
        crate::ai::ProviderKind::Codex => s::AI_PREVIEW_TITLE_CODEX.get(),
        _ => s::AI_PREVIEW_TITLE.get(),
    }
}

pub fn ai_status_hosted(company: &str) -> String {
    msg!("ai-status-hosted", company)
}

pub const AK_ROW: Text = Text::new("ak-row");
pub const AK_HINT: Text = Text::new("ak-hint");
pub const AK_SET_UP: Text = Text::new("ak-set-up");
pub const AK_CHANGE: Text = Text::new("ak-change");
pub const AK_REMOVE: Text = Text::new("ak-remove");
pub const AK_TITLE: Text = Text::new("ak-title");
pub const AK_BODY: Text = Text::new("ak-body");
pub const AK_GET: Text = Text::new("ak-get");
pub const AK_KEY: Text = Text::new("ak-key");
pub const AK_SAVE: Text = Text::new("ak-save");
pub const AK_EMPTY: Text = Text::new("ak-empty");
pub const AK_KEPT: Text = Text::new("ak-kept");
pub const AK_KEPT_SESSION: Text = Text::new("ak-kept-session");
pub const AK_REMOVE_TITLE: Text = Text::new("ak-remove-title");
pub const AK_REMOVE_BODY: Text = Text::new("ak-remove-body");
pub const AK_REMOVED: Text = Text::new("ak-removed");
pub const AK_NOT_REMOVED: Text = Text::new("ak-not-removed");
pub const AK_MODEL: Text = Text::new("ak-model");
pub const AK_MODEL_HINT: Text = Text::new("ak-model-hint");
pub const AK_MISSING: Text = Text::new("ak-missing");
pub const AK_REFUSED: Text = Text::new("ak-refused");
pub const AK_SCOPE: Text = Text::new("ak-scope");

#[cfg(test)]
mod tests {
    use crate::ai::ProviderKind;
    use crate::ui::strings as s;

    #[test]
    fn every_ai_notice_names_the_service_and_says_it_charges() {
        for n in [
            s::AI_NOTICE,
            s::SC_NOTICE,
            s::AI_NOTICE_ANY,
            s::AI_CONFLICT_NOTICE,
            s::AI_ERROR_NOTICE,
            s::AI_RELEASE_NOTICE,
        ] {
            assert!(s::ai_notice(n, ProviderKind::Claude).contains("Claude Code sign-in"));
            let codex = s::ai_notice(n, ProviderKind::Codex);
            assert!(codex.contains("OpenAI") && !codex.contains("Claude"));
            let hosted = s::ai_notice(n, ProviderKind::Anthropic);
            assert!(
                hosted.contains("charged to your Anthropic account"),
                "{}",
                n.id()
            );
            assert!(!hosted.contains("Claude Code"), "{}", n.id());
        }
    }
}
