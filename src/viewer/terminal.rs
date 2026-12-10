//! Raw mode, the alternate screen, mouse capture, and drawing rows. The
//! terminal is restored when `Screen` drops, also after a panic.

use super::draw::{PaneSize, RowKind};
use super::state::ViewerState;
use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use crossterm::style::{Attribute, Color, Print, SetAttribute, SetForegroundColor};
use crossterm::terminal::{self, ClearType};
use crossterm::{cursor, execute, queue};
use std::io::{self, Stdout, Write};

/// The bar at the left of each row of the pin under the cursor: a thin block
/// in a base colour, which the terminal theme sets. Yellow, because pane
/// borders are often blue or grey and the bar must not look like one.
const CURSOR_BAR: &str = "\u{258e}";
const CURSOR_BAR_COLOR: Color = Color::DarkYellow;

/// Columns at the left edge of the pane that hold the cursor bar. The rows
/// of the pins start after them.
const CURSOR_BAR_WIDTH: u16 = 1;

/// The part of a pane of this size that shows the rows of the pins: the pane
/// without the cursor bar columns.
pub fn rows_area(pane_width: u16, pane_height: u16) -> PaneSize {
    PaneSize {
        width: pane_width.saturating_sub(CURSOR_BAR_WIDTH),
        height: pane_height,
    }
}

pub struct Screen {
    out: Stdout,
}

impl Screen {
    pub fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let mut out = io::stdout();
        execute!(
            out,
            terminal::EnterAlternateScreen,
            cursor::Hide,
            terminal::DisableLineWrap,
            EnableMouseCapture
        )?;
        Ok(Self { out })
    }

    /// The size of the rows area of the pane.
    pub fn size(&self) -> io::Result<PaneSize> {
        let (width, height) = terminal::size()?;
        Ok(rows_area(width, height))
    }

    pub fn render(&mut self, state: &ViewerState) -> io::Result<()> {
        let rows = state.visible_rows();
        let size = state.size();
        for y in 0..size.height {
            queue!(
                self.out,
                cursor::MoveTo(0, y),
                terminal::Clear(ClearType::CurrentLine)
            )?;
            let Some(row) = rows.get(usize::from(y)) else {
                continue;
            };
            match row.kind {
                RowKind::CheckBox {
                    marked,
                    under_cursor,
                }
                | RowKind::Body {
                    marked,
                    under_cursor,
                } => {
                    if marked {
                        queue!(self.out, SetAttribute(Attribute::Dim))?;
                    }
                    if under_cursor {
                        queue!(
                            self.out,
                            SetForegroundColor(CURSOR_BAR_COLOR),
                            Print(CURSOR_BAR),
                            SetForegroundColor(Color::Reset)
                        )?;
                    }
                }
                RowKind::Gap => {}
                RowKind::Prompt => queue!(self.out, SetAttribute(Attribute::Bold))?,
                RowKind::Hint => queue!(self.out, SetAttribute(Attribute::Dim))?,
            }
            queue!(
                self.out,
                cursor::MoveTo(CURSOR_BAR_WIDTH, y),
                Print(&row.text),
                SetAttribute(Attribute::Reset)
            )?;
        }
        self.out.flush()
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        // Best effort: the process is about to exit, and there is no one to tell.
        let _ = execute!(
            self.out,
            DisableMouseCapture,
            terminal::EnableLineWrap,
            cursor::Show,
            terminal::LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}
