//! AI assistance in the window (plan `ai-assist`): the commit box's "Write with AI". Simple by
//! default: the button shows only when AI is on here and an AI program is found; the first click
//! (and any call that held something back as a secret) shows a short preview of what goes; the
//! answer fills the commit box for the user to edit. Nothing is committed by it.

use std::sync::{Arc, Mutex};

use gpui_kit::component::button::ButtonVariant;

use super::*;
use crate::ai::context::{Prepared, SkipReason};
use crate::ai::tasks::{commit_message, conflict_hunks};
use crate::ai::{self, AiError, ErrorKind, Provider};

/// A parsed message and its reported cost.
type Answer = (commit_message::Message, Option<f64>);

/// The AI's commit message in the commit box: the text as it streams, then the parsed answer,
/// shown greyed until the user uses it (which fills the box) or discards it.
pub(super) struct AiDraft {
    pub stream: Arc<Mutex<String>>,
    pub answer: Option<commit_message::Message>,
}

impl AiDraft {
    /// What the greyed box shows: the answer once parsed, else the text so far.
    pub(super) fn shown(&self) -> String {
        match &self.answer {
            Some(m) if m.body.trim().is_empty() => m.subject.clone(),
            Some(m) => format!("{}\n\n{}", m.subject, m.body),
            None => self.stream.lock().map(|s| s.clone()).unwrap_or_default(),
        }
    }
}

/// The preview's text: the one-time `notice` when it is due, the files sent and those held back.
pub(super) fn preview_text(p: &Prepared, notice: Option<String>) -> String {
    let mut out = notice.map(|n| n + "\n\n").unwrap_or_default();
    let sent: Vec<String> = p
        .files
        .iter()
        .map(|f| {
            if f.summarised {
                crate::msg!("ai-summary-only-path", path = f.path)
            } else {
                f.path.clone()
            }
        })
        .collect();
    out.push_str(&crate::msg!("ai-will-send-list", list = sent.join(", ")));
    if !p.skipped.is_empty() {
        let held: Vec<String> = p
            .skipped
            .iter()
            .map(|k| {
                let why = reason_word(&k.reason);
                format!("{} ({why})", k.path)
            })
            .collect();
        out.push_str(&format!(
            "\n{}",
            crate::msg!("ai-held-back-list", list = held.join(", "))
        ));
    }
    out
}

/// An AI failure in plain words.
pub(super) fn error_words(e: &AiError) -> String {
    let who = e.who.label();
    let program = e.who.program();
    match e.kind {
        ErrorKind::NotInstalled => crate::msg!("ai-not-installed", who = program),
        ErrorKind::SignedOut => crate::msg!(
            "ai-signed-out",
            who = program,
            command = e.who.sign_in_command()
        ),
        ErrorKind::UsedTool => crate::msg!("ai-used-tool", who),
        ErrorKind::Unsupported => crate::msg!("ai-unsupported", who = program),
        ErrorKind::KeyMissing => s::AK_MISSING.into(),
        ErrorKind::KeyRefused => s::AK_REFUSED.into(),
        ErrorKind::KeyScope => s::AK_SCOPE.into(),
        ErrorKind::RateLimited => crate::msg!("ai-rate-limited", who),
        ErrorKind::Billing => crate::msg!("ai-billing", who),
        ErrorKind::NoStructuredOutput | ErrorKind::Refused => s::AI_NO_ANSWER.into(),
        ErrorKind::Timeout => crate::msg!("ai-timeout", who),
        ErrorKind::Cancelled => s::CANCELLED.into(),
        _ => e.detail.clone(),
    }
}

/// What an answer cost; most cost less than a cent.
fn cost_words(cost: f64) -> String {
    if cost < 0.01 {
        s::AI_COST_CENT.into()
    } else {
        format!("{} ${cost:.2}", s::AI_COST)
    }
}

impl Tab {
    /// Who a request from this repository goes to.
    fn ai_kind(&self, cx: &App) -> ai::ProviderKind {
        let settings = crate::ui::app_state::settings(cx);
        let prefs = self.repo.as_ref().map(|st| settings.repo(&st.repo.root).ai);
        match ai::profile_found(
            &settings.ai,
            &prefs.unwrap_or_default(),
            self.ai_programs(cx),
        ) {
            ai::Resolved::Use { profile, .. } => profile.provider,
            ai::Resolved::Off(_) => ai::ProviderKind::default(),
        }
    }

    /// The AI programs on this computer, looked up once per tab and paths in Settings.
    pub(super) fn ai_programs(&self, cx: &App) -> ai::Found {
        let set = &crate::ui::app_state::settings(cx).ai;
        let paths = (set.claude_path.clone(), set.codex_path.clone());
        if let Some((looked, found)) = &*self.ai_found.borrow()
            && *looked == paths
        {
            return *found;
        }
        let found = ai::Found::look(set);
        self.ai_found.replace(Some((paths, found)));
        found
    }

    /// Reads Settings' AI status line in the background: found, and who is signed in.
    pub(super) fn read_ai_status(&mut self, cx: &mut Context<Self>) {
        let settings = crate::ui::app_state::settings(cx).clone();
        // The key is not read for this: the system may ask the user before it hands one out.
        if let Some(service) = ai::hosted::service(settings.ai.default_choice().provider) {
            self.ai_status = Some(s::ai_status_hosted(service.company));
            return;
        }
        let log = self.log.clone();
        cx.spawn(async move |this, cx| {
            let line = async move {
                match ai::ready(&settings, None, &log).await {
                    Ok(r) => match r.sign_in.email {
                        Some(email) => crate::msg!("ai-status-signed-in-email", email),
                        None => {
                            crate::msg!("ai-status-signed-in", who = r.provider.kind().program())
                        }
                    },
                    Err(e) if e.kind == ErrorKind::NotInstalled => {
                        crate::msg!("ai-status-not-found", who = e.who.program())
                    }
                    Err(e) if e.kind == ErrorKind::SignedOut => crate::msg!(
                        "ai-status-signed-out",
                        who = e.who.program(),
                        command = e.who.sign_in_command()
                    ),
                    Err(_) => s::SETH_AI.into(),
                }
            }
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
            self.op_error = Some(crate::msg!(
                "ai-not-installed",
                who = ai::ProviderKind::Claude.program()
            ));
            cx.notify();
            return;
        };
        let Some(data) = crate::app::settings::data_dir() else {
            return;
        };
        let log = self.log.clone();
        cx.spawn(async move |this, cx| {
            let added = ai::accounts::add(&program, &data, &log).await;
            let _ = this.update(cx, |this, cx| {
                match added {
                    Ok(dir) => {
                        this.ai_add_profile(dir, cx);
                        this.op_notice = Some(s::AI_ADDED.into());
                    }
                    Err(e) => this.op_error = Some(super::branches::error_text(&e)),
                }
                cx.notify();
            });
        })
        .detach();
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

    /// Whether "Write with AI" shows: AI on globally and here, and a hosted service set up
    /// or its program found (sign-in is checked on the click).
    pub(super) fn ai_available(&self, cx: &App) -> bool {
        let Some(state) = self.repo.as_ref() else {
            return false;
        };
        let settings = crate::ui::app_state::settings(cx);
        let prefs = settings.repo(&state.repo.root).ai;
        let found = self.ai_programs(cx);
        match ai::profile_found(&settings.ai, &prefs, found) {
            ai::Resolved::Off(_) => false,
            ai::Resolved::Use { profile, .. } => found.has(profile.provider),
        }
    }

    /// "Write with AI": reads the staged changes through the privacy filter and checks the
    /// AI in the background, then previews (when needed) and sends.
    pub(super) fn ai_commit_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.progress.is_some() {
            return;
        }
        let settings = crate::ui::app_state::settings(cx).clone();
        let log = self.log.clone();
        // Shown at once ("Writing with AI..."), while the changes are read and the AI is checked.
        self.ai_draft = Some(AiDraft {
            stream: Arc::default(),
            answer: None,
        });
        let draft = {
            let sum = self.commit_box.summary.read(cx).value().to_string();
            let body = self.commit_box.description.read(cx).value().to_string();
            if body.trim().is_empty() {
                sum
            } else {
                format!("{sum}\n\n{body}")
            }
        };
        self.doing(s::ASKING_AI, "");
        self.run_write_full(
            window,
            cx,
            move |repo| async move {
                let repo = &repo;
                {
                    let prefs = settings.repo(&repo.root).ai;
                    let input = commit_message::gather(
                        repo,
                        &ai::context::Limits::default(),
                        ai::conventional(&settings.ai, &prefs),
                        &draft,
                    )
                    .await
                    .map_err(|e| super::branches::error_text(&e))?;
                    if input.staged.files.is_empty() {
                        return Err(s::AI_NOTHING_TO_SEND.to_string());
                    }
                    let ready = ai::ready(&settings, Some(&repo.root), &log)
                        .await
                        .map_err(|e| error_words(&e))?;
                    let seen = settings.ai.seen(ready.provider.kind());
                    let first = !seen || !prefs.preview_seen;
                    Ok((ready, input, first))
                }
            },
            |this, (ready, input, first), window, cx| {
                if first || input.staged.has_secret() {
                    // The preview asks first; the draft comes back if the user sends.
                    this.ai_draft = None;
                    let kind = ready.provider.kind();
                    let notice = first.then(|| s::ai_notice(s::AI_NOTICE, kind));
                    let text = preview_text(&input.staged, notice);
                    let full = commit_message::request(&input).input;
                    let ready = Arc::new((ready, input));
                    this.ai_preview_dialog(
                        window,
                        cx,
                        kind,
                        (text, full),
                        move |this, window, cx| {
                            this.ai_preview_seen(kind, cx);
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
                this.ai_draft = None;
                this.op_error = Some(e);
                cx.notify();
            },
        );
    }

    /// The first preview was sent from here: later ones show only when something is held back.
    pub(super) fn ai_preview_seen(&self, kind: ai::ProviderKind, cx: &mut Context<Self>) {
        if let Some(state) = self.repo.as_ref() {
            let root = state.repo.root.clone();
            crate::ui::app_state::update_settings(cx, |st| {
                st.ai.mark_seen(kind);
                st.update_repo(&root, |p| p.ai.preview_seen = true);
            });
        }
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
        let stream: Arc<Mutex<String>> = Arc::default();
        let sink = stream.clone();
        self.ai_draft = Some(AiDraft {
            stream,
            answer: None,
        });
        self.run_long_full(
            s::AI_WRITING,
            window,
            cx,
            move |_, progress| async move {
                let progress = &progress;
                {
                    let mut on_event = |e: ai::Event| {
                        if let (ai::Event::Text(t), Ok(mut s)) = (e, sink.lock()) {
                            s.push_str(&t);
                        }
                    };
                    let out = ready
                        .provider
                        .run(&commit_message::request(&input), &mut on_event, progress)
                        .await
                        .map_err(|e| error_words(&e))?;
                    let m = commit_message::parse(&out.json).map_err(|e| error_words(&e))?;
                    *slot.lock().map_err(|e| e.to_string())? = Some((m, out.cost_usd));
                    Ok(())
                }
            },
            move |this, _, cx| {
                let Some((m, cost)) = answer.lock().ok().and_then(|mut a| a.take()) else {
                    this.ai_draft = None;
                    return;
                };
                // Shown greyed until "Use this message"; the box is not touched yet.
                if let Some(d) = this.ai_draft.as_mut() {
                    d.answer = Some(m);
                }
                // D6: the cost only for API-key and console sign-ins.
                if let (true, Some(c)) = (by_key, cost) {
                    this.op_notice = Some(cost_words(c));
                }
                cx.notify();
            },
            |this, e, _, cx| {
                this.ai_draft = None;
                this.op_error = Some(e);
                cx.notify();
            },
        );
    }

    /// "Use this message": the suggestion fills the commit box, for the user to edit.
    pub(super) fn ai_use_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.ai_draft.as_ref().and_then(|d| d.answer.clone()) else {
            return;
        };
        self.ai_draft = None;
        self.commit_box
            .summary
            .update(cx, |i, cx| i.set_value(m.subject.clone(), window, cx));
        self.commit_box
            .description
            .update(cx, |i, cx| i.set_value(m.body.clone(), window, cx));
        cx.notify();
    }

    /// "Discard": the suggestion goes; the commit box keeps what was there.
    pub(super) fn ai_discard_draft(&mut self, cx: &mut Context<Self>) {
        if self.ai_draft.as_ref().is_some_and(|d| d.answer.is_some()) {
            self.ai_draft = None;
            cx.notify();
        }
    }

    pub(super) fn on_ai_accept_message(
        &mut self,
        _: &crate::ui::keymap::AiAcceptMessage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ai_use_draft(window, cx);
    }

    pub(super) fn on_ai_discard_message(
        &mut self,
        _: &crate::ui::keymap::AiDiscardMessage,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ai_discard_draft(cx);
    }
}

impl Tab {
    /// "Suggest with AI" in the conflict view: the open file's conflicts (privacy-filtered;
    /// binary and secret-looking files are refused) go to Claude after the first-time notice;
    /// the suggestions show on each card. Nothing is written.
    pub(super) fn ai_suggest_conflict(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.conflict.as_ref() else {
            return;
        };
        let (Some(c), path) = (ed.conflict.clone(), ed.path.clone()) else {
            return;
        };
        let mut c = c;
        // The result as it is now (earlier choices kept), not the file as first read.
        c.worktree = Some(ed.master.clone());
        let settings = crate::ui::app_state::settings(cx).clone();
        let log = self.log.clone();
        let kind = self.ai_kind(cx);
        let first = !settings.ai.seen(kind);
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let (settings, log, c, path) = (settings.clone(), log.clone(), c.clone(), path.clone());
            let answer: Arc<Mutex<Option<ConflictAnswer>>> = Arc::default();
            let slot = answer.clone();
            this.run_long_full(
                s::AI_SUGGESTING,
                window,
                cx,
                move |repo, progress| async move {
                    let (repo, progress) = (&repo, &progress);
                    {
                        let input = conflict_hunks::gather(&path, &c).map_err(|k| {
                            crate::msg!(
                                "ai-nothing-to-send-reason",
                                reason = reason_word(&k.reason)
                            )
                        })?;
                        let ready = ai::ready(&settings, Some(&repo.root), &log)
                            .await
                            .map_err(|e| error_words(&e))?;
                        let out = ready
                            .provider
                            .run(&conflict_hunks::request(&input), &mut |_| {}, progress)
                            .await
                            .map_err(|e| error_words(&e))?;
                        let sug = conflict_hunks::parse(&out.json, input.doc.conflicts())
                            .map_err(|e| error_words(&e))?;
                        let keyed = sug
                            .into_iter()
                            .filter_map(|sg| {
                                input.doc.hunks().nth(sg.index).map(|h| (h.raw.clone(), sg))
                            })
                            .collect();
                        *slot.lock().map_err(|e| e.to_string())? = Some(keyed);
                        Ok(())
                    }
                },
                move |this, _, cx| {
                    if let (Some(ed), Some(list)) = (
                        this.conflict.as_mut(),
                        answer.lock().ok().and_then(|mut a| a.take()),
                    ) {
                        ed.ai = list;
                    }
                    cx.notify();
                },
                |this, e, _, cx| {
                    this.op_error = Some(e);
                    cx.notify();
                },
            );
        };
        if first {
            self.confirm_as(
                window,
                cx,
                ButtonVariant::Primary,
                (s::ai_preview_title(kind), s::AI_SEND.get()),
                s::ai_notice(s::AI_CONFLICT_NOTICE, kind),
                move |this, window, cx| {
                    crate::ui::app_state::update_settings(cx, |st| st.ai.mark_seen(kind));
                    go(this, window, cx)
                },
            );
        } else {
            go(self, window, cx);
        }
    }

    /// Accepts one suggestion into the result (not yet saved: Save resolved writes it).
    pub(super) fn ai_accept_hunk(
        &mut self,
        raw: &[u8],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.doc() else {
            return;
        };
        let Some(ed) = self.conflict.as_mut() else {
            return;
        };
        let Some(ix) = doc.hunks().position(|h| h.raw == raw) else {
            return;
        };
        let Some((_, sug)) = ed.ai.iter().find(|(r, _)| r == raw) else {
            return;
        };
        let mut one = sug.clone();
        one.index = ix;
        ed.master = conflict_hunks::apply(&doc, &[one], &[ix]);
        self.show_master(window, cx);
        self.go_to_conflict(ix, window, cx);
    }

    /// "Resolve all with AI" (D2): every conflict with a suggestion filled in, one confirm
    /// showing the combined file, then saved (and marked resolved when no conflict is left).
    pub(super) fn ai_resolve_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.doc() else {
            return;
        };
        let Some(ed) = self.conflict.as_ref() else {
            return;
        };
        let mut chosen = Vec::new();
        for (ix, h) in doc.hunks().enumerate() {
            if let Some((_, sg)) = ed.ai.iter().find(|(r, _)| r == &h.raw) {
                let mut sg = sg.clone();
                sg.index = ix;
                chosen.push(sg);
            }
        }
        let accepted: Vec<usize> = chosen.iter().map(|s| s.index).collect();
        let bytes = conflict_hunks::apply(&doc, &chosen, &accepted);
        let done = chosen.len() == doc.conflicts();
        let text = super::conflicts::preview(&bytes, 40);
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (s::AI_RESOLVE_ALL_TITLE.get(), s::AI_RESOLVE_ALL_OK.get()),
            text,
            move |this, window, cx| {
                let bytes = bytes.clone();
                if done {
                    this.resolve_with(window, cx, move |r, p| async move {
                        r.save_resolution(&p, &bytes, true).await
                    });
                } else if let Some(ed) = this.conflict.as_mut() {
                    // Some conflicts had no suggestion: fill the rest in the result, unsaved.
                    ed.master = bytes;
                    this.show_master(window, cx);
                }
            },
        );
    }
}

impl Tab {
    /// The cost line after an answer, for API-key and console sign-ins only (D6).
    pub(super) fn ai_cost_notice(&mut self, cost: Option<f64>, cx: &mut Context<Self>) {
        if let Some(c) = cost {
            self.op_notice = Some(cost_words(c));
            cx.notify();
        }
    }

    /// Shows an AI answer in a dialog whose OK copies it.
    fn ai_show(
        &self,
        title: &'static str,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let copy = text.clone();
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (title, s::AI_COPY_CLOSE.get()),
            text,
            move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone())),
        );
    }

    /// Runs one AI request with the progress banner and Cancel, then shows its text. `build`
    /// gathers the input from the repository in the background (privacy-filtered) and
    /// `words` turns the answer into the text shown.
    fn ai_run_and_show<BF>(
        &mut self,
        (label, title, notice): (s::Text, &'static str, Option<s::Text>),
        window: &mut Window,
        cx: &mut Context<Self>,
        build: impl FnOnce(crate::git::repo::Repo) -> BF + Send + 'static,
        words: impl FnOnce(&serde_json::Value) -> Result<String, AiError> + Send + 'static,
    ) where
        BF: std::future::Future<Output = Result<ai::Request, String>> + Send + 'static,
    {
        let settings = crate::ui::app_state::settings(cx).clone();
        let log = self.log.clone();
        let kind = self.ai_kind(cx);
        let first = !settings.ai.seen(kind);
        let slot: Arc<Mutex<Option<String>>> = Arc::default();
        let out = slot.clone();
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.run_long_full(
                label,
                window,
                cx,
                move |repo, progress| async move {
                    let (repo, progress) = (&repo, &progress);
                    {
                        let req = build(repo.clone()).await?;
                        let ready = ai::ready(&settings, Some(&repo.root), &log)
                            .await
                            .map_err(|e| error_words(&e))?;
                        let o = ready
                            .provider
                            .run(&req, &mut |_| {}, progress)
                            .await
                            .map_err(|e| error_words(&e))?;
                        let mut text = words(&o.json).map_err(|e| error_words(&e))?;
                        if let (true, Some(c)) = (ready.sign_in.bills_by_key(), o.cost_usd) {
                            text.push_str(&format!("\n\n({})", cost_words(c)));
                        }
                        *out.lock().map_err(|e| e.to_string())? = Some(text);
                        Ok(())
                    }
                },
                move |this, window, cx| {
                    if let Some(t) = slot.lock().ok().and_then(|mut t| t.take()) {
                        this.ai_show(title, t, window, cx);
                    }
                },
                |this, e, _, cx| {
                    this.op_error = Some(e);
                    cx.notify();
                },
            );
        };
        match notice {
            Some(n) if first => {
                let go = std::cell::RefCell::new(Some(go));
                self.confirm_as(
                    window,
                    cx,
                    ButtonVariant::Primary,
                    (s::ai_preview_title(kind), s::AI_SEND.get()),
                    s::ai_notice(n, kind),
                    move |this, window, cx| {
                        crate::ui::app_state::update_settings(cx, |st| st.ai.mark_seen(kind));
                        let next = go.borrow_mut().take();
                        if let Some(go) = next {
                            go(this, window, cx);
                        }
                    },
                );
            }
            _ => go(self, window, cx),
        }
    }

    /// "Explain" on the error banner (plan feature 3): the last failed command from the log
    /// (its command line, exit code and git's message; never file content).
    pub(super) fn ai_explain_error(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::ai::tasks::explain_error;
        let Some(entry) = self.log.snapshot().into_iter().rev().find(|e| {
            e.exit_code != Some(0)
                && !e.dry_run
                && !e.display.starts_with("claude")
                && !e.display.starts_with("Anthropic ")
        }) else {
            return;
        };
        let shown = self.op_error.clone().unwrap_or_default();
        self.ai_run_and_show(
            (
                s::AI_EXPLAINING,
                s::AI_EXPLAIN_TITLE.get(),
                Some(s::AI_ERROR_NOTICE),
            ),
            window,
            cx,
            move |repo| async move {
                let repo = &repo;
                let branch = repo
                    .git
                    .run_accepting_async(
                        ["symbolic-ref", "--short", "-q", "HEAD"],
                        crate::git::Mode::Background,
                        &[0, 1],
                    )
                    .await
                    .ok()
                    .map(|o| String::from_utf8_lossy(&o).trim().to_string());
                let stderr = if entry.stderr.is_empty() {
                    shown
                } else {
                    entry.stderr.clone()
                };
                Ok(explain_error::request(&explain_error::Input {
                    command: entry.display.clone(),
                    exit_code: entry.exit_code,
                    stderr,
                    branch,
                    in_progress: None,
                }))
            },
            |v| explain_error::parse(v).map(|e| e.text()),
        );
    }

    pub(super) fn on_ai_review(
        &mut self,
        _: &crate::ui::keymap::AiReview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::ai::tasks::review;
        if !self.ai_available(cx) {
            return;
        }
        let sent: Arc<Mutex<Vec<String>>> = Arc::default();
        let sent2 = sent.clone();
        self.ai_run_and_show(
            (
                s::AI_REVIEWING,
                s::AI_REVIEW_TITLE.get(),
                Some(s::AI_NOTICE),
            ),
            window,
            cx,
            move |repo| async move {
                let repo = &repo;
                let p = ai::context::filter(
                    ai::context::staged(repo)
                        .await
                        .map_err(|e| super::branches::error_text(&e))?,
                    &ai::context::Limits::default(),
                );
                if p.files.is_empty() {
                    return Err(s::AI_NOTHING_TO_SEND.into());
                }
                *sent2.lock().map_err(|e| e.to_string())? =
                    p.files.iter().map(|f| f.path.clone()).collect();
                Ok(review::request(&p.text))
            },
            move |v| {
                let files = sent.lock().map(|s| s.clone()).unwrap_or_default();
                let f = review::parse(v, &files)?;
                Ok(if f.is_empty() {
                    s::AI_NO_FINDINGS.to_string()
                } else {
                    f.iter()
                        .map(|x| {
                            format!(
                                "{}{} ({}): {}",
                                x.path,
                                x.line.map(|l| format!(":{l}")).unwrap_or_default(),
                                x.severity,
                                x.message
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                })
            },
        );
    }

    pub(super) fn on_ai_explain_commit(
        &mut self,
        _: &crate::ui::keymap::AiExplainCommit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::ai::tasks::explain_diff;
        if !self.ai_available(cx) {
            return;
        }
        let Some(id) = self.repo.as_ref().and_then(|st| match st.selection {
            crate::app::repo_view::Selection::Commit(i) => st.commits.get(i).map(|c| c.id.clone()),
            _ => None,
        }) else {
            self.op_error = Some(s::AI_NO_COMMIT.into());
            cx.notify();
            return;
        };
        self.ai_run_and_show(
            (
                s::AI_EXPLAINING,
                s::AI_EXPLAIN_COMMIT_TITLE.get(),
                Some(s::AI_NOTICE),
            ),
            window,
            cx,
            move |repo| async move {
                let repo = &repo;
                let i = explain_diff::gather(repo, &id, &ai::context::Limits::default())
                    .await
                    .map_err(|e| super::branches::error_text(&e))?;
                Ok(explain_diff::request(&i))
            },
            |v| explain_diff::parse(v).map(|e| e.text()),
        );
    }
}

impl Tab {
    /// "Write release notes with AI" (palette): the messages of the commits after the selected
    /// commit, or after the latest tag, grouped by Claude; the dialog's button copies them.
    pub(super) fn on_ai_release_notes(
        &mut self,
        _: &crate::ui::keymap::AiReleaseNotes,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::ai::tasks::range_summary;
        if !self.ai_available(cx) {
            return;
        }
        let from = self.repo.as_ref().and_then(|st| match st.selection {
            crate::app::repo_view::Selection::Commit(i) => st.commits.get(i).map(|c| c.id.clone()),
            _ => None,
        });
        self.ai_run_and_show(
            (
                s::AI_EXPLAINING,
                s::AI_RELEASE_TITLE.get(),
                Some(s::AI_RELEASE_NOTICE),
            ),
            window,
            cx,
            move |repo| async move {
                let repo = &repo;
                let from = match from {
                    Some(id) => id,
                    None => repo
                        .git
                        .run_async(
                            ["describe", "--tags", "--abbrev=0"],
                            crate::git::Mode::Background,
                        )
                        .await
                        .ok()
                        .map(|o| String::from_utf8_lossy(&o).trim().to_string())
                        .filter(|t| !t.is_empty())
                        .ok_or_else(|| s::AI_NO_RANGE.to_string())?,
                };
                let range = format!("{from}..HEAD");
                let commits = ai::context::messages(repo, &range, 200)
                    .await
                    .map_err(|e| super::branches::error_text(&e))?;
                if commits.trim().is_empty() {
                    return Err(s::AI_NO_COMMITS.into());
                }
                Ok(range_summary::request(&range, &commits))
            },
            |v| range_summary::parse(v).map(|s| range_summary::markdown(&s)),
        );
    }
}

/// Suggestions keyed by their conflict's raw text.
type ConflictAnswer = Vec<(Vec<u8>, conflict_hunks::Suggestion)>;

/// A skip reason in plain words.
fn reason_word(r: &SkipReason) -> &'static str {
    match r {
        SkipReason::Secret(_) => s::AI_REASON_SECRET.get(),
        SkipReason::Ignored => s::AI_REASON_IGNORED.get(),
        SkipReason::Binary => s::AI_REASON_BINARY.get(),
        SkipReason::LfsPointer => s::AI_REASON_LFS.get(),
        SkipReason::TooLarge => s::AI_REASON_TOO_LARGE.get(),
    }
}

#[cfg(test)]
mod tests {
    use super::preview_text;
    use crate::ai::context::{Prepared, Sent, SkipReason, Skipped};
    use crate::git::Wait as _;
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
        let t = preview_text(&p, Some(s::AI_NOTICE.into()));
        assert!(t.starts_with(s::AI_NOTICE.get()));
        assert!(t.contains("Sends: a.rs, Cargo.lock (summary only)"));
        assert!(t.contains("Held back: .env (looks like a secret)"));
        assert!(!preview_text(&p, None).contains(s::AI_NOTICE.get()));
    }

    /// The commit box's draft streams the fake provider's text deltas, then shows the parsed
    /// message; nothing is in the commit box until "Use this message".
    #[test]
    fn the_draft_streams_then_shows_the_answer() {
        use super::AiDraft;
        use crate::ai::fake::FakeClaude;
        use crate::ai::tasks::commit_message;
        use crate::ai::{Event, Provider as _};
        use std::sync::{Arc, Mutex};

        let fake = FakeClaude::new();
        fake.reply(include_str!("../../ai/claude/fixtures/stream-ok.jsonl"));
        let cli = crate::ai::claude::ClaudeCli {
            program: fake.program.clone(),
            profile: crate::ai::Profile::default(),
            app_dir: fake.dir.path().join("work"),
            repo_dir: None,
            cap_cost: false,
            log: crate::git::CommandLog::default(),
        };
        let stream: Arc<Mutex<String>> = Arc::default();
        let mut draft = AiDraft {
            stream: stream.clone(),
            answer: None,
        };
        let req = crate::ai::Request {
            task: crate::ai::Task::CommitMessage,
            input: "diff".into(),
            schema: commit_message::SCHEMA,
        };
        let out = cli
            .run(
                &req,
                &mut |e| {
                    if let Event::Text(t) = e {
                        stream.lock().unwrap().push_str(&t);
                    }
                },
                &Default::default(),
            )
            .wait()
            .unwrap();
        assert_eq!(draft.shown(), "Add the parser");
        draft.answer = Some(commit_message::parse(&out.json).unwrap());
        assert_eq!(
            draft.shown(),
            "Add the status parser\n\nReads porcelain v2."
        );
    }
}
