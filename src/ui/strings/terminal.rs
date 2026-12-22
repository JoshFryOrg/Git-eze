//! The words of the built-in terminal.

pub const TERM_TITLE: &str = "Terminal";
pub const CMD_TOGGLE_TERMINAL: &str = "Show or hide the terminal";
pub const CMD_LEAVE_TERMINAL: &str = "Go from the terminal to the graph";

pub const TERM_COPY: &str = "Copy";
pub const TERM_PASTE: &str = "Paste";
pub const TERM_SELECT_ALL: &str = "Select all";

pub const TERM_CLOSE: &str = "Close the terminal";
pub const TERM_AGAIN: &str = "Start again";
pub const TERM_AGAIN_TIP: &str = "Starts a new shell in this repository's folder";
pub const TERM_HERE: &str = "Start here";
pub const TERM_HERE_TIP: &str =
    "This terminal is in another repository's folder. Starts a new one in this repository's";

pub const TERM_NO_SHELL: &str =
    "No shell was found on this computer. Choose one in Settings, under Terminal shell.";

pub fn term_shell_gone(path: &str) -> String {
    format!("The shell chosen in Settings is not there: {path}")
}

pub fn term_failed(why: &str) -> String {
    format!("The terminal did not start: {why}")
}

pub fn term_ended(code: Option<i32>) -> String {
    match code {
        Some(code) => format!("The shell ended (code {code})"),
        None => "The shell ended".to_string(),
    }
}

// Closing with something running

pub const TERM_END_TITLE: &str = "Something is still running";
pub const TERM_END_OK: &str = "Close anyway";

pub fn term_end_body(programs: &str) -> String {
    format!("Still running in the terminal: {programs}. Closing ends it.")
}

pub fn term_update_body(programs: &str) -> String {
    format!("Still running in the terminal: {programs}. Updating ends it.")
}

pub fn term_and_more(count: usize) -> String {
    format!(" and {count} more")
}

// Pasting and links

pub const TERM_PASTE_TITLE: &str = "Paste and run?";

pub fn term_paste_body(lines: usize) -> String {
    if lines == 1 {
        "The copied text ends its line, so it runs as soon as it is pasted.".to_string()
    } else {
        format!("The copied text has {lines} lines. Each one runs as soon as it is pasted.")
    }
}

pub const TERM_LINK_TITLE: &str = "Open this link?";
pub const TERM_LINK_OK: &str = "Open";

pub fn term_link_body(address: &str) -> String {
    format!("The link's text is not its address. It goes to {address}")
}

// Settings

pub const SET_TERM_SHELL: &str = "Terminal shell";
pub const SETH_TERM_SHELL: &str = "What the built-in terminal starts";
pub const SETK_TERM_SHELL: &str =
    "terminal shell console command line prompt powershell pwsh cmd bash zsh fish git bash";
pub const TERM_SHELL_CHOOSE: &str = "Choose a program…";
pub const TERM_SHELL_PROMPT: &str = "Choose a shell";

pub fn term_shell_auto(name: &str) -> String {
    format!("Automatic ({name})")
}
