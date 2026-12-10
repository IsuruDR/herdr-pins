//! Raw mode, the alternate screen, mouse capture, and drawing rows. The
//! terminal is restored when `Screen` drops, also after a panic.

use super::draw::{self, PaneSize, RowKind};
use super::state::ViewerState;
use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use crossterm::style::{Attribute, Color, Print, SetAttribute, SetForegroundColor};
use crossterm::terminal::{self, ClearType};
use crossterm::{cursor, execute, queue};
use std::io::{self, Stdout, Write};

/// The bar beside each row of the pin under the cursor: a thin block in a
/// base colour, which the terminal theme sets.
const CURSOR_BAR: &str = "\u{258e}";
const CURSOR_BAR_COLOR: Color = Color::Blue;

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

    pub fn size(&self) -> io::Result<PaneSize> {
        let (width, height) = terminal::size()?;
        Ok(PaneSize { width, height })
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
            let mut text = row.text.clone();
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
                        let (check_box, content) = draw::split_at_cursor_bar(&text);
                        queue!(
                            self.out,
                            Print(check_box),
                            SetForegroundColor(CURSOR_BAR_COLOR),
                            Print(CURSOR_BAR),
                            SetForegroundColor(Color::Reset)
                        )?;
                        text = content;
                    }
                }
                RowKind::Gap => {}
            }
            queue!(self.out, Print(text), SetAttribute(Attribute::Reset))?;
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
