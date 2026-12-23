//! One running terminal: the shell in its pseudoterminal, the emulator that keeps its screen, and
//! the thread between them. The view only sends keys and draws [`Screen`]s, and never waits.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, Osc52, Term, TermMode};
use alacritty_terminal::tty;

use super::colours::Palette;
use super::keys;
use super::process::Processes;
use super::pty::{Guarded, Real, Source};
use super::screen::{LinkAt, Screen};
use super::shell::{self, Launch};

/// Lines kept above the screen. At 200 columns this is about 25 MB when every one is full.
pub const SCROLLBACK: usize = 5_000;
/// The emulator's own answers (cursor position, colours) are dropped while this much still waits
/// to be read by the program: one that asks without end and never reads cannot grow memory.
const REPLIES_MAX: usize = 64 * 1024;

/// The terminal's size: cells, and one cell in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub cols: usize,
    pub rows: usize,
    pub cell: (u16, u16),
}

impl Size {
    /// The size that fits in `width` by `height` pixels, within what the system takes.
    pub fn fitting(width: f32, height: f32, cell_w: f32, cell_h: f32) -> Self {
        let count = |room: f32, one: f32| (room / one.max(1.)).floor().max(0.) as usize;
        Self {
            cols: count(width, cell_w).clamp(2, 1000),
            rows: count(height, cell_h).clamp(1, 500),
            // The system multiplies these by the cells into 16 bits.
            cell: (cell_w.clamp(1., 60.) as u16, cell_h.clamp(1., 120.) as u16),
        }
    }

    fn window(self) -> WindowSize {
        WindowSize {
            num_lines: self.rows as u16,
            num_cols: self.cols as u16,
            cell_width: self.cell.0,
            cell_height: self.cell.1,
        }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

/// What the terminal's thread and the view both see.
pub struct Shared {
    /// Bytes sent to the program and not yet taken by it.
    waiting: AtomicUsize,
    size: Mutex<Size>,
    palette: Mutex<Palette>,
    code: Mutex<Option<i32>>,
    /// Something was typed or pasted while the shell was there.
    typed: AtomicBool,
    /// The thread is over: the shell exited, or the terminal was closed.
    pub(super) ended: AtomicBool,
    sender: OnceLock<EventLoopSender>,
    wake: smol::channel::Sender<()>,
}

impl Shared {
    pub(super) fn new(size: Size, palette: Palette) -> (Arc<Self>, smol::channel::Receiver<()>) {
        // Room for one: however much is printed, at most one redraw waits.
        let (wake, woken) = smol::channel::bounded(1);
        let shared = Self {
            waiting: AtomicUsize::new(0),
            size: Mutex::new(size),
            palette: Mutex::new(palette),
            code: Mutex::new(None),
            typed: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            sender: OnceLock::new(),
            wake,
        };
        (Arc::new(shared), woken)
    }

    pub(super) fn wake(&self) {
        let _ = self.wake.try_send(());
    }

    pub(super) fn written(&self, n: usize) {
        let less = |w: usize| Some(w.saturating_sub(n));
        let _ = self
            .waiting
            .try_update(Ordering::Relaxed, Ordering::Relaxed, less);
    }

    pub(super) fn exited(&self, code: Option<i32>) {
        *self.code.lock().unwrap_or_else(PoisonError::into_inner) = code;
    }

    fn send(&self, bytes: Vec<u8>) {
        // The library stops writing for good when it is handed nothing.
        if bytes.is_empty() || self.ended.load(Ordering::Acquire) {
            return;
        }
        if let Some(s) = self.sender.get() {
            self.waiting.fetch_add(bytes.len(), Ordering::Relaxed);
            let _ = s.send(Msg::Input(Cow::Owned(bytes)));
        }
    }

    /// The emulator's own answer to a program's question.
    fn reply(&self, text: String) {
        if self.may_reply() {
            self.send(text.into_bytes());
        }
    }

    fn may_reply(&self) -> bool {
        self.waiting.load(Ordering::Relaxed) <= REPLIES_MAX
    }
}

/// What the emulator asks of the app. Only a redraw and answers to the program itself: titles,
/// the clipboard and the bell are never acted on, whatever is printed.
#[derive(Clone)]
pub struct Proxy(pub(super) Arc<Shared>);

impl EventListener for Proxy {
    fn send_event(&self, event: Event) {
        let shared = &self.0;
        match event {
            Event::Wakeup => shared.wake(),
            Event::PtyWrite(text) => shared.reply(text),
            Event::ColorRequest(index, answer) => {
                let palette = shared
                    .palette
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                let colour = palette.indexed(index);
                drop(palette);
                shared.reply(answer(colour));
            }
            Event::TextAreaSizeRequest(answer) => {
                let size = *shared.size.lock().unwrap_or_else(PoisonError::into_inner);
                shared.reply(answer(size.window()));
            }
            Event::Title(_)
            | Event::ResetTitle
            | Event::ClipboardStore(..)
            | Event::ClipboardLoad(..)
            | Event::Bell
            | Event::MouseCursorDirty
            | Event::CursorBlinkingChange
            | Event::Exit
            | Event::ChildExit(_) => {}
        }
    }
}

/// The emulator, set up so nothing printed reaches the clipboard.
pub(super) fn emulator(size: Size, shared: &Arc<Shared>) -> Term<Proxy> {
    let config = Config {
        scrolling_history: SCROLLBACK,
        osc52: Osc52::Disabled,
        kitty_keyboard: false,
        ..Config::default()
    };
    Term::new(config, &size, Proxy(shared.clone()))
}

/// How to start a terminal.
pub struct Start {
    pub launch: Launch,
    pub folder: PathBuf,
    /// Variables beyond the app's own.
    pub env: Vec<(String, String)>,
    pub size: Size,
    pub palette: Palette,
}

/// How a mouse press selects: by character, by word, by line, or as a block of columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Characters,
    Words,
    Lines,
    Block,
}

/// Which way to scroll the lines kept above the screen; `Lines` up when positive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Lines(i32),
    PageUp,
    PageDown,
    Top,
    Bottom,
}

pub struct Session {
    term: Arc<FairMutex<Term<Proxy>>>,
    shared: Arc<Shared>,
    processes: Option<Processes>,
    /// The folder the shell was started in.
    pub folder: PathBuf,
    /// The shell's name (`pwsh`).
    pub shell: String,
    size: Size,
}

impl Session {
    /// Starts the shell. Returns the terminal, and a channel that says when there is something new
    /// to draw. Blocks while the system makes the pseudoterminal: call it off the UI thread.
    pub fn start(start: Start) -> Result<(Self, smol::channel::Receiver<()>), String> {
        let options = tty::Options {
            shell: Some(tty::Shell::new(
                program_text(&start.launch),
                start.launch.args.clone(),
            )),
            working_directory: Some(start.folder.clone()),
            drain_on_exit: true,
            env: shell::environment(&start.env),
            #[cfg(windows)]
            escape_args: true,
        };
        #[cfg(windows)]
        ready_this_process();
        let size = start.size;
        // The library panics when Windows will not make a console.
        let pty = std::panic::catch_unwind(|| tty::new(&options, size.window(), 0))
            .map_err(|_| "the system could not make a terminal".to_string())?
            .map_err(|e| e.to_string())?;
        let processes = watch(&pty, &start.launch);
        let source = Real {
            pty,
            processes: processes.clone(),
        };
        let (mut session, woken) =
            Self::with(source, size, start.palette).map_err(|e| e.to_string())?;
        session.processes = Some(processes);
        session.shell = start.launch.name();
        session.folder = start.folder;
        Ok((session, woken))
    }

    /// Runs the emulator on `source`.
    pub(super) fn with<S: Source>(
        source: S,
        size: Size,
        palette: Palette,
    ) -> std::io::Result<(Self, smol::channel::Receiver<()>)> {
        let (shared, woken) = Shared::new(size, palette);
        let term = Arc::new(FairMutex::new(emulator(size, &shared)));
        let source = Guarded::new(source, shared.clone());
        let events = EventLoop::new(term.clone(), Proxy(shared.clone()), source, true, false)?;
        let _ = shared.sender.set(events.channel());
        // Not joined: the thread owns the pseudoterminal and closes it when it ends, which can
        // take a while on Windows and must not hold up the window.
        drop(events.spawn());
        let session = Self {
            term,
            shared,
            processes: None,
            folder: PathBuf::new(),
            shell: String::new(),
            size,
        };
        Ok((session, woken))
    }

    /// The shell has gone, by itself or because the terminal was closed.
    pub fn ended(&self) -> bool {
        self.shared.ended.load(Ordering::Acquire)
    }

    /// The code the shell ended with, when it ended by itself.
    pub fn exit_code(&self) -> Option<i32> {
        *self
            .shared
            .code
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The shell ended without being left: it was killed, or gave an error before anything was
    /// typed. A shell left with `exit` passes on the code of the last command, which says nothing
    /// about the shell: macOS' own start-up files already leave a 1 behind.
    pub fn failed(&self) -> bool {
        self.ended()
            && match self.exit_code() {
                None => true,
                Some(code) => code != 0 && !self.shared.typed.load(Ordering::Relaxed),
            }
    }

    /// The programs running in it now, the shell itself left out.
    pub fn running(&self) -> Vec<String> {
        if self.ended() {
            return Vec::new();
        }
        self.processes
            .as_ref()
            .map(Processes::running)
            .unwrap_or_default()
    }

    /// Sends typed keys or text, and goes back to the newest line to show them.
    pub fn type_bytes(&self, bytes: Vec<u8>) {
        {
            let mut term = self.term.lock();
            term.selection = None;
            term.scroll_display(Scroll::Bottom);
        }
        if !self.ended() {
            self.shared.typed.store(true, Ordering::Relaxed);
        }
        self.shared.send(bytes);
    }

    /// Sends a report the program asked for (the mouse), leaving the view where it is.
    pub fn report(&self, bytes: Vec<u8>) {
        self.shared.send(bytes);
    }

    pub fn paste(&self, text: &str) {
        self.type_bytes(keys::paste(text, self.bracketed()));
    }

    /// Whether pasting `text` would run it at once.
    pub fn paste_runs(&self, text: &str) -> bool {
        keys::paste_runs(text, self.bracketed())
    }

    fn bracketed(&self) -> bool {
        self.mode().contains(TermMode::BRACKETED_PASTE)
    }

    pub fn mode(&self) -> TermMode {
        *self.term.lock().mode()
    }

    pub fn size(&self) -> Size {
        self.size
    }

    pub fn resize(&mut self, size: Size) {
        if size == self.size {
            return;
        }
        self.size = size;
        *self
            .shared
            .size
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = size;
        self.term.lock().resize(size);
        if let Some(s) = self.shared.sender.get() {
            let _ = s.send(Msg::Resize(size.window()));
        }
    }

    pub fn scroll(&self, by: Move) {
        self.term.lock().scroll_display(match by {
            Move::Lines(n) => Scroll::Delta(n),
            Move::PageUp => Scroll::PageUp,
            Move::PageDown => Scroll::PageDown,
            Move::Top => Scroll::Top,
            Move::Bottom => Scroll::Bottom,
        });
    }

    /// Starts selecting at a cell of the screen; `right` when the pointer is on its right half.
    pub fn select(&self, pick: Pick, row: usize, col: usize, right: bool) {
        let mut term = self.term.lock();
        let at = self.point(&term, row, col);
        let kind = match pick {
            Pick::Characters => SelectionType::Simple,
            Pick::Words => SelectionType::Semantic,
            Pick::Lines => SelectionType::Lines,
            Pick::Block => SelectionType::Block,
        };
        term.selection = Some(Selection::new(kind, at, side(right)));
    }

    /// Grows the selection to a cell of the screen.
    pub fn select_to(&self, row: usize, col: usize, right: bool) {
        let mut term = self.term.lock();
        let at = self.point(&term, row, col);
        if let Some(s) = term.selection.as_mut() {
            s.update(at, side(right));
        }
    }

    /// Selects everything, the lines above the screen included.
    pub fn select_all(&self) {
        let mut term = self.term.lock();
        let first = Point::new(term.grid().topmost_line(), Column(0));
        let last = Point::new(term.grid().bottommost_line(), term.grid().last_column());
        let mut all = Selection::new(SelectionType::Lines, first, Side::Left);
        all.update(last, Side::Right);
        term.selection = Some(all);
    }

    pub fn clear_selection(&self) {
        self.term.lock().selection = None;
    }

    /// The selected text, when there is any.
    pub fn selected(&self) -> Option<String> {
        self.term
            .lock()
            .selection_to_string()
            .filter(|s| !s.is_empty())
    }

    /// The web link shown at a cell of the screen.
    pub fn link_at(&self, row: usize, col: usize) -> Option<LinkAt> {
        let term = self.term.lock();
        LinkAt::find(&term, self.point(&term, row, col))
    }

    /// What to draw now, in `palette`'s colours.
    pub fn screen(&self, palette: &Palette) -> Screen {
        {
            let mut known = self
                .shared
                .palette
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if *known != *palette {
                *known = palette.clone();
            }
        }
        Screen::of(&self.term.lock(), palette)
    }

    fn point(&self, term: &Term<Proxy>, row: usize, col: usize) -> Point {
        let row = row.min(term.screen_lines() - 1) as i32;
        let offset = term.grid().display_offset() as i32;
        Point::new(Line(row - offset), Column(col.min(term.columns() - 1)))
    }
}

impl Drop for Session {
    /// Closing the tab or window ends the shell and what runs in it, on the terminal's own thread.
    fn drop(&mut self) {
        if let Some(s) = self.shared.sender.get() {
            let _ = s.send(Msg::Shutdown);
        }
    }
}

fn side(right: bool) -> Side {
    if right { Side::Right } else { Side::Left }
}

/// The shell's path as the library takes it: on Windows it becomes the start of a command line,
/// where a path with spaces must be quoted.
fn program_text(launch: &Launch) -> String {
    let path = launch.program.display().to_string();
    if cfg!(windows) {
        format!("\"{path}\"")
    } else {
        path
    }
}

#[cfg(windows)]
fn watch(pty: &tty::Pty, launch: &Launch) -> Processes {
    let pid = pty.child_watcher().pid().map_or(0, |p| p.get());
    Processes::watch(pid, launch.name() == "bash")
}

#[cfg(unix)]
fn watch(pty: &tty::Pty, _: &Launch) -> Processes {
    Processes::watch(
        pty.child().id(),
        pty.file().try_clone().ok().map(Into::into),
    )
}

/// What a shell takes over from the app itself, put right once.
///
/// The library looks for a `conpty.dll` by name, and Windows would look in the current folder,
/// which can be a cloned repository: that folder is taken out of the search for good. And an app
/// started by a program that ignores Ctrl+C passes that on to every program it starts, whose
/// Ctrl+C would then stop nothing.
#[cfg(windows)]
fn ready_this_process() {
    use windows_sys::Win32::System::{Console, LibraryLoader};
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let empty = [0u16];
        // SAFETY: a valid, empty, null-ended string: the documented way to ask for this.
        unsafe { LibraryLoader::SetDllDirectoryW(empty.as_ptr()) };
        // SAFETY: no handler with "remove" is the documented way to notice Ctrl+C again.
        unsafe { Console::SetConsoleCtrlHandler(None, 0) };
    });
}

#[cfg(test)]
mod tests;
