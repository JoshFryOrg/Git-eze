//! AI through a hosted service the app calls itself, for people without an AI program
//! (`decisions/ai-assist.md`, D11). Set up in Settings with the user's own key, on a user action
//! only, through the same filter, limits and preview as the program. The key goes into one
//! header, to the service's one address, and nowhere else: no redirect is followed, and errors
//! and the command log hold neither the key nor what was sent.
//!
//! Another service is one more [`Service`] and a module like [`anthropic`] for its format.

pub mod anthropic;
pub mod key;

use std::io::BufRead as _;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::ai::{
    AiError, ErrorKind, Event, Outcome, Profile, Provider, ProviderKind, Request, SignIn,
};
use crate::git::runner::{CommandLog, LogEntry, Progress};
use crate::secret::Secret;

/// A hosted service: who it is, where it answers, where its keys are made, what it offers.
pub struct Service {
    pub kind: ProviderKind,
    /// Who receives what is sent, and who charges for it.
    pub company: &'static str,
    pub base: &'static str,
    pub key_page: &'static str,
    /// The first is the default.
    pub models: &'static [Model],
}

/// A model and its price in dollars per million tokens.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub input: f64,
    pub output: f64,
    /// The service can answer with another model when this one declines.
    pub stand_in: bool,
}

/// The service a kind of provider is; `None` for a program on this computer.
pub fn service(kind: ProviderKind) -> Option<&'static Service> {
    match kind {
        ProviderKind::Claude | ProviderKind::Codex => None,
        ProviderKind::Anthropic => Some(&anthropic::SERVICE),
    }
}

/// What a request says it is; nothing about the user or their computer.
const AGENT: &str = "git-eze";
const DEFAULT_EFFORT: &str = "medium";
const RETRIES: u32 = 2;
/// A longer wait than this is the user's to choose.
const LONGEST_WAIT: Duration = Duration::from_secs(20);
/// Thinking and answer together. Every task's answer is far shorter.
const MAX_OUTPUT: u64 = 32_000;
/// Less than this leaves no room to think and answer.
const MIN_OUTPUT: u64 = 2_000;
/// Several times the longest answer, with its events.
const MAX_ANSWER: u64 = 16 * 1024 * 1024;
const MAX_ERROR: u64 = 64 * 1024;

/// One profile's hosted service, ready to ask.
#[derive(Clone)]
pub struct Hosted {
    pub profile: Profile,
    pub log: CommandLog,
    key: Secret,
    base: String,
    https_only: bool,
    /// The first wait before asking again; it doubles.
    pause: Duration,
}

impl Hosted {
    pub fn new(service: &Service, profile: Profile, key: Secret, log: CommandLog) -> Self {
        Self {
            profile,
            log,
            key,
            base: address(service),
            https_only: !cfg!(test),
            pause: Duration::from_millis(if cfg!(test) { 1 } else { 1000 }),
        }
    }

    pub fn model(&self) -> &str {
        let own = self.profile.model.as_deref();
        own.unwrap_or(anthropic::SERVICE.models[0].id)
    }

    /// Asks the service whether it takes the key. Free: it only lists models.
    pub async fn check_key(&self) -> Result<(), AiError> {
        let me = self.clone();
        crate::offload::unblock(move || {
            let agent = me.agent(Duration::from_secs(30));
            let ask = me.headers(agent.get(format!("{}/v1/models?limit=1", me.base)))?;
            let answer = ask.call().map_err(|e| no_connection(&e))?;
            match answer.status().as_u16() {
                200 => Ok(()),
                // The one thing that can be wrong with this fixed question: a key for a whole
                // organisation, which would have to name a workspace every time.
                400 => Err(AiError::new(
                    ErrorKind::KeyScope,
                    "The key covers a whole organisation. Make one for a single workspace.",
                )),
                s => Err(refused(s, answer)),
            }
        })
        .await
    }

    fn agent(&self, limit: Duration) -> ureq::Agent {
        // The system's proxy, except for the tests' own server on this computer.
        let proxy = ureq::Proxy::try_from_env().filter(|_| self.https_only);
        ureq::Agent::config_builder()
            .proxy(proxy)
            .https_only(self.https_only)
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(AGENT)
            .timeout_connect(Some(limit.min(Duration::from_secs(20))))
            .timeout_global(Some(limit))
            .build()
            .into()
    }

    fn headers<B>(&self, r: ureq::RequestBuilder<B>) -> Result<ureq::RequestBuilder<B>, AiError> {
        let mut key = ureq::http::HeaderValue::from_str(self.key.expose()).map_err(|_| {
            AiError::new(ErrorKind::KeyRefused, "That is not the text of an API key.")
        })?;
        key.set_sensitive(true);
        Ok(r.header("x-api-key", key)
            .header("anthropic-version", anthropic::VERSION))
    }

    /// The most the answer may run to within the profile's limit on cost.
    fn output_limit(&self, req: &Request) -> Result<u64, AiError> {
        // Code runs to about three bytes a token; the instructions and schema add little.
        let input = (req.input.len() + req.schema.len()) as u64 / 3 + 500;
        let price = anthropic::price(self.model(), input);
        let (Some(cap), Some((i, o))) = (self.profile.max_cost_usd, price) else {
            return Ok(MAX_OUTPUT);
        };
        let left = (cap - input as f64 * i / 1e6) / o * 1e6;
        if left < MIN_OUTPUT as f64 {
            return Err(AiError::new(
                ErrorKind::InputTooLarge,
                format!(
                    "Sending this much would cost more than your limit of ${cap:.2} a request."
                ),
            ));
        }
        Ok((left as u64).min(MAX_OUTPUT))
    }

    /// The whole call, on a blocking thread: asked again when the service is busy, until
    /// `limit` has passed.
    fn ask(&self, req: &Request, limit: Duration, tell: &Tell) -> Result<Outcome, AiError> {
        let started = Instant::now();
        let most = self.output_limit(req)?;
        let effort = self.profile.effort.as_deref().unwrap_or(DEFAULT_EFFORT);
        let body = anthropic::body(req, self.model(), effort, most).to_string();
        let mut attempt = 0;
        loop {
            let left = limit.saturating_sub(started.elapsed());
            if left.is_zero() {
                return Err(too_long());
            }
            let failed = match self.once(req, &body, left, tell) {
                Ok((json, cost_usd)) => {
                    return Ok(Outcome {
                        json,
                        cost_usd,
                        duration_ms: started.elapsed().as_millis() as u64,
                    });
                }
                Err(f) => f,
            };
            let doubled = self.pause * 2u32.pow(attempt);
            match failed.again.map(|named| named.unwrap_or(doubled)) {
                Some(wait) if attempt < RETRIES && wait <= LONGEST_WAIT => {
                    attempt += 1;
                    let kind = failed.error.kind;
                    tell.event(Event::Retrying { attempt, kind });
                    tell.sleep(wait)?;
                }
                _ => return Err(failed.error),
            }
        }
    }

    fn once(
        &self,
        req: &Request,
        body: &str,
        left: Duration,
        tell: &Tell,
    ) -> Result<(Value, Option<f64>), Failed> {
        let agent = self.agent(left);
        let mut post = self
            .headers(agent.post(format!("{}/v1/messages", self.base)))?
            .header("content-type", "application/json");
        if anthropic::stands_in(self.model()) {
            post = post.header("anthropic-beta", anthropic::FALLBACK_BETA);
        }
        let sent = post.send(body);
        tell.stopped()?;
        let mut answer = sent.map_err(|e| no_connection(&e))?;
        let status = answer.status().as_u16();
        if status != 200 {
            let header = |n: &str| answer.headers().get(n)?.to_str().ok().map(str::to_string);
            let says = header("x-should-retry");
            let wait = header("retry-after")
                .and_then(|s| s.parse().ok())
                .map(Duration::from_secs);
            let error = refused(status, answer);
            let again = anthropic::may_retry(status, says.as_deref(), &error.kind);
            return Err(Failed {
                error,
                again: again.then_some(wait),
            });
        }
        let stream = answer.body_mut().with_config().limit(MAX_ANSWER).reader();
        let mut reader = anthropic::Reader::default();
        for line in std::io::BufReader::new(stream).lines() {
            tell.stopped()?;
            let line = line.map_err(broken_off)?;
            if let Some(words) = reader.line(&line, req.task)? {
                tell.event(Event::Text(words));
            }
            if reader.done() {
                break;
            }
        }
        tell.stopped()?;
        Ok((reader.answer()?, reader.cost()))
    }
}

#[cfg(not(test))]
fn address(service: &Service) -> String {
    service.base.into()
}

#[cfg(test)]
thread_local! {
    /// The test's own server; an address nobody answers until [`use_server`].
    static SERVER: std::cell::RefCell<String> =
        std::cell::RefCell::new("http://127.0.0.1:1".into());
}

#[cfg(test)]
fn address(_: &Service) -> String {
    SERVER.with_borrow(Clone::clone)
}

/// This test's requests go to `url`; none ever reaches the real service.
#[cfg(test)]
pub(crate) fn use_server(url: &str) {
    SERVER.set(url.into());
}

/// A failed attempt, and whether to ask again: after the wait the service named, if it did.
struct Failed {
    error: AiError,
    again: Option<Option<Duration>>,
}

impl From<AiError> for Failed {
    fn from(error: AiError) -> Self {
        Self { error, again: None }
    }
}

/// The blocking side's line to the one who waits.
struct Tell {
    events: smol::channel::Sender<Event>,
    cancel: Progress,
}

impl Tell {
    fn event(&self, e: Event) {
        // Nobody listens any more after a cancel.
        let _ = self.events.try_send(e);
    }

    fn stopped(&self) -> Result<(), AiError> {
        if self.cancel.is_cancelled() {
            return Err(cancelled());
        }
        Ok(())
    }

    fn sleep(&self, time: Duration) -> Result<(), AiError> {
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.stopped()?;
            std::thread::sleep(Duration::from_millis(50).min(time));
        }
        self.stopped()
    }
}

fn cancelled() -> AiError {
    AiError::new(ErrorKind::Cancelled, "Cancelled.")
}

fn too_long() -> AiError {
    AiError::new(ErrorKind::Timeout, "Claude took too long and was stopped.")
}

fn cut_off() -> AiError {
    AiError::new(
        ErrorKind::Other,
        "The answer stopped before it was complete. Check your connection and try again.",
    )
}

fn refused(status: u16, mut answer: ureq::http::Response<ureq::Body>) -> AiError {
    let body = answer
        .body_mut()
        .with_config()
        .limit(MAX_ERROR)
        .read_to_vec()
        .unwrap_or_default();
    let body = serde_json::from_slice(&body).unwrap_or_default();
    anthropic::failure(Some(status), &body)
}

/// A connection that failed before an answer came. The library's own words are left out: they
/// can name addresses and proxies.
fn no_connection(e: &ureq::Error) -> AiError {
    match e {
        ureq::Error::Timeout(ureq::Timeout::Global) => too_long(),
        _ => AiError::new(
            ErrorKind::Other,
            "Anthropic could not be reached. Check your connection.",
        ),
    }
}

/// An answer that stopped part way. The library says when the time limit was why; the clock can't
/// be asked, as the system may end a wait a few milliseconds early.
fn broken_off(e: std::io::Error) -> AiError {
    match ureq::Error::from(e) {
        ureq::Error::Timeout(_) => too_long(),
        _ => cut_off(),
    }
}

/// What the waiting side hears next.
enum Next {
    Done(Result<Outcome, AiError>),
    Event(Event),
    Look,
}

impl Provider for Hosted {
    fn kind(&self) -> ProviderKind {
        self.profile.provider
    }

    /// Nothing is asked: the key is there, and a request shows whether it is still good.
    async fn status(&self) -> Result<SignIn, AiError> {
        Ok(SignIn {
            logged_in: true,
            auth_method: Some("api_key".into()),
            ..SignIn::default()
        })
    }

    async fn run(
        &self,
        req: &Request,
        on_event: &mut (dyn FnMut(Event) + Send),
        cancel: &Progress,
    ) -> Result<Outcome, AiError> {
        if req.input.len() > crate::ai::program::MAX_INPUT {
            return Err(AiError::new(
                ErrorKind::InputTooLarge,
                "Too much to send in one request.",
            ));
        }
        let started = Instant::now();
        let (events, arriving) = smol::channel::unbounded();
        let tell = Tell {
            events,
            cancel: cancel.clone(),
        };
        let (me, sent) = (self.clone(), req.clone());
        let limit = Duration::from_secs(u64::from(self.profile.timeout_secs.max(1)));
        let work = crate::offload::unblock(move || me.ask(&sent, limit, &tell));
        let mut work = std::pin::pin!(work);
        let result = loop {
            let done = async { Next::Done(work.as_mut().await) };
            let event = async {
                match arriving.recv().await {
                    Ok(e) => Next::Event(e),
                    Err(_) => std::future::pending().await,
                }
            };
            let look = async {
                smol::Timer::after(Duration::from_millis(50)).await;
                Next::Look
            };
            match smol::future::or(done, smol::future::or(event, look)).await {
                Next::Done(r) => break r,
                Next::Event(e) => on_event(e),
                // Answered at once; the thread hangs up at the next thing it hears.
                Next::Look if cancel.is_cancelled() => break Err(cancelled()),
                Next::Look => {}
            }
        };
        while let Ok(e) = arriving.try_recv() {
            on_event(e);
        }
        let failed = result.as_ref().err();
        self.log.push(LogEntry {
            display: format!(
                "Anthropic POST {}/v1/messages [{} bytes]",
                self.base,
                req.input.len()
            ),
            exit_code: Some(i32::from(failed.is_some())),
            stderr: failed.map(|e| e.detail.clone()).unwrap_or_default(),
            duration: started.elapsed(),
            background: false,
            dry_run: false,
            at: crate::git::runner::unix_now(),
        });
        result
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
