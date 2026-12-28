//! The pseudoterminal as the emulator reads it: every byte a program prints goes through
//! [`Filter`], and the ways the library under it can stop the app are closed off (a failed resize,
//! a shell that will not end). Everything here runs on the terminal's own thread.

use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use alacritty_terminal::event::{OnResize, WindowSize};
use alacritty_terminal::tty::{self, ChildEvent, EventedPty, EventedReadWrite};
use polling::{Event, PollMode, Poller};

use super::filter::{Filter, HELD_MAX};
use super::process::Processes;
use super::session::Shared;

/// How much is read at a time.
const READ: usize = 32 * 1024;
/// How many reads in a row may show nothing (all of it dropped) before others get a turn.
const EMPTY_READS: usize = 16;

/// A pseudoterminal this wraps: the real one, or a test's.
pub trait Source: EventedPty + Send + 'static {
    fn set_size(&mut self, size: WindowSize);
    /// The terminal is going: ends what still runs in it. `exited` when the shell is gone already.
    fn end(&mut self, exited: bool);
}

/// The real pseudoterminal and what runs in it.
pub struct Real {
    pub pty: tty::Pty,
    pub processes: Processes,
}

impl EventedReadWrite for Real {
    type Reader = <tty::Pty as EventedReadWrite>::Reader;
    type Writer = <tty::Pty as EventedReadWrite>::Writer;

    unsafe fn register(&mut self, p: &Arc<Poller>, e: Event, m: PollMode) -> io::Result<()> {
        // SAFETY: passed on; the caller keeps the source alive while it is registered.
        unsafe { self.pty.register(p, e, m)? }
        // A shell gone before this had no one to tell, and the library would wait for ever
        // (issues/alacritty-terminal-early-exit.md): ask once now. A live one answers nothing.
        #[cfg(windows)]
        {
            use polling::os::iocp::{CompletionPacket, PollerIocpExt as _};
            p.post(CompletionPacket::new(Event::readable(
                tty::PTY_CHILD_EVENT_TOKEN,
            )))?;
        }
        Ok(())
    }
    fn reregister(&mut self, p: &Arc<Poller>, e: Event, m: PollMode) -> io::Result<()> {
        self.pty.reregister(p, e, m)
    }
    fn deregister(&mut self, p: &Arc<Poller>) -> io::Result<()> {
        self.pty.deregister(p)
    }
    fn reader(&mut self) -> &mut Self::Reader {
        self.pty.reader()
    }
    fn writer(&mut self) -> &mut Self::Writer {
        self.pty.writer()
    }
}

impl EventedPty for Real {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        self.pty.next_child_event()
    }
}

impl Source for Real {
    /// The library panics when Windows refuses a size and ends the whole app when Unix does.
    #[cfg(windows)]
    fn set_size(&mut self, size: WindowSize) {
        let resized = std::panic::AssertUnwindSafe(|| self.pty.on_resize(size));
        if std::panic::catch_unwind(resized).is_err() {
            tracing::warn!("the terminal's size could not be set");
        }
    }

    #[cfg(unix)]
    fn set_size(&mut self, size: WindowSize) {
        use std::os::fd::AsRawFd as _;
        let size = libc::winsize {
            ws_row: size.num_lines,
            ws_col: size.num_cols,
            ws_xpixel: size.num_cols.saturating_mul(size.cell_width),
            ws_ypixel: size.num_lines.saturating_mul(size.cell_height),
        };
        // SAFETY: the descriptor is open and the structure is the one this call takes.
        if unsafe { libc::ioctl(self.pty.file().as_raw_fd(), libc::TIOCSWINSZ, &size) } < 0 {
            tracing::warn!("the terminal's size could not be set");
        }
    }

    fn end(&mut self, exited: bool) {
        // On Unix the shell was waited for when it exited, so its id may be another program's now.
        if cfg!(windows) || !exited {
            self.processes.finish();
        }
    }
}

/// A [`Source`] whose output is filtered.
pub struct Guarded<S: Source> {
    source: S,
    filter: Filter,
    buffer: Vec<u8>,
    ready: Vec<u8>,
    shared: Arc<Shared>,
    exited: bool,
}

impl<S: Source> Guarded<S> {
    pub fn new(source: S, shared: Arc<Shared>) -> Self {
        Self {
            source,
            filter: Filter::default(),
            buffer: vec![0; READ],
            ready: Vec::new(),
            shared,
            exited: false,
        }
    }
}

impl<S: Source> Read for Guarded<S> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        // Everything read is handed over at once: what stayed behind would wait for the next
        // output. So no more is read than fits with what the filter may still be holding.
        let room = out.len().saturating_sub(HELD_MAX + 16).min(READ);
        if room == 0 {
            return Ok(0);
        }
        for _ in 0..EMPTY_READS {
            let n = self.source.reader().read(&mut self.buffer[..room])?;
            if n == 0 {
                return Ok(0);
            }
            self.ready.clear();
            self.filter.push(&self.buffer[..n], &mut self.ready);
            if !self.ready.is_empty() {
                let n = self.ready.len().min(out.len());
                out[..n].copy_from_slice(&self.ready[..n]);
                return Ok(n);
            }
        }
        Err(io::ErrorKind::WouldBlock.into())
    }
}

impl<S: Source> Write for Guarded<S> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = self.source.writer().write(bytes)?;
        self.shared.written(n);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.source.writer().flush()
    }
}

impl<S: Source> EventedReadWrite for Guarded<S> {
    type Reader = Self;
    type Writer = Self;

    unsafe fn register(&mut self, p: &Arc<Poller>, e: Event, m: PollMode) -> io::Result<()> {
        // SAFETY: passed on; the caller keeps the source alive while it is registered.
        unsafe { self.source.register(p, e, m) }
    }
    fn reregister(&mut self, p: &Arc<Poller>, e: Event, m: PollMode) -> io::Result<()> {
        self.source.reregister(p, e, m)
    }
    fn deregister(&mut self, p: &Arc<Poller>) -> io::Result<()> {
        self.source.deregister(p)
    }
    fn reader(&mut self) -> &mut Self {
        self
    }
    fn writer(&mut self) -> &mut Self {
        self
    }
}

impl<S: Source> EventedPty for Guarded<S> {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        let event = self.source.next_child_event();
        if let Some(ChildEvent::Exited(status)) = &event {
            self.exited = true;
            self.shared.exited(status.and_then(|s| s.code()));
        }
        event
    }
}

impl<S: Source> OnResize for Guarded<S> {
    fn on_resize(&mut self, size: WindowSize) {
        self.source.set_size(size);
    }
}

impl<S: Source> Drop for Guarded<S> {
    /// Whatever ended the terminal's thread (the shell's exit, the tab's closing, a fault), the tab
    /// hears of it and nothing is left running.
    fn drop(&mut self) {
        self.shared.ended.store(true, Ordering::Release);
        self.shared.wake();
        self.source.end(self.exited);
    }
}
