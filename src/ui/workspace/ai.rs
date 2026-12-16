//! AI assistance in the window (plan `ai-assist`): the commit box's "Write with AI". Simple by
//! default: the button shows only when AI is on here and Claude Code is found; the first click
//! (and any call that held something back as a secret) shows a short preview of what goes; the
//! answer fills the commit box for the user to edit. Nothing is committed by it.

use std::sync::{Arc, Mutex};

use gpui_kit::component::button::ButtonVariant;

use super::*;
use crate::ai::context::{Prepared, SkipReason};
use crate::ai::tasks::commit_message;
use crate::ai::{self, AiError, ErrorKind, Provider};

/// A parsed message and its reported cost.
type Answer = (commit_message::Message, Option<f64>);

/// The preview's text: the one-time notice when `first`, the files sent and those held back.
pub(super) fn preview_text(p: &Prepared, first: bool) -> String {
    let mut out = String::new();
    if first {
        out.push_str(s::AI_NOTICE);
        out.push_str("\n\n");
    }
    let sent: Vec<String> = p
        .files
        .iter()
        .map(|f| {
            if f.summarised {
                format!("{} ({})", f.path, s::AI_SUMMARY_ONLY)
            } else {
                f.path.clone()
            }
        })
        .collect();
    out.push_str(&format!("{}: {}", s::AI_WILL_SEND, sent.join(", ")));
    if !p.skipped.is_empty() {
        let held: Vec<String> = p
            .skipped
            .iter()
            .map(|k| {
                let why = match &k.reason {
                    SkipReason::Secret(_) => s::AI_REASON_SECRET,
                    SkipReason::Ignored => s::AI_REASON_IGNORED,
                    SkipReason::Binary => s::AI_REASON_BINARY,
                    SkipReason::LfsPointer => s::AI_REASON_LFS,
                    SkipReason::TooLarge => s::AI_REASON_TOO_LARGE,
                };
                format!("{} ({why})", k.path)
            })
            .collect();
        out.push_str(&format!("\n{}: {}", s::AI_HELD_BACK, held.join(", ")));
    }
    out
}

/// An AI failure in plain words.
pub(super) fn error_words(e: &AiError) -> String {
    match e.kind {
        ErrorKind::NotInstalled => s::AI_NOT_INSTALLED.into(),
        ErrorKind::SignedOut => s::AI_SIGNED_OUT.into(),
        ErrorKind::RateLimited => s::AI_RATE_LIMITED.into(),
        ErrorKind::Billing => s::AI_BILLING.into(),
        ErrorKind::NoStructuredOutput | ErrorKind::Refused => s::AI_NO_ANSWER.into(),
        ErrorKind::Timeout => s::AI_TIMEOUT.into(),
        ErrorKind::Cancelled => s::CANCELLED.into(),
        _ => e.detail.clone(),
    }
}

impl Workspace {
    /// Reads Settings' AI status line in the background: found, and who is signed in.
    pub(super) fn read_ai_status(&mut self, cx: &mut Context<Self>) {
        let settings = crate::ui::app_state::settings(cx).clone();
        let log = self.log.clone();
        cx.spawn(async move |this, cx| {
            let line = cx
                .background_spawn(async move {
                    match ai::ready(&settings, None, &log) {
                        Ok(r) => format!(
                            "{} {}",
                            s::AI_STATUS_SIGNED_IN,
                            r.sign_in.email.unwrap_or_default()
                        ),
                        Err(e) if e.kind == ErrorKind::NotInstalled => {
                            s::AI_STATUS_NOT_FOUND.into()
                        }
                        Err(e) if e.kind == ErrorKind::SignedOut => s::AI_STATUS_SIGNED_OUT.into(),
                        Err(_) => s::SETH_AI.into(),
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.ai_status = Some(line);
                cx.notify();
            });
        })
        .detach();
    }

    /// "Add account…": a new account folder, a terminal running `claude auth login` in it, and
    /// a profile for it (D5). The app never sees the sign-in.
    pub(super) fn ai_add_account(&mut self, cx: &mut Context<Self>) {
        let settings = crate::ui::app_state::settings(cx).clone();
        let Some(program) = ai::locate::claude(settings.ai.claude_path.as_deref()) else {
            self.op_error = Some(s::AI_NOT_INSTALLED.into());
            cx.notify();
            return;
        };
        let Some(data) = crate::app::settings::data_dir() else {
            return;
        };
        match ai::accounts::add(&program, &data, &self.log) {
            Ok(dir) => {
                self.ai_add_profile(dir, cx);
                self.op_notice = Some(s::AI_ADDED.into());
            }
            Err(e) => self.op_error = Some(super::branches::error_text(&e)),
        }
        cx.notify();
    }

    /// "Use a folder…": a Claude config folder the user signed in with the CLI (D5, advanced).
    pub(super) fn ai_use_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(s::AI_PICK_FOLDER.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |this, cx| {
                    this.ai_add_profile(dir, cx);
                    this.read_ai_status(cx);
                });
            }
        })
        .detach();
    }

    fn ai_add_profile(&mut self, dir: std::path::PathBuf, cx: &mut Context<Self>) {
        let mut profile = ai::accounts::profile_for_dir(&dir);
        crate::ui::app_state::update_settings(cx, move |s| {
            if s.ai.profiles.is_empty() {
                s.ai.profiles.push(ai::Profile::default());
            }
            if s.ai
                .profiles
                .iter()
                .any(|p| p.account_dir.as_deref() == Some(dir.as_path()))
            {
                return;
            }
            // Keep ids unique when a chosen folder shares a number with an app folder.
            let base = profile.id.clone();
            let mut n = 2;
            while s.ai.profiles.iter().any(|p| p.id == profile.id) {
                profile.id = format!("{base}-{n}");
                n += 1;
            }
            s.ai.profiles.push(profile);
        });
    }

    pub(super) fn on_ai_commit_message(
        &mut self,
        _: &crate::ui::keymap::AiCommitMessage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.ai_available(cx) {
            self.ai_commit_message(window, cx);
        }
    }

    /// Whether "Write with AI" shows: AI on globally and here, and `claude` found (looked up
    /// once per tab; sign-in is checked on the click).
    pub(super) fn ai_available(&self, cx: &App) -> bool {
        let Some(state) = self.repo.as_ref() else {
            return false;
        };
        let settings = crate::ui::app_state::settings(cx);
        let prefs = settings.repo(&state.repo.root).ai;
        if matches!(ai::profile_for(&settings.ai, &prefs), ai::Resolved::Off(_)) {
            return false;
        }
        if let Some(found) = self.ai_found.get() {
            return found;
        }
        let found = ai::locate::claude(settings.ai.claude_path.as_deref()).is_some();
        self.ai_found.set(Some(found));
        found
    }

    /// "Write with AI": reads the staged changes through the privacy filter and checks Claude
    /// in the background, then previews (when needed) and sends.
    pub(super) fn ai_commit_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.progress.is_some() {
            return;
        }
        let settings = crate::ui::app_state::settings(cx).clone();
        let log = self.log.clone();
        let draft = {
            let sum = self.commit_box.summary.read(cx).value().to_string();
            let body = self.commit_box.description.read(cx).value().to_string();
            if body.trim().is_empty() {
                sum
            } else {
                format!("{sum}\n\n{body}")
            }
        };
        self.run_write_full(
            window,
            cx,
            move |repo| {
                let prefs = settings.repo(&repo.root).ai;
                let input = commit_message::gather(
                    repo,
                    &ai::context::Limits::default(),
                    ai::conventional(&settings.ai, &prefs),
                    &draft,
                )
                .map_err(|e| super::branches::error_text(&e))?;
                if input.staged.files.is_empty() {
                    return Err(s::AI_NOTHING_TO_SEND.to_string());
                }
                let ready =
                    ai::ready(&settings, Some(&repo.root), &log).map_err(|e| error_words(&e))?;
                let first = !settings.ai.notice_seen || !prefs.preview_seen;
                Ok((ready, input, first))
            },
            |this, (ready, input, first), window, cx| {
                if first || input.staged.has_secret() {
                    let text = preview_text(&input.staged, first);
                    let ready = Arc::new((ready, input));
                    this.confirm_as(
                        window,
                        cx,
                        ButtonVariant::Primary,
                        (s::AI_PREVIEW_TITLE, s::AI_SEND),
                        text,
                        move |this, window, cx| {
                            if let Some(state) = this.repo.as_ref() {
                                let root = state.repo.root.clone();
                                crate::ui::app_state::update_settings(cx, |st| {
                                    st.ai.notice_seen = true;
                                    st.update_repo(&root, |p| p.ai.preview_seen = true);
                                });
                            }
                            this.ai_send_commit_message(
                                ready.0.clone(),
                                ready.1.clone(),
                                window,
                                cx,
                            );
                        },
                    );
                } else {
                    this.ai_send_commit_message(ready, input, window, cx);
                }
            },
            |this, e, _, cx| {
                this.op_error = Some(e);
                cx.notify();
            },
        );
    }

    fn ai_send_commit_message(
        &mut self,
        ready: ai::Ready,
        input: commit_message::Input,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer: Arc<Mutex<Option<Answer>>> = Arc::default();
        let slot = answer.clone();
        let by_key = ready.sign_in.bills_by_key();
        self.run_long_full(
            s::AI_WRITING,
            window,
            cx,
            move |_, progress| {
                let out = ready
                    .cli
                    .run(&commit_message::request(&input), &mut |_| {}, progress)
                    .map_err(|e| error_words(&e))?;
                let m = commit_message::parse(&out.json).map_err(|e| error_words(&e))?;
                *slot.lock().map_err(|e| e.to_string())? = Some((m, out.cost_usd));
                Ok(())
            },
            move |this, window, cx| {
                let Some((m, cost)) = answer.lock().ok().and_then(|mut a| a.take()) else {
                    return;
                };
                this.commit_box
                    .summary
                    .update(cx, |i, cx| i.set_value(m.subject.clone(), window, cx));
                this.commit_box
                    .description
                    .update(cx, |i, cx| i.set_value(m.body.clone(), window, cx));
                // D6: the cost only for API-key and console sign-ins.
                if let (true, Some(c)) = (by_key, cost) {
                    this.op_notice = Some(format!("{} ${c:.2}", s::AI_COST));
                }
                cx.notify();
            },
            |this, e, _, cx| {
                this.op_error = Some(e);
                cx.notify();
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::preview_text;
    use crate::ai::context::{Prepared, Sent, SkipReason, Skipped};
    use crate::ui::strings as s;

    #[test]
    fn preview_names_what_goes_and_what_is_held_back() {
        let p = Prepared {
            files: vec![
                Sent {
                    path: "a.rs".into(),
                    bytes: 10,
                    summarised: false,
                },
                Sent {
                    path: "Cargo.lock".into(),
                    bytes: 40,
                    summarised: true,
                },
            ],
            skipped: vec![Skipped {
                path: ".env".into(),
                reason: SkipReason::Secret("secret file name".into()),
            }],
            text: String::new(),
        };
        let t = preview_text(&p, true);
        assert!(t.starts_with(s::AI_NOTICE));
        assert!(t.contains("Sends: a.rs, Cargo.lock (summary only)"));
        assert!(t.contains("Held back: .env (looks like a secret)"));
        assert!(!preview_text(&p, false).contains(s::AI_NOTICE));
    }
}
