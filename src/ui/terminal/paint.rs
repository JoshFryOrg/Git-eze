//! Drawing the terminal: its cells, the selection, the cursor, and text being composed.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Theme;
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Laid, State, TerminalView};
use crate::terminal::colours::{Palette, mix, rgb};
use crate::terminal::screen::{Cursor, Piece, Screen, Style as Look};
use crate::terminal::session::Size as Cells;
use crate::terminal::{CursorShape, Rgb};
use crate::ui::strings as s;
use crate::ui::zoom::px;

/// The text's size, in rems: a little larger than the diff's, as it is typed in.
const FONT: f32 = 0.8125;
/// The scroll mark's width and least height.
const THUMB: (f32, f32) = (4., 16.);

fn to_rgb(c: Hsla) -> Rgb {
    let c = Rgba::from(c);
    let part = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    rgb(part(c.r), part(c.g), part(c.b))
}

fn colour(c: Rgb) -> Hsla {
    let part = |v: u8| f32::from(v) / 255.;
    Rgba {
        r: part(c.r),
        g: part(c.g),
        b: part(c.b),
        a: 1.,
    }
    .into()
}

/// The sixteen colours programs ask for by name, from the theme.
fn palette(theme: &Theme) -> Palette {
    let (text, background) = (to_rgb(theme.foreground), to_rgb(theme.background));
    let (red, green) = (to_rgb(theme.red), to_rgb(theme.green));
    let (yellow, blue) = (to_rgb(theme.yellow), to_rgb(theme.blue));
    let magenta = to_rgb(theme.magenta);
    // The themes' own cyan is their blue.
    let cyan = mix(blue, green, 0.5);
    let bright = |c| mix(c, text, 0.25);
    let (black, white, brightest) = if theme.mode.is_dark() {
        (
            mix(background, text, 0.12),
            mix(text, background, 0.2),
            text,
        )
    } else {
        (text, mix(background, text, 0.15), rgb(255, 255, 255))
    };
    Palette {
        named: [
            black,
            red,
            green,
            yellow,
            blue,
            magenta,
            cyan,
            white,
            to_rgb(theme.muted_foreground),
            bright(red),
            bright(green),
            bright(yellow),
            bright(blue),
            bright(magenta),
            bright(cyan),
            brightest,
        ],
        text,
        background,
        cursor: text,
    }
}

/// One frame, ready to draw.
struct Frame {
    screen: Screen,
    laid: Laid,
    font: Font,
    size: Pixels,
    marked: String,
    focused: bool,
    selection: Hsla,
    thumb: Hsla,
}

fn mono(theme: &Theme) -> Font {
    Font {
        family: theme.mono_font_family.clone(),
        // A ligature would draw two characters as one: every character keeps its own cell.
        features: FontFeatures::disable_ligatures(),
        fallbacks: None,
        weight: FontWeight::NORMAL,
        style: FontStyle::Normal,
    }
}

/// One cell, on whole device pixels so neighbouring patches meet without a seam.
fn cell(font: &Font, size: Pixels, window: &Window) -> Size<Pixels> {
    let text = window.text_system();
    let id = text.resolve_font(font);
    let scale = window.scale_factor();
    let whole = |v: Pixels| Pixels::from((f32::from(v) * scale).round().max(1.) / scale);
    let width = text.em_advance(id, size).unwrap_or(size * 0.6);
    let height = text.ascent(id, size) + text.descent(id, size).abs();
    gpui_kit::size(whole(width), whole(height * 1.1))
}

impl TerminalView {
    /// Fits the shell to where it is drawn (starting it the first time) and reads its screen.
    fn lay_out(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Frame> {
        let theme = cx.theme();
        let (font, size) = (mono(theme), window.rem_size() * FONT);
        let (selection, thumb) = (theme.selection, theme.scrollbar_thumb);
        let palette = palette(theme);
        let cell = cell(&font, size, window);
        let cells = Cells::fitting(
            bounds.size.width.into(),
            bounds.size.height.into(),
            cell.width.into(),
            cell.height.into(),
        );
        if let State::Waiting(begin) = &mut self.state
            && let Some(begin) = begin.take()
        {
            self.start(begin, cells, palette, cx);
            return None;
        }
        let State::Running(session) = &mut self.state else {
            return None;
        };
        session.resize(cells);
        let screen = session.screen(&palette);
        let laid = Laid {
            bounds,
            cell,
            cursor: screen.cursor.as_ref().map(|c| (c.row, c.col)),
        };
        let over = session.ended();
        self.laid = Some(laid);
        Some(Frame {
            screen,
            laid,
            font,
            size,
            marked: self.marked.clone(),
            focused: !over && self.focus.is_focused(window) && window.is_window_active(),
            selection,
            thumb,
        })
    }
}

impl Frame {
    fn cells(&self, row: usize, col: usize, cells: usize) -> Bounds<Pixels> {
        let cell = self.laid.cell;
        let at = point(cell.width * col as f32, cell.height * row as f32);
        Bounds::new(
            self.laid.bounds.origin + at,
            gpui_kit::size(cell.width * cells as f32, cell.height),
        )
    }

    fn write(&self, piece: &Piece, window: &mut Window, cx: &mut App) {
        let (text, look) = (&piece.text, piece.style);
        let mut font = self.font.clone();
        if look.bold {
            font.weight = FontWeight::BOLD;
        }
        if look.italic {
            font.style = FontStyle::Italic;
        }
        let run = TextRun {
            len: text.len(),
            font,
            color: colour(look.colour),
            background_color: None,
            underline: look.underline.then(|| UnderlineStyle {
                thickness: px(1.),
                color: None,
                wavy: look.wavy,
            }),
            strikethrough: look.strike.then(|| StrikethroughStyle {
                thickness: px(1.),
                color: None,
            }),
        };
        // One cell per character; a wide or marked character is a piece of its own.
        let even = (text.chars().count() == piece.cells).then_some(self.laid.cell.width);
        let line = window
            .text_system()
            .shape_line(text.clone().into(), self.size, &[run], even);
        let area = self.cells(piece.row, piece.col, piece.cells);
        // Text that cannot be drawn (a broken font) is left out rather than stopping the app.
        let _ = line.paint(
            area.origin,
            area.size.height,
            TextAlign::Left,
            None,
            window,
            cx,
        );
    }

    fn cursor(&self, c: &Cursor, window: &mut Window, cx: &mut App) {
        let whole = self.cells(c.row, c.col, c.cells);
        let ink = colour(c.colour);
        let thin = px(2.).min(whole.size.width);
        if !self.focused || c.shape == CursorShape::HollowBlock {
            window.paint_quad(outline(whole, ink, BorderStyle::Solid));
            return;
        }
        match c.shape {
            CursorShape::Beam => {
                let bar = Bounds::new(whole.origin, gpui_kit::size(thin, whole.size.height));
                window.paint_quad(fill(bar, ink));
            }
            CursorShape::Underline => {
                let top = point(whole.left(), whole.bottom() - thin);
                let bar = Bounds::new(top, gpui_kit::size(whole.size.width, thin));
                window.paint_quad(fill(bar, ink));
            }
            _ => {
                window.paint_quad(fill(whole, ink));
                if !c.under.trim().is_empty() {
                    let under = plain(c, c.under.clone(), c.cells, self.screen.background);
                    self.write(&under, window, cx);
                }
            }
        }
    }

    /// Text an input method is still composing, underlined at the cursor.
    fn composing(&self, c: &Cursor, window: &mut Window, cx: &mut App) {
        let wide = unicode_width::UnicodeWidthStr::width(self.marked.as_str()).max(1);
        let mut piece = plain(c, self.marked.clone(), wide, c.colour);
        piece.style.underline = true;
        let behind = self.cells(c.row, c.col, wide);
        window.paint_quad(fill(behind, colour(self.screen.background)));
        self.write(&piece, window, cx);
    }

    /// How far up the kept lines the screen is, while it is not at the newest.
    fn scroll_mark(&self, window: &mut Window) {
        let screen = &self.screen;
        if screen.scrolled == 0 {
            return;
        }
        let area = self.laid.bounds;
        let rows = area.size.height / self.laid.cell.height;
        let height = area.size.height * (rows / (screen.kept as f32 + rows));
        let height = height.max(px(THUMB.1));
        let part = screen.kept.saturating_sub(screen.scrolled) as f32 / screen.kept.max(1) as f32;
        let top = area.top() + (area.size.height - height) * part;
        let mark = Bounds::new(
            point(area.right() - px(THUMB.0), top),
            gpui_kit::size(px(THUMB.0), height),
        );
        window.paint_quad(fill(mark, self.thumb));
    }

    fn paint(&self, window: &mut Window, cx: &mut App) {
        for p in &self.screen.patches {
            window.paint_quad(fill(self.cells(p.row, p.col, p.cells), colour(p.colour)));
        }
        for &(row, col, cells) in &self.screen.selected {
            window.paint_quad(fill(self.cells(row, col, cells), self.selection));
        }
        for piece in &self.screen.pieces {
            self.write(piece, window, cx);
        }
        match &self.screen.cursor {
            Some(c) if !self.marked.is_empty() => self.composing(c, window, cx),
            Some(c) => self.cursor(c, window, cx),
            None => {}
        }
        self.scroll_mark(window);
    }
}

/// Unstyled text at the cursor.
fn plain(at: &Cursor, text: String, cells: usize, ink: Rgb) -> Piece {
    Piece {
        row: at.row,
        col: at.col,
        cells,
        text,
        style: Look {
            colour: ink,
            bold: false,
            italic: false,
            underline: false,
            wavy: false,
            strike: false,
        },
    }
}

/// Follows a drag that began in the terminal wherever the pointer goes.
fn follow_the_mouse(view: &Entity<TerminalView>, window: &mut Window) {
    let v = view.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble {
            v.update(cx, |this, cx| this.moved(e, cx));
        }
    });
    let v = view.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture {
            v.update(cx, |this, _| this.released(e));
        }
    });
}

impl Render for TerminalView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (view, painted) = (cx.entity(), cx.entity());
        let menu = cx.entity().downgrade();
        let focus = self.focus.clone();
        let failed = match &self.state {
            State::Failed(why) => Some(why.clone()),
            _ => None,
        };
        let cells = canvas(
            move |bounds, window, cx| view.update(cx, |this, cx| this.lay_out(bounds, window, cx)),
            move |bounds, frame, window, cx| {
                follow_the_mouse(&painted, window);
                let input = ElementInputHandler::new(bounds, painted);
                window.handle_input(&focus, input, cx);
                if let Some(frame) = frame {
                    window.with_content_mask(Some(ContentMask { bounds }), |window| {
                        frame.paint(window, cx)
                    });
                }
            },
        )
        .size_full();
        div()
            .id("terminal-view")
            .key_context("Terminal")
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .px_2()
            .py_1()
            .map(|d| match self.pointer.on_link {
                true => d.cursor_pointer(),
                false => d.cursor_text(),
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::pressed))
            .on_scroll(cx.listener(|this, e, _, cx| this.wheel(e, cx)))
            .map(|d| match failed {
                Some(why) => d.child(crate::ui::pattern::error(why, cx)),
                None => d.child(cells),
            })
            .context_menu(crate::ui::menus::full(move |popup, _, cx| {
                let selected = menu
                    .upgrade()
                    .is_some_and(|v| v.read(cx).session().is_some_and(|s| s.selected().is_some()));
                let item = |label, f: fn(&mut TerminalView, &mut Context<TerminalView>)| {
                    let menu = menu.clone();
                    crate::ui::menus::item(label).on_click(move |_, window, cx| {
                        let _ = menu.update(cx, |this, cx| {
                            window.focus(&this.focus, cx);
                            f(this, cx);
                        });
                    })
                };
                popup
                    .item(item(s::TERM_COPY, TerminalView::copy).disabled(!selected))
                    .item(item(s::TERM_PASTE, TerminalView::paste))
                    .item(item(s::TERM_SELECT_ALL, TerminalView::select_all))
            }))
    }
}
