//! The words of signing in with a name and password, updates without gh, and AI through a hosted
//! service.

// Signing in to git with a name and password or a token (`ui::tab::signin_git`)

pub const GL_WAY_PASSWORD: &str = "Use a name and password";
pub const GL_TITLE: &str = "Sign in to";
pub const GL_WITHOUT_GH: &str = "Continue without it";
pub const GL_WITHOUT_GH_NOTE: &str =
    "Without gh you can still push and pull with a token. Pull requests need gh.";
pub const GL_NAME: &str = "Name";
pub const GL_NAME_HINT: &str = "Your user name on this server";
pub const GL_PASSWORD: &str = "Password";
pub const GL_TWO_STEP: &str = "If your account asks for a code when you sign in, use a token.";
pub const GL_TOKENS_ONLY: &str = "doesn't take account passwords for git. Use a token instead.";
pub const GL_USE_TOKEN: &str = "Use a token";
pub const GL_KEPT_HELPER: &str = "Your git keeps it, not Git-eze.";
pub const GL_KEPT_FILE: &str =
    "Your git keeps it, in a plain text file in your home folder. Git-eze keeps nothing.";
pub const GL_KEPT_MEMORY: &str =
    "Your git keeps it for a while, then asks again. Git-eze keeps nothing.";
pub const GL_NOBODY: &str = "Git on this computer has nowhere safe to keep a password, so it can't be saved. Set up a credential helper for git first, or use SSH.";
pub const GL_NOBODY_DETAIL: &str = "Set one up with:";
pub const GL_NOT_HTTPS: &str =
    "This repository's address is not https, so it takes no name and password.";
pub const GL_NO_NAME: &str = "Type your user name.";
pub const GL_NO_SECRET: &str = "Type your password.";
pub const GL_BAD_TEXT: &str = "A name or password can't hold a line break.";
pub const GL_ADDRESS_NAMES: &str =
    "This repository's address already names a user. Sign in with that name:";
pub const GL_NOT_KEPT: &str = "Your git did not keep it, so it would ask again every time. Check which credential helper git uses here.";
pub const GL_REFUSED: &str =
    "The server didn't accept that name and password. Nothing was kept: type them again.";
pub const GL_AGAIN: &str = "The server didn't accept your sign-in.";
pub const GL_SAVED: &str = "Signed in. Your git keeps the login for";
pub const GL_SIGN_IN: &str = "Sign in…";
pub const GL_FORGET: &str = "Forget";
pub const GL_FORGET_TITLE: &str = "Forget this login?";
pub const GL_FORGET_BODY: &str =
    "Your git forgets the password or token kept for this name. You sign in again next time.";
pub const GL_FORGOTTEN: &str = "The saved login was forgotten.";

// Updates without gh (`updates::direct`)

pub const UPD_OFFLINE: &str =
    "GitHub could not be reached. Check your connection, then press Check now.";
pub const UPD_LIMITED: &str =
    "GitHub answers only so many requests an hour without a sign-in. Try again later, or sign in.";
pub const UPD_LIMITED_IN: &str =
    "GitHub answers only so many requests an hour without a sign-in. Sign in, or try again in";
pub const UPD_LIMITED_MINUTES: &str = "minutes.";

// AI through a hosted service (`ai::hosted`)

/// How the notices written for Claude Code say who receives what is sent.
const BY_CLAUDE_CODE: &str = "Claude using your own Claude Code sign-in";

/// A one-time notice for the provider the request goes to: a hosted service is named, and that
/// it charges is said.
pub fn ai_notice(notice: &str, kind: crate::ai::ProviderKind) -> String {
    match crate::ai::hosted::service(kind) {
        None => notice.into(),
        Some(service) => {
            let who = service.company;
            let by =
                format!("{who}, using your API key: each request is charged to your {who} account");
            notice.replace(BY_CLAUDE_CODE, &by)
        }
    }
}

pub fn ai_status_hosted(company: &str) -> String {
    format!("Asks {company} with your API key, only when you ask. Each request is charged.")
}

pub const AK_ROW: &str = "Claude with an API key";
pub const AK_HINT: &str = "Asks Anthropic directly, without Claude Code. Each request is charged to your Anthropic account.";
pub const AK_SET_UP: &str = "Set up…";
pub const AK_CHANGE: &str = "Change key…";
pub const AK_REMOVE: &str = "Remove";
pub const AK_TITLE: &str = "Use Claude with an API key";
pub const AK_BODY: &str = "Make a key on Anthropic's site, then paste it here. Each request is charged to your Anthropic account.";
pub const AK_GET: &str = "Get a key";
pub const AK_KEY: &str = "API key";
pub const AK_SAVE: &str = "Save";
pub const AK_CHECKING: &str = "Checking the key…";
pub const AK_EMPTY: &str = "Paste your API key first.";
pub const AK_KEPT: &str = "Claude is ready. This computer's password store keeps the key.";
pub const AK_KEPT_SESSION: &str = "Claude is ready. This computer has nowhere safe to keep the key, so you will need to paste it again after closing Git-eze.";
pub const AK_REMOVE_TITLE: &str = "Remove the API key?";
pub const AK_REMOVE_BODY: &str = "Git-eze forgets the key and stops asking Anthropic. The key itself still works until you delete it on Anthropic's site.";
pub const AK_REMOVED: &str = "The API key was removed.";
pub const AK_NOT_REMOVED: &str =
    "This computer's password store would not open, so the key is still in it. Try again.";
pub const AK_MODEL: &str = "Model";
pub const AK_MODEL_HINT: &str = "Opus costs the most and Haiku the least.";
pub const AK_MISSING: &str = "There is no API key to use. Add it again in Settings.";
pub const AK_REFUSED: &str = "Anthropic didn't accept the API key. Check it in Settings.";
pub const AK_SCOPE: &str =
    "This key covers a whole organisation. Make one for a single workspace and paste that.";

#[cfg(test)]
mod tests {
    use crate::ai::ProviderKind;
    use crate::ui::strings as s;

    #[test]
    fn every_ai_notice_names_the_service_and_says_it_charges() {
        for n in [
            s::AI_NOTICE,
            s::AI_NOTICE_ANY,
            s::AI_CONFLICT_NOTICE,
            s::AI_ERROR_NOTICE,
            s::AI_RELEASE_NOTICE,
        ] {
            assert_eq!(s::ai_notice(n, ProviderKind::Claude), n);
            let hosted = s::ai_notice(n, ProviderKind::Anthropic);
            assert!(hosted.contains("charged to your Anthropic account"), "{n}");
            assert!(!hosted.contains("Claude Code"), "{n}");
        }
    }
}
