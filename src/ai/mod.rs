//! AI assistance through the user's own AI program (Claude Code's `claude`, or OpenAI's `codex`), or a hosted service asked with the user's own key ([`hosted`]). Either runs with no
//! tools, on a user action only, and is given its input on stdin or in the request; it
//! returns JSON that a pure parser per task reads, and the app does every write after the user
//! accepts. Rules: `rulebook/network-and-privacy.md` ("AI assistance through provider programs").

pub mod accounts;
pub mod claude;
pub mod codex;
pub mod context;
#[cfg(test)]
pub(crate) mod fake;
pub mod hosted;
pub mod locate;
pub mod manual;
pub mod program;
pub mod secrets;
pub mod tasks;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Who a profile asks: a program on this computer, or a hosted service ([`hosted::service`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    /// Claude Code's `claude`.
    #[default]
    Claude,
    /// OpenAI's `codex` (D12).
    Codex,
    /// Anthropic's own API, asked over HTTPS with the user's key (D11).
    Anthropic,
}

impl ProviderKind {
    /// The name shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            ProviderKind::Claude => "Claude",
            ProviderKind::Codex => "Codex",
            ProviderKind::Anthropic => "Anthropic API",
        }
    }
    /// The program's own name, as its maker writes it.
    pub fn program(self) -> &'static str {
        match self {
            ProviderKind::Claude => "Claude Code",
            other => other.label(),
        }
    }
    /// What signs it in, run by the user in a terminal.
    pub fn sign_in_command(self) -> &'static str {
        match self {
            ProviderKind::Codex => "codex login",
            _ => "claude auth login",
        }
    }
    /// Stable: the folder name under `ai-accounts/`, and a hosted service's profile and key.
    pub fn id(self) -> &'static str {
        match self {
            ProviderKind::Claude => "claude",
            ProviderKind::Codex => "codex",
            ProviderKind::Anthropic => "anthropic",
        }
    }
}

/// Which folder the provider runs in (D4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkdirPolicy {
    /// The app's own empty folder, with Claude's customisations off (`--safe-mode`): the default.
    #[default]
    AppFolder,
    /// The repository folder, so its `CLAUDE.md` is read. Opt-in: the repository's own Claude
    /// hooks and tools may run then.
    Repository,
}

/// A named choice of provider, account, model and folder (`[[ai.profiles]]` in settings).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// Stable key ("default", "work").
    pub id: String,
    /// Shown.
    pub name: String,
    pub provider: ProviderKind,
    /// The account's config folder (`CLAUDE_CONFIG_DIR`); `None` is the user's own.
    pub account_dir: Option<PathBuf>,
    /// `None` is the provider's default model.
    pub model: Option<String>,
    pub effort: Option<String>,
    pub workdir: WorkdirPolicy,
    /// Per-call cap in US dollars, passed and shown only for API-key sign-ins (D6).
    pub max_cost_usd: Option<f64>,
    pub timeout_secs: u32,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: "default".into(),
            name: "Claude".into(),
            provider: ProviderKind::Claude,
            account_dir: None,
            model: None,
            effort: None,
            workdir: WorkdirPolicy::AppFolder,
            max_cost_usd: Some(0.5),
            timeout_secs: 120,
        }
    }
}

impl Profile {
    /// Codex with the user's own sign-in.
    pub fn codex() -> Self {
        Self::of(ProviderKind::Codex)
    }

    /// The one profile a provider other than Claude's program has.
    fn of(kind: ProviderKind) -> Self {
        Self {
            id: kind.id().into(),
            name: kind.label().into(),
            provider: kind,
            timeout_secs: 180,
            ..Self::default()
        }
    }
}

/// The AI section of the settings (`[ai]`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    /// The global switch (D1: on; features still show only when a signed-in provider is found).
    pub enabled: bool,
    /// The one-time notice of what is sent was shown (D1).
    pub notice_seen: bool,
    /// The other providers whose own notice was shown: seeing one provider's says nothing about
    /// where another sends things, or that it charges.
    pub services_seen: Vec<ProviderKind>,
    /// Named profiles; empty means one built-in profile, Claude with the user's own sign-in.
    pub profiles: Vec<Profile>,
    /// The profile used where a repository has no choice of its own.
    pub default_profile: Option<String>,
    /// Path to `claude`; `None` looks on `PATH`.
    pub claude_path: Option<PathBuf>,
    /// Path to `codex`; `None` looks on `PATH`.
    pub codex_path: Option<PathBuf>,
    /// Commit messages in Conventional Commits style (`feat: ...`).
    pub conventional_commits: bool,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            notice_seen: false,
            services_seen: Vec::new(),
            profiles: Vec::new(),
            default_profile: None,
            claude_path: None,
            codex_path: None,
            conventional_commits: false,
        }
    }
}

/// One repository's AI choice (`ai` in its `[repos."<path>"]` table).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RepoAi {
    /// AI is off for this repository.
    pub off: bool,
    /// A profile id other than the default.
    pub profile: Option<String>,
    /// The preview was shown once for this repository.
    pub preview_seen: bool,
    /// Overrides [`AiSettings::conventional_commits`] here.
    pub conventional_commits: Option<bool>,
}

/// Why AI is off for a repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffReason {
    /// The global switch is off.
    Disabled,
    /// Turned off for this repository.
    RepoOff,
}

/// The profile a repository uses, or why none ([`profile_for`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Resolved {
    Off(OffReason),
    Use {
        profile: Profile,
        /// The repository named a profile that no longer exists, so the default is used.
        missing: Option<String>,
    },
}

impl AiSettings {
    /// The profiles, the built-in one when none is saved.
    pub fn all_profiles(&self) -> Vec<Profile> {
        if self.profiles.is_empty() {
            vec![Profile::default()]
        } else {
            self.profiles.clone()
        }
    }

    /// Whether the one-time notice for `kind` was shown.
    pub fn seen(&self, kind: ProviderKind) -> bool {
        match kind {
            ProviderKind::Claude => self.notice_seen,
            service => self.services_seen.contains(&service),
        }
    }

    pub fn mark_seen(&mut self, kind: ProviderKind) {
        match kind {
            ProviderKind::Claude => self.notice_seen = true,
            service if self.seen(service) => {}
            service => self.services_seen.push(service),
        }
    }

    /// Adds `kind` as a profile (once) and makes it the one used by default.
    pub fn use_provider(&mut self, kind: ProviderKind) {
        let id = kind.id();
        if self.profiles.is_empty() {
            self.profiles.push(Profile::default());
        }
        if !self.profiles.iter().any(|p| p.id == id) {
            self.profiles.push(Profile::of(kind));
        }
        self.default_profile = Some(id.into());
    }

    /// Adds `service`, with its model, and makes it the one used by default.
    pub fn add_service(&mut self, service: &hosted::Service, model: Option<&str>) {
        self.use_provider(service.kind);
        let id = service.kind.id();
        if let (Some(m), Some(p)) = (model, self.profiles.iter_mut().find(|p| p.id == id)) {
            p.model = Some(m.into());
        }
    }

    /// Removes `service`; what used it goes back to the first profile.
    pub fn remove_service(&mut self, service: &hosted::Service) {
        self.profiles.retain(|p| p.provider != service.kind);
        if self.default_profile.as_deref() == Some(service.kind.id()) {
            self.default_profile = None;
        }
    }

    /// The default profile: the named one if it exists, else the first.
    pub fn default_choice(&self) -> Profile {
        let all = self.all_profiles();
        self.default_profile
            .as_ref()
            .and_then(|id| all.iter().find(|p| &p.id == id).cloned())
            .unwrap_or_else(|| all[0].clone())
    }
}

/// Which profile `repo` uses, from the global switch, the repository's choice and the default.
/// Every entry point (app and command line) calls this.
pub fn profile_for(settings: &AiSettings, repo: &RepoAi) -> Resolved {
    if !settings.enabled {
        return Resolved::Off(OffReason::Disabled);
    }
    if repo.off {
        return Resolved::Off(OffReason::RepoOff);
    }
    if let Some(id) = &repo.profile {
        if let Some(p) = settings.all_profiles().into_iter().find(|p| &p.id == id) {
            return Resolved::Use {
                profile: p,
                missing: None,
            };
        }
        return Resolved::Use {
            profile: settings.default_choice(),
            missing: Some(id.clone()),
        };
    }
    Resolved::Use {
        profile: settings.default_choice(),
        missing: None,
    }
}

/// [`profile_for`], given which programs are on this computer. Someone who has only Codex need not
/// choose it: it answers while nothing was ever chosen, Claude Code is missing and was never asked
/// from here. What was going to one company never starts going to another by itself.
pub fn profile_found(settings: &AiSettings, repo: &RepoAi, found: Found) -> Resolved {
    let resolved = profile_for(settings, repo);
    let untouched = settings.profiles.is_empty()
        && settings.default_profile.is_none()
        && settings.claude_path.is_none()
        && !settings.notice_seen
        && repo.profile.is_none();
    match resolved {
        Resolved::Use { .. } if untouched && !found.claude && found.codex => Resolved::Use {
            profile: Profile::codex(),
            missing: None,
        },
        other => other,
    }
}

/// The AI programs on this computer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub claude: bool,
    pub codex: bool,
}

impl Found {
    /// Looks for both (settings, then `PATH`).
    pub fn look(settings: &AiSettings) -> Self {
        Self {
            claude: locate::claude(settings.claude_path.as_deref()).is_some(),
            codex: locate::codex(settings.codex_path.as_deref()).is_some(),
        }
    }

    pub fn has(self, kind: ProviderKind) -> bool {
        match kind {
            ProviderKind::Claude => self.claude,
            ProviderKind::Codex => self.codex,
            // Set up by the user, so there; a missing key is said when it is asked.
            ProviderKind::Anthropic => true,
        }
    }
}

/// Whether Conventional Commits style applies in `repo`.
pub fn conventional(settings: &AiSettings, repo: &RepoAi) -> bool {
    repo.conventional_commits
        .unwrap_or(settings.conventional_commits)
}

/// The app's own empty working folder for provider calls (D4), under the data folder.
pub fn work_dir(data: &Path) -> PathBuf {
    data.join("ai").join("work")
}

/// The provider a profile resolved to.
#[derive(Clone)]
pub enum Backend {
    Program(claude::ClaudeCli),
    Codex(codex::CodexCli),
    Hosted(hosted::Hosted),
}

impl Backend {
    pub fn profile(&self) -> &Profile {
        match self {
            Backend::Program(p) => &p.profile,
            Backend::Codex(p) => &p.profile,
            Backend::Hosted(h) => &h.profile,
        }
    }

    /// Who receives what is sent, for a hosted service.
    pub fn service(&self) -> Option<&'static hosted::Service> {
        hosted::service(self.kind())
    }
}

impl Provider for Backend {
    fn kind(&self) -> ProviderKind {
        self.profile().provider
    }

    async fn status(&self) -> Result<SignIn, AiError> {
        match self {
            Backend::Program(p) => p.status().await,
            Backend::Codex(p) => p.status().await,
            Backend::Hosted(h) => h.status().await,
        }
    }

    async fn run(
        &self,
        req: &Request,
        on_event: &mut (dyn FnMut(Event) + Send),
        cancel: &crate::git::runner::Progress,
    ) -> Result<Outcome, AiError> {
        let ran = match self {
            Backend::Program(p) => p.run(req, on_event, cancel).await,
            Backend::Codex(p) => p.run(req, on_event, cancel).await,
            Backend::Hosted(h) => h.run(req, on_event, cancel).await,
        };
        ran.map_err(|e| e.by(self.kind()))
    }
}

/// A provider ready to run for one repository, and who is signed in to it.
#[derive(Clone)]
pub struct Ready {
    pub provider: Backend,
    pub sign_in: SignIn,
    /// The repository named a profile that no longer exists, so the default is used.
    pub missing_profile: Option<String>,
}

/// Resolves the profile for `repo` (or the default with none), then finds its program and reads
/// who is signed in, or reads the hosted service's key. Every entry point (the app's buttons and the command line) starts here, so both
/// apply the same switches (D1), folder policy (D4) and cost rule (D6).
pub async fn ready(
    settings: &crate::app::settings::Settings,
    repo: Option<&Path>,
    log: &crate::git::CommandLog,
) -> Result<Ready, AiError> {
    let prefs = repo.map(|r| settings.repo(r).ai).unwrap_or_default();
    let (profile, missing_profile) =
        match profile_found(&settings.ai, &prefs, Found::look(&settings.ai)) {
            Resolved::Off(OffReason::Disabled) => {
                return Err(AiError::new(
                    ErrorKind::Off,
                    "AI assistance is turned off in Settings.",
                ));
            }
            Resolved::Off(OffReason::RepoOff) => {
                return Err(AiError::new(
                    ErrorKind::Off,
                    "AI assistance is turned off for this repository.",
                ));
            }
            Resolved::Use { profile, missing } => (profile, missing),
        };
    if let Some(service) = hosted::service(profile.provider) {
        let key = hosted::key::load(service)
            .await
            .map_err(|e| AiError::new(ErrorKind::KeyMissing, e.to_string()))?
            .ok_or_else(|| AiError::new(ErrorKind::KeyMissing, "There is no API key."))?;
        let hosted = hosted::Hosted::new(service, profile, key, log.clone());
        return Ok(Ready {
            sign_in: hosted.status().await?,
            provider: Backend::Hosted(hosted),
            missing_profile,
        });
    }
    let who = profile.provider;
    let missing =
        |kind, what: &str| AiError::new(kind, format!("{} is not {what}.", who.program())).by(who);
    let program = match who {
        ProviderKind::Codex => locate::codex(settings.ai.codex_path.as_deref()),
        _ => locate::claude(settings.ai.claude_path.as_deref()),
    }
    .ok_or_else(|| missing(ErrorKind::NotInstalled, "installed"))?;
    let data =
        crate::app::settings::data_dir().unwrap_or_else(|| std::env::temp_dir().join("git-eze"));
    if who == ProviderKind::Codex {
        let cli = codex::CodexCli {
            program,
            profile,
            app_dir: work_dir(&data),
            log: log.clone(),
        };
        let sign_in = cli.status().await.map_err(|e| e.by(who))?;
        if !sign_in.logged_in {
            return Err(missing(ErrorKind::SignedOut, "signed in"));
        }
        return Ok(Ready {
            provider: Backend::Codex(cli),
            sign_in,
            missing_profile,
        });
    }
    let mut cli = claude::ClaudeCli {
        program,
        profile,
        app_dir: work_dir(&data),
        repo_dir: repo.map(Path::to_path_buf),
        cap_cost: false,
        log: log.clone(),
    };
    let sign_in = cli.status().await?;
    if !sign_in.logged_in {
        return Err(missing(ErrorKind::SignedOut, "signed in"));
    }
    cli.cap_cost = sign_in.bills_by_key();
    Ok(Ready {
        provider: Backend::Program(cli),
        sign_in,
        missing_profile,
    })
}

/// What went wrong, in kinds the UI words map onto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    NotInstalled,
    SignedOut,
    /// A hosted service has no key, or it could not be read.
    KeyMissing,
    /// A hosted service did not take the key.
    KeyRefused,
    /// The key is for a whole organisation, not one workspace.
    KeyScope,
    RateLimited,
    Billing,
    /// The model declined, or the run ended in an error of its own.
    Refused,
    /// The answer had no structured output, or it did not match the task.
    NoStructuredOutput,
    Timeout,
    Cancelled,
    /// The program tried to use a tool, which it was told not to, and was stopped.
    UsedTool,
    /// The program's version does not know how to turn its tools off, so it was not asked.
    Unsupported,
    /// Too much to send, refused before anything ran.
    InputTooLarge,
    /// Off globally or for the repository.
    Off,
    Other,
}

/// An AI call that did not give a usable answer: its kind and a short plain detail (never file
/// content).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{detail}")]
pub struct AiError {
    pub kind: ErrorKind,
    pub detail: String,
    /// Who was asked, for the words the user sees.
    pub who: ProviderKind,
}

impl AiError {
    pub fn new(kind: ErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
            who: ProviderKind::default(),
        }
    }

    pub fn by(self, who: ProviderKind) -> Self {
        Self { who, ..self }
    }
}

/// Who is signed in to a provider, read from the program's own status (account and billing only).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SignIn {
    pub logged_in: bool,
    pub email: Option<String>,
    /// `claude.ai` (a subscription), an API key, the console, ...
    pub auth_method: Option<String>,
    /// `pro`, `max`, `team`, ... for a subscription.
    pub subscription: Option<String>,
}

impl SignIn {
    /// Billed per call by an API key or the console: then cost is shown and capped (D6).
    pub fn bills_by_key(&self) -> bool {
        let m = self
            .auth_method
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase();
        m.contains("key") || m.contains("console")
    }
}

/// One feature's call: its fixed instructions, the data, and the JSON Schema of the answer.
#[derive(Clone, Debug)]
pub struct Request {
    pub task: Task,
    /// The task's instructions and the data, as one text sent on stdin.
    pub input: String,
    pub schema: &'static str,
}

/// The features (D3: all in the first release).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Task {
    CommitMessage,
    ConflictHunks,
    ExplainError,
    PrText,
    ExplainDiff,
    RangeSummary,
    BranchName,
    StashMessage,
    RebasePlan,
    Review,
    SplitCommits,
}

/// Something the provider reported while it ran.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A piece of the answer's text, as it streams.
    Text(String),
    /// The provider is retrying after an error.
    Retrying { attempt: u32, kind: ErrorKind },
}

/// A finished call.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// The structured answer.
    pub json: serde_json::Value,
    /// The reported cost estimate (shown only for API-key sign-ins, D6).
    pub cost_usd: Option<f64>,
    pub duration_ms: u64,
}

/// An AI the app can ask: a program, or a hosted service.
pub trait Provider: Send + Sync {
    fn kind(&self) -> ProviderKind;
    /// Who is signed in (never a token).
    fn status(&self) -> impl std::future::Future<Output = Result<SignIn, AiError>>;
    /// Runs one request, awaited; `cancel` stops it.
    fn run(
        &self,
        req: &Request,
        on_event: &mut (dyn FnMut(Event) + Send),
        cancel: &crate::git::runner::Progress,
    ) -> impl std::future::Future<Output = Result<Outcome, AiError>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work() -> Profile {
        Profile {
            id: "work".into(),
            name: "Work".into(),
            ..Profile::default()
        }
    }

    #[test]
    fn codex_answers_unasked_only_where_claude_never_did() {
        let only_codex = Found {
            claude: false,
            codex: true,
        };
        let kind = |s: &AiSettings, r: &RepoAi, f| match profile_found(s, r, f) {
            Resolved::Use { profile, .. } => Some(profile.provider),
            Resolved::Off(_) => None,
        };
        let (s, r) = (AiSettings::default(), RepoAi::default());
        assert_eq!(kind(&s, &r, only_codex), Some(ProviderKind::Codex));
        let both = Found {
            claude: true,
            codex: true,
        };
        assert_eq!(kind(&s, &r, both), Some(ProviderKind::Claude));
        assert_eq!(
            kind(&s, &r, Found::default()),
            Some(ProviderKind::Claude),
            "neither: the one that is named as missing"
        );
        // Claude Code was used from here and has gone: nobody else is asked instead.
        let used = AiSettings {
            notice_seen: true,
            ..AiSettings::default()
        };
        assert_eq!(kind(&used, &r, only_codex), Some(ProviderKind::Claude));
        let mut chosen = AiSettings::default();
        chosen.use_provider(ProviderKind::Codex);
        assert_eq!(kind(&chosen, &r, both), Some(ProviderKind::Codex));
        assert_eq!(chosen.profiles.len(), 2, "Claude stays to go back to");
        let off = RepoAi {
            off: true,
            ..RepoAi::default()
        };
        assert_eq!(kind(&s, &off, only_codex), None);
    }

    #[test]
    fn profile_resolution() {
        let mut s = AiSettings::default();
        let r = RepoAi::default();
        // No profiles saved: the built-in one.
        assert_eq!(
            profile_for(&s, &r),
            Resolved::Use {
                profile: Profile::default(),
                missing: None
            }
        );
        s.profiles = vec![Profile::default(), work()];
        s.default_profile = Some("work".into());
        assert!(
            matches!(profile_for(&s, &r), Resolved::Use { profile, .. } if profile.id == "work")
        );
        let pick = RepoAi {
            profile: Some("default".into()),
            ..RepoAi::default()
        };
        assert!(
            matches!(profile_for(&s, &pick), Resolved::Use { profile, .. } if profile.id == "default")
        );
        let gone = RepoAi {
            profile: Some("old".into()),
            ..RepoAi::default()
        };
        assert!(
            matches!(profile_for(&s, &gone), Resolved::Use { profile, missing: Some(m) } if profile.id == "work" && m == "old")
        );
        let off = RepoAi {
            off: true,
            ..RepoAi::default()
        };
        assert_eq!(profile_for(&s, &off), Resolved::Off(OffReason::RepoOff));
        s.enabled = false;
        assert_eq!(profile_for(&s, &r), Resolved::Off(OffReason::Disabled));
    }

    #[test]
    fn conventional_follows_the_repository_first() {
        let s = AiSettings {
            conventional_commits: true,
            ..AiSettings::default()
        };
        assert!(conventional(&s, &RepoAi::default()));
        let r = RepoAi {
            conventional_commits: Some(false),
            ..RepoAi::default()
        };
        assert!(!conventional(&s, &r));
    }

    #[test]
    fn billing_kind() {
        let mut s = SignIn {
            logged_in: true,
            auth_method: Some("claude.ai".into()),
            ..SignIn::default()
        };
        assert!(!s.bills_by_key());
        s.auth_method = Some("api_key".into());
        assert!(s.bills_by_key());
        s.auth_method = Some("console".into());
        assert!(s.bills_by_key());
    }

    #[test]
    fn an_old_settings_file_loads_with_ai_on_and_round_trips() {
        let old: crate::app::settings::Settings = toml::from_str(
            "theme = \"light\"\n[repos.\"/r\"]\npinned_branch = \"refs/heads/main\"\n",
        )
        .unwrap();
        assert!(old.ai.enabled);
        assert_eq!(old.repos["/r"].ai, RepoAi::default());
        let mut s = old.clone();
        s.ai.profiles = vec![Profile {
            id: "work".into(),
            account_dir: Some("/d/ai-accounts/claude/2".into()),
            ..Profile::default()
        }];
        s.update_repo(std::path::Path::new("/r"), |p| p.ai.off = true);
        let back: crate::app::settings::Settings =
            toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }
}
