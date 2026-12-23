//! The built-in terminal, without its window (`ui::terminal` draws it): the user's own shell in a
//! pseudoterminal, emulated by `alacritty_terminal`. Nothing here goes through `git::Runner`: the
//! user runs these commands, not the app, so they are neither logged nor read
//! (`rulebook/git-integration.md`, "The terminal").

pub mod colours;
pub mod filter;
pub mod keys;
pub mod mouse;
mod process;
mod pty;
pub mod screen;
pub mod session;
pub mod shell;

pub use alacritty_terminal::term::TermMode;
pub use alacritty_terminal::vte::ansi::{CursorShape, Rgb};
