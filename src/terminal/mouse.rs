//! What the mouse sends to a program that asked for it (an editor, a file manager). Holding Shift
//! keeps the mouse for selecting text, as in every terminal.

use alacritty_terminal::term::TermMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Press,
    Release,
    /// Moved with the button held.
    Drag,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

/// Whether the program has the mouse.
pub fn taken(mode: TermMode) -> bool {
    mode.intersects(TermMode::MOUSE_MODE)
}

/// The report for a mouse act at a cell, or `None` when the program did not ask for it.
pub fn report(
    mode: TermMode,
    act: Act,
    button: Button,
    (row, col): (usize, usize),
    mods: Mods,
) -> Option<Vec<u8>> {
    if !taken(mode)
        || (act == Act::Drag && !mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION))
    {
        return None;
    }
    let mut code = match button {
        Button::Left => 0,
        Button::Middle => 1,
        Button::Right => 2,
        Button::WheelUp => 64,
        Button::WheelDown => 65,
    };
    code += 4 * u8::from(mods.shift) + 8 * u8::from(mods.alt) + 16 * u8::from(mods.ctrl);
    code += 32 * u8::from(act == Act::Drag);
    let (x, y) = (col + 1, row + 1);
    if mode.contains(TermMode::SGR_MOUSE) {
        let end = if act == Act::Release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{code};{x};{y}{end}").into_bytes());
    }
    // The old form: one byte each, so only the first 223 columns and rows.
    let byte = |n: usize| u8::try_from(n + 32).ok();
    if act == Act::Release {
        code |= 3;
    }
    Some(vec![0x1b, b'[', b'M', code + 32, byte(x)?, byte(y)?])
}

/// What the wheel sends in a full-screen program that did not ask for the mouse (`less`): arrow
/// keys. `None` when the wheel scrolls the terminal's own lines instead. `lines` is up when positive.
pub fn wheel_as_arrows(mode: TermMode, lines: i32) -> Option<Vec<u8>> {
    if !mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
        return None;
    }
    let start = if mode.contains(TermMode::APP_CURSOR) {
        "\x1bO"
    } else {
        "\x1b["
    };
    let arrow = if lines > 0 { "A" } else { "B" };
    let one = format!("{start}{arrow}");
    Some(
        one.repeat(lines.unsigned_abs().min(50) as usize)
            .into_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Mods = Mods {
        shift: false,
        alt: false,
        ctrl: false,
    };

    #[test]
    fn a_program_gets_the_mouse_only_when_it_asked() {
        let at = (4, 9);
        let press = |mode| report(mode, Act::Press, Button::Left, at, NONE);
        assert_eq!(press(TermMode::NONE), None);
        let click = TermMode::MOUSE_REPORT_CLICK;
        assert_eq!(press(click).unwrap(), [27, b'[', b'M', 32, 42, 37]);
        let sgr = click | TermMode::SGR_MOUSE;
        assert_eq!(press(sgr).unwrap(), b"\x1b[<0;10;5M");
        assert_eq!(report(sgr, Act::Drag, Button::Left, at, NONE), None);
        let drag = sgr | TermMode::MOUSE_DRAG;
        let ctrl = Mods { ctrl: true, ..NONE };
        assert_eq!(
            report(drag, Act::Drag, Button::Left, at, ctrl).unwrap(),
            b"\x1b[<48;10;5M"
        );
        assert_eq!(
            report(sgr, Act::Release, Button::Right, at, NONE).unwrap(),
            b"\x1b[<2;10;5m"
        );
        assert_eq!(
            report(sgr, Act::Press, Button::WheelDown, at, NONE).unwrap(),
            b"\x1b[<65;10;5M"
        );
        // Too far right for the old form: nothing rather than a wrong place.
        assert_eq!(
            report(click, Act::Press, Button::Left, (0, 300), NONE),
            None
        );
    }

    #[test]
    fn the_wheel_moves_a_full_screen_program_with_arrows() {
        let full = TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL;
        assert_eq!(wheel_as_arrows(TermMode::NONE, 1), None);
        assert_eq!(wheel_as_arrows(full, 2).unwrap(), b"\x1b[A\x1b[A");
        let app = full | TermMode::APP_CURSOR;
        assert_eq!(wheel_as_arrows(app, -1).unwrap(), b"\x1bOB");
    }
}
