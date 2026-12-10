//! Raw mode, the alternate screen, mouse capture, and drawing rows. The
//! terminal is restored when `Screen` drops, also after a panic.

use super::draw::{PaneSize, RowKind};
use super::state::ViewerState;
use super::wrap;
use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use crossterm::style::{Attribute, Color, Print, SetAttribute, SetBackgroundColor};
use crossterm::terminal::{self, ClearType};
use crossterm::{cursor, execute, queue};
use std::io::{self, Stdout, Write};

/// The background of the pin under the cursor: "bright black" of the 16 base
/// colours, which the terminal theme sets, so it is a muted grey in a dark
/// theme and in a light theme.
const CURSOR_BACKGROUND: Color = Color::DarkGrey;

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
                        queue!(self.out, SetBackgroundColor(CURSOR_BACKGROUND))?;
                        text = wrap::pad_to_width(&text, usize::from(size.width));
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
