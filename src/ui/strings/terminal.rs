//! The words of the built-in terminal.

use super::Text;
use crate::msg;

pub const TERM_TITLE: Text = Text::new("term-title");
pub const CMD_TOGGLE_TERMINAL: Text = Text::new("cmd-toggle-terminal");
pub const CMD_LEAVE_TERMINAL: Text = Text::new("cmd-leave-terminal");

pub const TERM_COPY: Text = Text::new("term-copy");
pub const TERM_PASTE: Text = Text::new("term-paste");
pub const TERM_SELECT_ALL: Text = Text::new("term-select-all");

pub const TERM_CLOSE: Text = Text::new("term-close");
pub const TERM_AGAIN: Text = Text::new("term-again");
pub const TERM_AGAIN_TIP: Text = Text::new("term-again-tip");
pub const TERM_HERE: Text = Text::new("term-here");
pub const TERM_HERE_TIP: Text = Text::new("term-here-tip");

pub const TERM_NO_SHELL: Text = Text::new("term-no-shell");

pub fn term_shell_gone(path: &str) -> String {
    msg!("term-shell-gone", path)
}

pub fn term_failed(why: &str) -> String {
    msg!("term-failed", why)
}

pub fn term_ended(code: Option<i32>) -> String {
    match code {
        Some(code) => msg!("term-ended-the-shell-ended", code),
        None => msg!("term-ended-the-shell-ended-x"),
    }
}

// Closing with something running

pub const TERM_END_TITLE: Text = Text::new("term-end-title");
pub const TERM_END_OK: Text = Text::new("term-end-ok");

pub fn term_end_body(programs: &str) -> String {
    msg!("term-end-body", programs)
}

pub fn term_update_body(programs: &str) -> String {
    msg!("term-update-body", programs)
}

pub fn term_and_more(count: usize) -> String {
    msg!("term-and-more", count)
}

// Pasting and links

pub const TERM_PASTE_TITLE: Text = Text::new("term-paste-title");

pub fn term_paste_body(lines: usize) -> String {
    msg!("term-paste-body", lines)
}

pub const TERM_LINK_TITLE: Text = Text::new("term-link-title");
pub const TERM_LINK_OK: Text = Text::new("term-link-ok");

pub fn term_link_body(address: &str) -> String {
    msg!("term-link-body", address)
}

// Settings

pub const SET_TERM_SHELL: Text = Text::new("set-term-shell");
pub const SETH_TERM_SHELL: Text = Text::new("seth-term-shell");
pub const SETK_TERM_SHELL: Text = Text::new("setk-term-shell");
pub const TERM_SHELL_CHOOSE: Text = Text::new("term-shell-choose");
pub const TERM_SHELL_PROMPT: Text = Text::new("term-shell-prompt");

pub fn term_shell_auto(name: &str) -> String {
    msg!("term-shell-auto", name)
}
