//! OpenAI's `codex` (D12): `codex exec` with everything it can do on its own turned off, through
//! `Runner`. It is an agent with no single "no tools" switch, so there are two locks: the switches
//! in [`args`], and the run is stopped the moment it reports using a tool.

pub mod args;
pub mod model;

use std::path::{Path, PathBuf};

use crate::ai::{
    AiError, ErrorKind, Event, Outcome, Profile, Provider, ProviderKind, Request, SignIn, program,
};
use crate::git::GitError;
use crate::git::runner::{CommandLog, Mode, Progress, Runner};

/// One profile's `codex`, ready to run.
#[derive(Clone)]
pub struct CodexCli {
    pub program: PathBuf,
    pub profile: Profile,
    /// The app's empty folder. Codex never runs in a repository.
    pub app_dir: PathBuf,
    pub log: CommandLog,
}

impl CodexCli {
    fn runner(&self) -> Runner {
        let _ = std::fs::create_dir_all(&self.app_dir);
        let mut r = Runner::new(&self.program, &self.app_dir, self.log.clone());
        r.env = args::env(self.profile.account_dir.as_deref());
        // OpenAI names part of a key it refuses.
        r.private_errors = true;
        r
    }

    /// `codex --version`.
    pub async fn version(&self) -> Result<String, AiError> {
        program::version(&self.runner(), ProviderKind::Codex).await
    }

    /// Writes the schema and the instructions, which Codex takes as files, beside the working
    /// folder. They hold nothing of the user's.
    fn files(&self, req: &Request) -> std::io::Result<(PathBuf, PathBuf)> {
        let dir = self.app_dir.with_file_name("codex");
        std::fs::create_dir_all(&dir)?;
        let task = serde_json::to_value(req.task).unwrap_or_default();
        let name = format!("{}.json", task.as_str().unwrap_or("task"));
        let schema = dir.join(name);
        keep(&schema, &model::schema(req.schema).to_string())?;
        let instructions = dir.join("instructions.md");
        keep(&instructions, args::INSTRUCTIONS)?;
        Ok((schema, instructions))
    }
}

/// Writes `text` unless it is there already: another call may be reading it.
fn keep(path: &Path, text: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|t| t == text) {
        return Ok(());
    }
    std::fs::write(path, text)
}

impl Provider for CodexCli {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Codex
    }

    async fn status(&self) -> Result<SignIn, AiError> {
        let ran = self
            .runner()
            .run_unquoted_async(args::status(), Mode::Background)
            .await;
        let logged_in = match ran {
            Ok(_) => true,
            Err(GitError::Failed { code: Some(1), .. }) => false,
            Err(e) => return Err(program::spawn_error(e, ProviderKind::Codex)),
        };
        Ok(SignIn {
            logged_in,
            ..SignIn::default()
        })
    }

    async fn run(
        &self,
        req: &Request,
        _: &mut (dyn FnMut(Event) + Send),
        cancel: &Progress,
    ) -> Result<Outcome, AiError> {
        let (schema, instructions) = self
            .files(req)
            .map_err(|e| AiError::new(ErrorKind::Other, e.to_string()))?;
        let argv = args::call(&args::CallOptions {
            schema: &schema,
            instructions: &instructions,
            model: self.profile.model.as_deref(),
            effort: self.profile.effort.as_deref(),
        });
        let started = std::time::Instant::now();
        let (mut said, mut tool) = (None, None);
        let mut failed = None;
        let mut on_line = |line: &str| match model::parse_line(line) {
            Some(model::Line::Answer(t)) => said = Some(t),
            Some(model::Line::Tool(t)) => {
                tool.get_or_insert(t);
                cancel.cancel();
            }
            Some(model::Line::Failed(e)) => failed = Some(e),
            None => {}
        };
        let call = program::Call {
            runner: &self.runner(),
            args: argv,
            input: &req.input,
            timeout_secs: self.profile.timeout_secs,
            who: ProviderKind::Codex,
        };
        let ran = call.run(&mut on_line, cancel).await;
        // Before anything else, whatever it answered: it did what it was told it could not.
        if let Some(t) = tool {
            return Err(AiError::new(
                ErrorKind::UsedTool,
                format!("Codex tried to use a tool ({t}) and was stopped."),
            ));
        }
        let ran = ran?;
        if let Some(e) = failed {
            return Err(e);
        }
        match ran {
            Err(GitError::Failed { stderr, .. }) if unknown_switch(&stderr) => Err(AiError::new(
                ErrorKind::Unsupported,
                "Git-eze can't turn off this Codex version's tools, so nothing was sent.",
            )),
            Err(e) => {
                let e = program::stopped(e, ProviderKind::Codex);
                Err(AiError {
                    detail: model::without_keys(&e.detail),
                    ..e
                })
            }
            Ok(_) => match said.as_deref().and_then(model::answer) {
                Some(json) => Ok(Outcome {
                    json,
                    cost_usd: None,
                    duration_ms: started.elapsed().as_millis() as u64,
                }),
                None => Err(AiError::new(
                    ErrorKind::NoStructuredOutput,
                    "Codex did not return a usable answer.",
                )),
            },
        }
    }
}

/// Codex's words when a switch of ours is not one of its own: too old, or since renamed. It says
/// so before it asks anything.
fn unknown_switch(stderr: &str) -> bool {
    [
        "Unknown feature flag",
        "unknown configuration field",
        "unexpected argument",
    ]
    .iter()
    .any(|w| stderr.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::Task;
    use crate::ai::fake::FakeClaude;
    use crate::ai::tasks::commit_message;

    fn cli(fake: &FakeClaude, dir: &Path) -> CodexCli {
        CodexCli {
            program: fake.program.clone(),
            profile: Profile::codex(),
            app_dir: dir.join("work"),
            log: CommandLog::default(),
        }
    }

    fn ask(c: &CodexCli) -> Result<Outcome, AiError> {
        let req = Request {
            task: Task::CommitMessage,
            input: "the diff".into(),
            schema: commit_message::SCHEMA,
        };
        smol::block_on(c.run(&req, &mut |_| {}, &Progress::default()))
    }

    #[test]
    fn a_call_sends_its_input_on_stdin_and_reads_the_answer() {
        let (f, t) = (FakeClaude::new(), tempfile::tempdir().unwrap());
        f.reply(include_str!("fixtures/ok.jsonl"));
        let c = cli(&f, t.path());
        let out = ask(&c).unwrap();
        assert_eq!(out.json["subject"], "Add search");
        assert!(f.stdin().contains("the diff"));
        assert!(!f.args().contains("the diff"));
        let schema = std::fs::read_to_string(t.path().join("codex/commit-message.json")).unwrap();
        assert!(schema.contains("subject"));
        let sent: Vec<_> = std::fs::read_dir(t.path().join("work")).unwrap().collect();
        assert!(sent.is_empty(), "it runs in an empty folder");
    }

    #[test]
    fn a_run_that_uses_a_tool_is_not_believed() {
        let (f, t) = (FakeClaude::new(), tempfile::tempdir().unwrap());
        f.reply(include_str!("fixtures/tool.jsonl"));
        let e = ask(&cli(&f, t.path())).unwrap_err();
        assert_eq!(e.kind, ErrorKind::UsedTool);
        assert!(e.detail.contains("tool"), "{}", e.detail);
    }

    #[test]
    fn a_failure_keeps_its_kind_whatever_the_exit() {
        let (f, t) = (FakeClaude::new(), tempfile::tempdir().unwrap());
        f.reply(include_str!("fixtures/error-429.jsonl"));
        f.exit_code(1);
        let e = ask(&cli(&f, t.path())).unwrap_err();
        assert_eq!(e.kind, ErrorKind::RateLimited);
    }

    #[test]
    fn a_refused_key_is_neither_logged_nor_shown() {
        let (f, t) = (FakeClaude::new(), tempfile::tempdir().unwrap());
        let said = "Incorrect API key provided: sk-fakef***e1234.";
        f.call_error(said);
        f.exit_code(1);
        let c = cli(&f, t.path());
        let e = ask(&c).unwrap_err();
        assert!(e.detail.contains("Incorrect API key"), "{}", e.detail);
        let event = format!(r#"{{"type":"turn.failed","error":{{"message":"{said}"}}}}"#);
        f.reply(&event);
        let e2 = ask(&c).unwrap_err();
        let all = format!("{e:?} {e2:?} {:?}", c.log.snapshot());
        assert!(!all.contains("sk-fake"), "{all}");
    }

    #[test]
    fn a_version_whose_tools_cannot_be_turned_off_is_said_plainly() {
        assert!(unknown_switch("Error: Unknown feature flag: shell_tool"));
        assert!(unknown_switch(
            "error: unexpected argument '--no-subagents' found"
        ));
        assert!(!unknown_switch("thread panicked"));
    }

    #[test]
    fn signed_in_by_exit_code_only_and_its_words_are_never_logged() {
        let (f, t) = (FakeClaude::new(), tempfile::tempdir().unwrap());
        let c = cli(&f, t.path());
        // As `codex login status` prints it for an API key.
        f.status_error("API key configured - sk-fakef***e1234");
        f.status("", 0);
        assert!(smol::block_on(c.status()).unwrap().logged_in);
        f.status("", 1);
        assert!(!smol::block_on(c.status()).unwrap().logged_in);
        f.status("", 3);
        let e = smol::block_on(c.status()).unwrap_err();
        let log = c.log.snapshot();
        assert_eq!(log.len(), 3, "each call is logged");
        assert!(!format!("{log:?} {e:?}").contains("sk-fake"));
    }
}
