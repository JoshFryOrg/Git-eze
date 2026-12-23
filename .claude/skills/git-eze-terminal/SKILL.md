---
name: git-eze-terminal
description: >-
  Use in Git-eze before changing the built-in terminal: src/terminal/ (shell, pseudoterminal, output filter,
  emulator glue, keys, mouse, ending processes), src/ui/terminal* (drawing, selection, IME), src/ui/tab/terminal.rs
  (the panel) or its tests; when bumping alacritty_terminal; and for "a key does nothing in the terminal", "a
  program kept running", "closing hangs" or "colours can't be read".
---

last-verified: 2026-12-22

# Git-eze: the built-in terminal

Written by agents and can be wrong: the maintainer is the authority. The rules are in `rulebook/git-integration.md`
("The terminal") and `rulebook/ui.md` ("The terminal"); this is the reasoning.

## Shape

`src/terminal/` has no window: `shell` (which program, its environment), `session` (one running terminal),
`pty` (the library's pseudoterminal wrapped so output passes `filter` first), `screen` (what to draw, made from the
emulator under its lock, then the lock is let go), `keys` and `mouse` (what a press sends), `process` (what runs in
it, and ending it). `ui::terminal::TerminalView` draws a `Screen` and sends keys; `ui::tab::terminal::Dock` is the
panel: one per tab, its height, and the questions it asks.

- One thread per terminal, the library's event loop. The view is woken through a channel with room for **one**
  message, so a flood asks for at most one redraw at a time and never queues.
- **Another terminal's source under a copyleft licence is never opened.** What escape codes mean comes from xterm's
  own documentation, and what the library does from its source (Apache-2.0).

## What the library does that would hurt, and where it is stopped

| `alacritty_terminal` 0.26 | Here |
| --- | --- |
| Panics when Windows refuses a console or a size; ends the whole app when Unix refuses a size | `Session::start` and `Real::set_size` |
| Keeps links, and marks on a character, without limit | `filter` (`LINK_BUDGET`, `MARKS_MAX`) |
| Answers questions without limit, even when the program never reads | `REPLIES_MAX` |
| Offers titles and the clipboard to the app | `filter` drops them, and `Proxy` ignores them too |
| Stops writing for good when handed nothing | `Shared::send` |
| Looks for `conpty.dll` by name, the current folder included | `ready_this_process` |
| On Windows leaves two pipe handles and a waiting thread behind per closed terminal | known, small, not fixed |

Read its changes for each of these when the version moves.

## Ending programs

- Windows gathers the shell's programs in a job, with **no** "kill when closed" limit: it would also end an editor
  the user opened from the shell. `process::tree::belonging` tells programs with windows from console ones. Git
  Bash's programs lose their parent, so for `bash` those count too (`loose`).
- Linux and macOS: the jobs are the processes of the shell's session outside its own group. The hang-up goes to each
  of them, as `dash` does not pass it on, but only the shell and the program in front are stopped by force.
- Closing asks politely first (closing the console, `SIGHUP`), then stops what is left after `GRACE`.
- Programs inside WSL cannot be seen: only `wsl` itself is.

## Traps

- **Saving the session reads every `Shell`.** Called from inside `shell.update` that is a panic, and a panic in a
  window message ends the app: "Close anyway" crashed for some seconds instead of closing (2026-12-22). Closing a
  window goes through `shell::close_window`, which defers. Look at the exit code before calling a close slow.
- **An app started by a program that ignores Ctrl+C passes that on**, and Ctrl+C then stops nothing in the
  terminal. `ready_this_process` puts it right; a test started from such a program shows it.
- **Inherited `GIT_DIR` and friends** would aim the shell's git at another repository: `main` removes
  `git::runner::REPO_VARS` before anything starts.
- **Text must stay readable in both themes**, equal colours included (a program's white on the light theme):
  `colours::readable`. Only text marked hidden is left hidden; line drawing keeps its colours.
- **`cmd` and `ping` on Windows, `sh` and `sleep` on Unix** in tests: no profile, so nothing of the user's own runs.

## Tests, and what they cannot see

`cargo nextest run --lib terminal` runs both layers. Shells there are real, so `ui_tests_terminal::wait` lets real
time pass (the exception to "never sleep"). `src/terminal` uses little of the app, so its Unix half can be
checked from Windows: a scratch crate that names the files with `#[path]`, `cargo check --tests` for macOS and a
musl test build run in WSL. Pictures, IME, real Ctrl and Alt presses and Ctrl+click on a link need a person.
