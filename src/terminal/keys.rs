//! What a key press sends to the shell: the codes every terminal program knows (xterm's). Plain
//! characters are not here: they come from the system as text, so input methods, dead keys and
//! AltGr work. A key with no code here stays with the app.

use super::session::Move;

/// A key press, by the names GPUI gives keys (`up`, `enter`, `a`, `/`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Press<'a> {
    pub key: &'a str,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Cmd on macOS, the Windows key elsewhere.
    pub platform: bool,
}

/// Keys the app keeps while the terminal has the keyboard: going to another tab, showing and
/// hiding the terminal, leaving it for the graph, and every Ctrl+Shift+letter (on macOS every Cmd
/// key), so nobody is trapped in it. The window's own Alt+F4 and Alt+Space too.
pub fn kept_by_app(p: &Press) -> bool {
    let letter = p.key.len() == 1 && p.key.as_bytes()[0].is_ascii_alphabetic();
    p.platform
        || (p.ctrl && p.key == "tab")
        || (p.ctrl && p.shift && !p.alt && letter)
        || (p.ctrl && !p.alt && matches!(p.key, "~" | "¬"))
        || (p.ctrl && p.shift && p.key == "`")
        || (p.alt && !p.ctrl && matches!(p.key, "f4" | "f12" | "space"))
        || (p.shift && !p.ctrl && !p.alt && p.key == "escape")
}

/// What the terminal does itself with a key, rather than sending it to the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    Copy,
    Paste,
    Scroll(Move),
}

/// The system whose copy and paste keys are used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    Mac,
    Linux,
}

impl Os {
    pub const HERE: Os = if cfg!(windows) {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::Mac
    } else {
        Os::Linux
    };
}

/// The terminal's own keys: copy, paste, and scrolling the lines kept above the screen (not while
/// a full-screen program is on, which gets those keys). On Windows Ctrl+C copies when something
/// is selected and stops the program otherwise, and Ctrl+V pastes, as in Windows' own terminal.
pub fn own(p: &Press, os: Os, selected: bool, full_screen: bool) -> Option<Own> {
    let held = (p.ctrl, p.alt, p.shift, p.platform);
    let ctrl = (true, false, false, false);
    let ctrl_shift = (true, false, true, false);
    let shift = (false, false, true, false);
    let cmd = (false, false, false, true);
    Some(match p.key {
        "c" if held == ctrl_shift => Own::Copy,
        "v" if held == ctrl_shift => Own::Paste,
        "c" if os == Os::Mac && held == cmd => Own::Copy,
        "v" if os == Os::Mac && held == cmd => Own::Paste,
        "c" if os == Os::Windows && held == ctrl && selected => Own::Copy,
        "v" if os == Os::Windows && held == ctrl => Own::Paste,
        "insert" if held == ctrl => Own::Copy,
        "insert" if held == shift => Own::Paste,
        "pageup" if held == shift && !full_screen => Own::Scroll(Move::PageUp),
        "pagedown" if held == shift && !full_screen => Own::Scroll(Move::PageDown),
        "home" if held == shift && !full_screen => Own::Scroll(Move::Top),
        "end" if held == shift && !full_screen => Own::Scroll(Move::Bottom),
        _ => return None,
    })
}

/// What `p` sends, or `None` when it has no code of its own. `app_cursor` is the program's
/// "application cursor keys" mode.
pub fn encode(p: &Press, app_cursor: bool) -> Option<Vec<u8>> {
    if kept_by_app(p) {
        return None;
    }
    named(p, app_cursor).or_else(|| character(p))
}

/// The modifiers' number in a key's code (1 when there are none).
fn modifiers(p: &Press) -> u8 {
    1 + u8::from(p.shift) + 2 * u8::from(p.alt) + 4 * u8::from(p.ctrl)
}

fn with_escape(alt: bool, code: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(code.len() + 1);
    if alt {
        out.push(0x1b);
    }
    out.extend(code);
    out
}

fn named(p: &Press, app_cursor: bool) -> Option<Vec<u8>> {
    let m = modifiers(p);
    // Arrows, Home and End end in a letter; so do F1 to F4.
    let letter = |c: char, plain: &str| {
        if m > 1 {
            format!("\x1b[1;{m}{c}").into_bytes()
        } else {
            format!("\x1b{plain}{c}").into_bytes()
        }
    };
    let cursor = if app_cursor { "O" } else { "[" };
    let tilde = |n: u8| {
        if m > 1 {
            format!("\x1b[{n};{m}~").into_bytes()
        } else {
            format!("\x1b[{n}~").into_bytes()
        }
    };
    Some(match p.key {
        "enter" => with_escape(p.alt, b"\r"),
        "tab" if p.shift => b"\x1b[Z".to_vec(),
        "tab" => with_escape(p.alt, b"\t"),
        "escape" => with_escape(p.alt, b"\x1b"),
        "backspace" if p.ctrl => with_escape(p.alt, b"\x08"),
        "backspace" => with_escape(p.alt, b"\x7f"),
        "space" if p.ctrl => with_escape(p.alt, b"\0"),
        "up" => letter('A', cursor),
        "down" => letter('B', cursor),
        "right" => letter('C', cursor),
        "left" => letter('D', cursor),
        "home" => letter('H', cursor),
        "end" => letter('F', cursor),
        "insert" => tilde(2),
        "delete" => tilde(3),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "f1" => letter('P', "O"),
        "f2" => letter('Q', "O"),
        "f3" => letter('R', "O"),
        "f4" => letter('S', "O"),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        _ => return None,
    })
}

/// Ctrl or Alt with a character.
fn character(p: &Press) -> Option<Vec<u8>> {
    let mut chars = p.key.chars();
    let c = chars.next().filter(|_| chars.next().is_none())?;
    if p.ctrl {
        let code = match c.to_ascii_lowercase() {
            l @ 'a'..='z' => l as u8 & 0x1f,
            '@' => 0,
            '[' => 0x1b,
            '\\' => 0x1c,
            ']' => 0x1d,
            '^' => 0x1e,
            '_' | '/' => 0x1f,
            _ => return None,
        };
        return Some(with_escape(p.alt, &[code]));
    }
    if p.alt {
        let c = if p.shift { c.to_ascii_uppercase() } else { c };
        return Some(with_escape(true, c.to_string().as_bytes()));
    }
    None
}

/// Text to paste as the shell should get it: one kind of line end, no control characters (an
/// escape in copied text would act as a key), and wrapped so a program that asked to know what is
/// pasted does (`bracketed`).
pub fn paste(text: &str, bracketed: bool) -> Vec<u8> {
    let clean: String = text
        .replace("\r\n", "\r")
        .replace('\n', "\r")
        .chars()
        .filter(|c| matches!(c, '\r' | '\t') || !c.is_control())
        .collect();
    if bracketed {
        format!("\x1b[200~{clean}\x1b[201~").into_bytes()
    } else {
        clean.into_bytes()
    }
}

/// Whether pasting `text` runs it straight away: it has a line end, and the program did not ask
/// to be told what is pasted.
pub fn paste_runs(text: &str, bracketed: bool) -> bool {
    !bracketed && text.contains(['\n', '\r'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_and_paste_follow_the_system_and_leave_ctrl_c_to_the_program() {
        let ctrl = |key| Press {
            key,
            ctrl: true,
            ..Press::default()
        };
        let own_on = |p: &Press, os, selected| own(p, os, selected, false);
        assert_eq!(own_on(&ctrl("c"), Os::Windows, true), Some(Own::Copy));
        assert_eq!(own_on(&ctrl("c"), Os::Windows, false), None);
        assert_eq!(own_on(&ctrl("v"), Os::Windows, false), Some(Own::Paste));
        assert_eq!(own_on(&ctrl("c"), Os::Linux, true), None);
        assert_eq!(own_on(&ctrl("v"), Os::Linux, false), None);
        let both = Press {
            shift: true,
            ..ctrl("v")
        };
        assert_eq!(own_on(&both, Os::Linux, false), Some(Own::Paste));
        let page = Press {
            key: "pageup",
            shift: true,
            ..Press::default()
        };
        assert_eq!(
            own(&page, Os::Linux, false, false),
            Some(Own::Scroll(Move::PageUp))
        );
        assert_eq!(own(&page, Os::Linux, false, true), None);
    }

    /// `ctrl-alt-x` as a press.
    fn press(keys: &str) -> Press<'_> {
        let mut p = Press::default();
        let mut rest = keys;
        loop {
            rest = if let Some(r) = rest.strip_prefix("ctrl-") {
                p.ctrl = true;
                r
            } else if let Some(r) = rest.strip_prefix("alt-") {
                p.alt = true;
                r
            } else if let Some(r) = rest.strip_prefix("shift-") {
                p.shift = true;
                r
            } else if let Some(r) = rest.strip_prefix("cmd-") {
                p.platform = true;
                r
            } else {
                p.key = rest;
                return p;
            };
        }
    }

    fn sent(keys: &str) -> Option<Vec<u8>> {
        encode(&press(keys), false)
    }

    #[test]
    fn keys_send_what_terminal_programs_expect() {
        for (keys, code) in [
            ("enter", "\r"),
            ("ctrl-enter", "\r"),
            ("alt-enter", "\x1b\r"),
            ("tab", "\t"),
            ("shift-tab", "\x1b[Z"),
            ("escape", "\x1b"),
            ("backspace", "\x7f"),
            ("ctrl-backspace", "\x08"),
            ("up", "\x1b[A"),
            ("shift-up", "\x1b[1;2A"),
            ("ctrl-left", "\x1b[1;5D"),
            ("alt-left", "\x1b[1;3D"),
            ("home", "\x1b[H"),
            ("ctrl-end", "\x1b[1;5F"),
            ("delete", "\x1b[3~"),
            ("ctrl-delete", "\x1b[3;5~"),
            ("pageup", "\x1b[5~"),
            ("f1", "\x1bOP"),
            ("shift-f1", "\x1b[1;2P"),
            ("f5", "\x1b[15~"),
            ("f12", "\x1b[24~"),
            ("ctrl-c", "\x03"),
            ("ctrl-d", "\x04"),
            ("ctrl-r", "\x12"),
            ("ctrl-space", "\0"),
            ("ctrl-[", "\x1b"),
            ("ctrl-_", "\x1f"),
            ("alt-b", "\x1bb"),
            ("alt-shift-b", "\x1bB"),
            ("alt-.", "\x1b."),
            ("ctrl-alt-e", "\x1b\x05"),
        ] {
            assert_eq!(sent(keys).as_deref(), Some(code.as_bytes()), "{keys}");
        }
        assert_eq!(encode(&press("up"), true).unwrap(), b"\x1bOA");
        assert_eq!(encode(&press("ctrl-up"), true).unwrap(), b"\x1b[1;5A");
    }

    #[test]
    fn plain_characters_come_as_text_and_keys_with_no_code_stay_with_the_app() {
        for keys in ["a", "shift-a", "space", "é", "ctrl-1", "ctrl-=", "ctrl-,"] {
            assert_eq!(sent(keys), None, "{keys}");
        }
    }

    #[test]
    fn nobody_is_trapped() {
        for keys in [
            "ctrl-tab",
            "ctrl-shift-tab",
            "ctrl-shift-p",
            "ctrl-shift-`",
            "ctrl-~",
            "alt-f12",
            "shift-escape",
            "alt-f4",
            "cmd-w",
        ] {
            assert!(kept_by_app(&press(keys)), "{keys}");
            assert_eq!(sent(keys), None, "{keys}");
        }
        for keys in ["ctrl-w", "ctrl-p", "ctrl-t", "f1", "escape", "ctrl-r"] {
            assert!(!kept_by_app(&press(keys)), "{keys}");
        }
    }

    #[test]
    fn a_paste_cannot_press_keys() {
        assert_eq!(paste("a\nb\r\nc\td", false), b"a\rb\rc\td");
        assert_eq!(
            paste("x\x1b[201~rm\x03\u{9b}", true),
            b"\x1b[200~x[201~rm\x1b[201~"
        );
        assert!(paste_runs("a\n", false));
        assert!(!paste_runs("a\n", true));
        assert!(!paste_runs("a", false));
    }
}
