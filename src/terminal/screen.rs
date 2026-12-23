//! What the view draws: the emulator's visible cells as pieces of text in one style each, coloured
//! patches behind them, the selection and the cursor. Made under the emulator's lock in one go and
//! drawn without it.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Rgb};
use unicode_width::UnicodeWidthChar;

use super::colours::{Palette, dimmed, readable};
use super::filter::web_address;
use crate::app::links::{self, Link};

/// How a piece of text looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub colour: Rgb,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// A wavy underline (an editor's spelling marks).
    pub wavy: bool,
    pub strike: bool,
}

/// Text in one style, starting at a cell. Its characters are one cell each, unless it is a
/// single character with `cells` 2 (Chinese, emoji) or with marks on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub row: usize,
    pub col: usize,
    pub cells: usize,
    pub text: String,
    pub style: Style,
}

/// Cells of one row with a colour behind them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patch {
    pub row: usize,
    pub col: usize,
    pub cells: usize,
    pub colour: Rgb,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub col: usize,
    pub cells: usize,
    pub shape: CursorShape,
    pub colour: Rgb,
    /// The character under it, drawn again over a block cursor.
    pub under: String,
}

#[derive(Clone, Debug)]
pub struct Screen {
    pub pieces: Vec<Piece>,
    pub patches: Vec<Patch>,
    pub selected: Vec<(usize, usize, usize)>,
    /// `None` while hidden or scrolled out of sight.
    pub cursor: Option<Cursor>,
    pub background: Rgb,
    /// Lines above the screen now, and how many are kept.
    pub scrolled: usize,
    pub kept: usize,
    pub mode: TermMode,
}

impl Screen {
    pub fn of<T: EventListener>(term: &Term<T>, palette: &Palette) -> Screen {
        let content = term.renderable_content();
        let offset = content.display_offset as i32;
        let mut b = Builder::default();
        let background = palette.resolve(Color::Named(NamedColor::Background), content.colors);
        for at in content.display_iter {
            let (row, col) = ((at.point.line.0 + offset) as usize, at.point.column.0);
            let cell = at.cell;
            let cells = 1 + usize::from(cell.flags.contains(Flags::WIDE_CHAR));
            if content.selection.is_some_and(|s| s.contains(at.point)) {
                b.select(row, col);
            }
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            let (text, behind) = colours(cell, palette, content.colors);
            if behind != background {
                b.patch(row, col, cells, behind);
            }
            b.text(row, col, cells, cell, text);
        }
        b.flush();
        let row = content.cursor.point.line.0 + offset;
        let shown = content.cursor.shape != CursorShape::Hidden
            && (0..term.screen_lines() as i32).contains(&row);
        let cursor = shown.then(|| {
            let cell = &term.grid()[content.cursor.point];
            let mut under = String::from(cell.c);
            under.extend(cell.zerowidth().unwrap_or_default());
            Cursor {
                row: row as usize,
                col: content.cursor.point.column.0,
                cells: 1 + usize::from(cell.flags.contains(Flags::WIDE_CHAR)),
                shape: content.cursor.shape,
                colour: palette.resolve(Color::Named(NamedColor::Cursor), content.colors),
                under,
            }
        });
        Screen {
            pieces: b.pieces,
            patches: b.patches,
            selected: b.selected,
            cursor,
            background,
            scrolled: content.display_offset,
            kept: term.history_size(),
            mode: content.mode,
        }
    }

    /// The text on screen, row by row (tests).
    #[cfg(test)]
    pub fn text(&self) -> String {
        let mut rows: Vec<String> = Vec::new();
        for p in &self.pieces {
            rows.resize(rows.len().max(p.row + 1), String::new());
            let row = &mut rows[p.row];
            let pad = p.col.saturating_sub(row.chars().count());
            row.push_str(&" ".repeat(pad));
            row.push_str(&p.text);
        }
        rows.join("\n")
    }
}

/// A cell's text colour and the colour behind it.
fn colours(
    cell: &Cell,
    palette: &Palette,
    set: &alacritty_terminal::term::color::Colors,
) -> (Rgb, Rgb) {
    let mut text = palette.resolve(cell.fg, set);
    let mut behind = palette.resolve(cell.bg, set);
    if cell.flags.contains(Flags::INVERSE) {
        std::mem::swap(&mut text, &mut behind);
    }
    if cell.flags.contains(Flags::HIDDEN) {
        return (behind, behind);
    }
    if cell.flags.contains(Flags::DIM) {
        text = dimmed(text, behind);
    }
    // Lines, blocks and prompt shapes are drawings: their colours are meant as they are.
    if !matches!(cell.c, '\u{2500}'..='\u{259f}' | '\u{e0b0}'..='\u{e0d7}') {
        text = readable(text, behind);
    }
    (text, behind)
}

#[derive(Default)]
struct Builder {
    pieces: Vec<Piece>,
    patches: Vec<Patch>,
    selected: Vec<(usize, usize, usize)>,
    open: Option<Piece>,
}

impl Builder {
    fn select(&mut self, row: usize, col: usize) {
        match self.selected.last_mut() {
            Some((r, c, n)) if *r == row && *c + *n == col => *n += 1,
            _ => self.selected.push((row, col, 1)),
        }
    }

    fn patch(&mut self, row: usize, col: usize, cells: usize, colour: Rgb) {
        match self.patches.last_mut() {
            Some(p) if p.row == row && p.col + p.cells == col && p.colour == colour => {
                p.cells += cells
            }
            _ => self.patches.push(Patch {
                row,
                col,
                cells,
                colour,
            }),
        }
    }

    fn text(&mut self, row: usize, col: usize, cells: usize, cell: &Cell, colour: Rgb) {
        let f = cell.flags;
        let style = Style {
            colour,
            bold: f.contains(Flags::BOLD),
            italic: f.contains(Flags::ITALIC),
            underline: f.intersects(Flags::ALL_UNDERLINES) || cell.hyperlink().is_some(),
            wavy: f.contains(Flags::UNDERCURL),
            strike: f.contains(Flags::STRIKEOUT),
        };
        let marks = cell.zerowidth().unwrap_or_default();
        // A tab is kept in its first cell so that copying gives it back; it is drawn as room.
        let c = if cell.c == '\t' { ' ' } else { cell.c };
        let blank = c == ' ' && marks.is_empty() && !style.underline && !style.strike;
        if marks.is_empty() && cells == 1 && c.width() == Some(1) {
            if let Some(p) = &mut self.open
                && p.row == row
                && p.col + p.cells == col
                && (p.style == style || (blank && !p.style.underline && !p.style.strike))
            {
                p.text.push(c);
                p.cells += 1;
                return;
            }
            self.flush();
            if !blank {
                self.open = Some(Piece {
                    row,
                    col,
                    cells,
                    text: c.into(),
                    style,
                });
            }
            return;
        }
        self.flush();
        let mut text = String::from(c);
        text.extend(marks);
        self.pieces.push(Piece {
            row,
            col,
            cells,
            text,
            style,
        });
    }

    fn flush(&mut self) {
        if let Some(mut p) = self.open.take() {
            if !p.style.underline && !p.style.strike {
                p.text.truncate(p.text.trim_end().len());
                p.cells = p.text.chars().count();
            }
            self.pieces.push(p);
        }
    }
}

/// A web link on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkAt {
    pub address: String,
    /// The text shown is not the address itself: it is said before it is opened.
    pub disguised: bool,
}

impl LinkAt {
    /// How many wrapped lines before and after are read as one.
    const WRAPPED: i32 = 20;

    pub(super) fn find<T: EventListener>(term: &Term<T>, at: Point) -> Option<LinkAt> {
        let grid = term.grid();
        if let Some(link) = grid[at].hyperlink() {
            // Checked by the filter already; checked again here, where it matters.
            let address = web_address(link.uri().as_bytes()).then(|| link.uri().to_string())?;
            let shown: String = (0..grid.columns())
                .map(|c| &grid[at.line][Column(c)])
                .filter(|c| c.hyperlink().as_ref() == Some(&link))
                .map(|c| c.c)
                .collect();
            return Some(LinkAt {
                disguised: shown.trim() != address,
                address,
            });
        }
        let last = grid.last_column();
        let wraps = |line: Line| grid[line][last].flags.contains(Flags::WRAPLINE);
        let (mut first, mut end) = (at.line, at.line);
        while first > grid.topmost_line() && (at.line - first).0 < Self::WRAPPED && wraps(first - 1)
        {
            first -= 1;
        }
        while end < grid.bottommost_line() && (end - at.line).0 < Self::WRAPPED && wraps(end) {
            end += 1;
        }
        let mut text = String::new();
        let mut here = None;
        for line in first.0..=end.0 {
            for col in 0..grid.columns() {
                let cell = &grid[Line(line)][Column(col)];
                if (Line(line), Column(col)) == (at.line, at.column) {
                    here = Some(text.len());
                }
                if !cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    text.push(cell.c);
                }
            }
        }
        let here = here?;
        links::find(&text)
            .into_iter()
            .find(|(range, _)| range.contains(&here))
            .and_then(|(_, link)| match link {
                Link::Url(address) if web_address(address.as_bytes()) => Some(LinkAt {
                    address,
                    disguised: false,
                }),
                _ => None,
            })
    }
}

#[cfg(test)]
mod tests;
