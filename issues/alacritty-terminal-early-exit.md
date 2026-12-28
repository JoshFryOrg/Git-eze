# alacritty_terminal misses a shell that ends before its loop starts (Windows)

**Seen:** 2026-12-28, alacritty_terminal 0.26.0 (`src/tty/windows/child.rs`, `src/event_loop.rs`).

`ChildExitWatcher::new` starts watching the process at once. Its callback queues `ChildEvent::Exited` and wakes the
poller only if `register` has been called. `EventLoop::spawn` calls `register` later, on its own thread, and reads the
queue only when woken for it. A program that ends in between is never reported: the terminal stays "running" for ever.

**Reproduce:** start a program that ends at once (`findstr.exe` with no arguments) and wait before registering;
`session::tests::a_shell_gone_before_the_loop_starts_is_reported` does. On a busy machine it happens by itself.

**Workaround in place:** `Real::register` (`src/terminal/pty.rs`) posts one wake for the child's token after registering.

**Upstream report:** to file (post in `ChildExitWatcher::register` when an exit is already queued).
**Drop when:** the library does that.
