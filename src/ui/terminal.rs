//! The terminal's view: draws the shell's screen (`terminal::screen`), and turns keys, text and
//! the mouse into what the shell gets. The tab that holds it (`tab::terminal`) decides when it
//! shows and asks the questions; the shell and its emulator are `crate::terminal`.

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::*;

use crate::terminal::keys::{self, Os, Own, Press};
use crate::terminal::session::{Session, Size as Cells, Start};
use crate::terminal::{TermMode, colours::Palette, shell};
use crate::ui::strings as s;

mod paint;
mod pointer;
mod text;

/// The least time between two redraws while output streams in.
const FRAME: Duration = Duration::from_millis(33);

/// What the view asks of the tab holding it.
pub enum TerminalEvent {
    /// Pasting this would run it at once: ask first.
    PasteAsk(String),
    /// This link's text is not its address: ask first.
    LinkAsk(String),
    /// The shell ended by itself, with this code.
    Ended(Option<i32>),
}

/// What to start, once the first frame says how large the terminal is.
pub struct Begin {
    /// The shell chosen in Settings.
    pub shell: Option<PathBuf>,
    pub folder: PathBuf,
    pub env: Vec<(String, String)>,
}

enum State {
    Waiting(Option<Begin>),
    Failed(SharedString),
    Running(Session),
}

/// Where the cells were last drawn.
#[derive(Clone, Copy, Debug)]
struct Laid {
    bounds: Bounds<Pixels>,
    cell: Size<Pixels>,
    /// The cursor's cell, for the input method's window.
    cursor: Option<(usize, usize)>,
}

pub struct TerminalView {
    pub focus: FocusHandle,
    state: State,
    laid: Option<Laid>,
    /// Text an input method is still composing.
    marked: String,
    pointer: pointer::Pointer,
    _keys: Subscription,
    _task: Option<Task<()>>,
}

impl EventEmitter<TerminalEvent> for TerminalView {}

impl TerminalView {
    pub fn new(begin: Begin, cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        // Before the app's own shortcuts: while the terminal has the keyboard, Ctrl+R is the
        // shell's. Keys it has no use for go on to the app.
        let _keys = cx.intercept_keystrokes(move |e, window, cx| {
            let used = weak
                .update(cx, |this, cx| this.key(e, window, cx))
                .unwrap_or(false);
            if used {
                cx.stop_propagation();
            }
        });
        Self {
            focus: cx.focus_handle(),
            state: State::Waiting(Some(begin)),
            laid: None,
            marked: String::new(),
            pointer: Default::default(),
            _keys,
            _task: None,
        }
    }

    pub fn session(&self) -> Option<&Session> {
        match &self.state {
            State::Running(session) => Some(session),
            _ => None,
        }
    }

    /// The shell, while it is there and takes keys.
    fn live(&self) -> Option<&Session> {
        self.session().filter(|s| !s.ended())
    }

    /// Nothing runs here any more: it can be started again.
    pub fn over(&self) -> bool {
        match &self.state {
            State::Waiting(_) => false,
            State::Failed(_) => true,
            State::Running(s) => s.ended(),
        }
    }

    /// The programs running in the shell now.
    pub fn running(&self) -> Vec<String> {
        self.session().map(Session::running).unwrap_or_default()
    }

    /// Starts the shell, now that its size is known.
    fn start(&mut self, begin: Begin, size: Cells, palette: Palette, cx: &mut Context<Self>) {
        self._task = Some(cx.spawn(async move |this, cx| {
            let started = cx
                .background_spawn(async move {
                    let launch = shell::choose(begin.shell.as_deref(), &shell::here()).map_err(
                        |missing| match missing {
                            Some(p) => s::term_shell_gone(&p.display().to_string()),
                            None => s::TERM_NO_SHELL.to_string(),
                        },
                    )?;
                    Session::start(Start {
                        launch,
                        folder: begin.folder,
                        env: begin.env,
                        size,
                        palette,
                    })
                    .map_err(|e| s::term_failed(&e))
                })
                .await;
            let (state, woken) = match started {
                Ok((session, woken)) => (State::Running(session), Some(woken)),
                Err(e) => (State::Failed(e.into()), None),
            };
            let shown = this.update(cx, |this, cx| {
                this.state = state;
                cx.notify();
            });
            let (Ok(()), Some(woken)) = (shown, woken) else {
                return;
            };
            while woken.recv().await.is_ok() {
                let over = this.update(cx, |this, cx| {
                    cx.notify();
                    this.over()
                });
                match over {
                    Ok(false) => cx.background_executor().timer(FRAME).await,
                    Ok(true) => break,
                    Err(_) => return,
                }
            }
            let _ = this.update(cx, |this, cx| {
                let code = this.session().and_then(Session::exit_code);
                this.marked.clear();
                cx.emit(TerminalEvent::Ended(code));
            });
        }));
    }

    /// A key pressed anywhere in the app; `true` when it was for the terminal.
    fn key(&mut self, e: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // Text being composed, and AltGr characters, arrive as text instead.
        if !self.focus.is_focused(window)
            || !self.marked.is_empty()
            || matches!(e.input_preference, InputPreference::CharacterInput)
        {
            return false;
        }
        let Some(session) = self.live() else {
            return false;
        };
        let (key, m) = (&e.keystroke.key, &e.keystroke.modifiers);
        let press = Press {
            key,
            ctrl: m.control,
            alt: m.alt,
            shift: m.shift,
            platform: m.platform,
        };
        let mode = session.mode();
        let full_screen = mode.contains(TermMode::ALT_SCREEN);
        match keys::own(&press, Os::HERE, session.selected().is_some(), full_screen) {
            Some(Own::Copy) => self.copy(cx),
            Some(Own::Paste) => self.paste(cx),
            Some(Own::Scroll(by)) => session.scroll(by),
            None => match keys::encode(&press, mode.contains(TermMode::APP_CURSOR)) {
                Some(bytes) => session.type_bytes(bytes),
                None => return false,
            },
        }
        cx.notify();
        true
    }

    pub fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session() else {
            return;
        };
        if let Some(text) = session.selected() {
            session.clear_selection();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            cx.notify();
        }
    }

    pub fn paste(&mut self, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|c| c.text());
        let (Some(session), Some(text)) = (self.live(), text) else {
            return;
        };
        if session.paste_runs(&text) {
            cx.emit(TerminalEvent::PasteAsk(text));
        } else {
            self.paste_now(&text, cx);
        }
    }

    /// Pastes without asking (again).
    pub fn paste_now(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(session) = self.live() {
            session.paste(text);
            cx.notify();
        }
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        if let Some(session) = self.session() {
            session.select_all();
            cx.notify();
        }
    }

    /// The text on screen (UI tests).
    #[cfg(test)]
    pub fn shown(&self) -> String {
        self.session()
            .map(|s| s.screen(&crate::terminal::colours::sample()).text())
            .unwrap_or_default()
    }
}
