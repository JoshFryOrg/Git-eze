//! The mouse in the terminal: selecting, links, scrolling, and the program's own use of it.

use gpui_kit::*;

use super::{Laid, TerminalEvent, TerminalView};
use crate::terminal::mouse::{self, Act, Button};
use crate::terminal::session::{Move, Pick};

#[derive(Default)]
pub(super) struct Pointer {
    /// A selection is being dragged.
    selecting: bool,
    /// The button held for the program, and the cell last told.
    held: Option<(Button, (usize, usize))>,
    /// Part of a line scrolled so far.
    wheel: f32,
    /// A link is under the pointer while Ctrl (Cmd on macOS) is held.
    pub on_link: bool,
}

fn mods(m: &Modifiers) -> mouse::Mods {
    mouse::Mods {
        shift: m.shift,
        alt: m.alt,
        ctrl: m.control,
    }
}

/// The cell at `at`, kept inside the screen, and whether it is on the cell's right half.
fn cell_at(laid: &Laid, (rows, cols): (usize, usize), at: Point<Pixels>) -> (usize, usize, bool) {
    let x = ((at.x - laid.bounds.origin.x) / laid.cell.width).max(0.);
    let y = ((at.y - laid.bounds.origin.y) / laid.cell.height).max(0.);
    let last = cols.saturating_sub(1);
    let row = (y as usize).min(rows.saturating_sub(1));
    if x as usize > last {
        return (row, last, true);
    }
    (row, x as usize, x.fract() >= 0.5)
}

impl TerminalView {
    fn cell(&self, at: Point<Pixels>) -> Option<(usize, usize, bool)> {
        let size = self.session()?.size();
        Some(cell_at(self.laid.as_ref()?, (size.rows, size.cols), at))
    }

    pub(super) fn pressed(
        &mut self,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        cx.notify();
        let (Some((row, col, right)), Some(session)) = (self.cell(e.position), self.session())
        else {
            return;
        };
        if e.button == MouseButton::Left
            && e.modifiers.secondary(cx)
            && let Some(link) = session.link_at(row, col)
        {
            if link.disguised {
                cx.emit(TerminalEvent::LinkAsk(link.address));
            } else {
                cx.open_url(&link.address);
            }
            return;
        }
        let button = match e.button {
            MouseButton::Left => Button::Left,
            MouseButton::Middle => Button::Middle,
            _ => return,
        };
        let mode = session.mode();
        if mouse::taken(mode) && !e.modifiers.shift && !session.ended() {
            let at = (row, col);
            if let Some(bytes) = mouse::report(mode, Act::Press, button, at, mods(&e.modifiers)) {
                session.report(bytes);
            }
            self.pointer.held = Some((button, at));
            return;
        }
        if button != Button::Left {
            return;
        }
        if e.click_count <= 1 && e.modifiers.shift && session.selected().is_some() {
            session.select_to(row, col, right);
        } else {
            let pick = match e.click_count {
                0 | 1 if e.modifiers.alt => Pick::Block,
                0 | 1 => Pick::Characters,
                2 => Pick::Words,
                _ => Pick::Lines,
            };
            session.select(pick, row, col, right);
        }
        self.pointer.selecting = true;
    }

    /// The pointer moved anywhere in the window: a drag goes on outside the terminal too.
    pub(super) fn moved(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let (Some((row, col, right)), Some(session), Some(laid)) =
            (self.cell(e.position), self.session(), self.laid)
        else {
            return;
        };
        if self.pointer.selecting {
            if e.pressed_button != Some(MouseButton::Left) {
                self.pointer.selecting = false;
                return;
            }
            // Past the top or bottom, the lines kept there come into the selection.
            if e.position.y < laid.bounds.top() {
                session.scroll(Move::Lines(1));
            } else if e.position.y > laid.bounds.bottom() {
                session.scroll(Move::Lines(-1));
            }
            session.select_to(row, col, right);
            cx.notify();
            return;
        }
        if let Some((button, last)) = self.pointer.held {
            if last != (row, col) {
                let (mode, at) = (session.mode(), (row, col));
                if let Some(b) = mouse::report(mode, Act::Drag, button, at, mods(&e.modifiers)) {
                    session.report(b);
                }
                self.pointer.held = Some((button, at));
            }
            return;
        }
        let on_link = e.modifiers.secondary(cx)
            && laid.bounds.contains(&e.position)
            && session.link_at(row, col).is_some();
        if on_link != self.pointer.on_link {
            self.pointer.on_link = on_link;
            cx.notify();
        }
    }

    pub(super) fn released(&mut self, e: &MouseUpEvent) {
        self.pointer.selecting = false;
        let Some((button, last)) = self.pointer.held.take() else {
            return;
        };
        let at = self.cell(e.position).map_or(last, |(r, c, _)| (r, c));
        if let Some(session) = self.session() {
            let mods = mods(&e.modifiers);
            if let Some(b) = mouse::report(session.mode(), Act::Release, button, at, mods) {
                session.report(b);
            }
        }
    }

    pub(super) fn wheel(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) {
        // Ctrl+wheel zooms the window.
        if e.modifiers.secondary(cx) {
            return;
        }
        cx.stop_propagation();
        let Some(laid) = self.laid else {
            return;
        };
        let turned = e.delta.pixel_delta(laid.cell.height).y / laid.cell.height;
        let total = self.pointer.wheel + turned;
        self.pointer.wheel = total.fract();
        let lines = total.trunc() as i32;
        let (Some((row, col, _)), Some(session)) = (self.cell(e.position), self.session()) else {
            return;
        };
        if lines == 0 {
            return;
        }
        let mode = session.mode();
        if mouse::taken(mode) && !e.modifiers.shift {
            let button = if lines > 0 {
                Button::WheelUp
            } else {
                Button::WheelDown
            };
            let one = mouse::report(mode, Act::Press, button, (row, col), mods(&e.modifiers));
            if let Some(one) = one {
                session.report(one.repeat(lines.unsigned_abs().min(50) as usize));
            }
        } else if let Some(arrows) = mouse::wheel_as_arrows(mode, lines) {
            session.report(arrows);
        } else {
            session.scroll(Move::Lines(lines));
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Laid, cell_at};
    use crate::ui::zoom::px;
    use gpui_kit::{Bounds, point, size};

    #[test]
    fn a_point_finds_its_cell_and_stays_on_the_screen() {
        let laid = Laid {
            bounds: Bounds::new(point(px(100.), px(50.)), size(px(80.), px(40.))),
            cell: size(px(8.), px(20.)),
            cursor: None,
        };
        let at = |x: f32, y: f32| cell_at(&laid, (2, 10), point(px(x), px(y)));
        assert_eq!(at(101., 51.), (0, 0, false));
        assert_eq!(at(114., 75.), (1, 1, true));
        assert_eq!(at(0., 0.), (0, 0, false), "above and left");
        assert_eq!(at(900., 900.), (1, 9, true), "below and right");
    }
}
