//! Turns the pins, the cursor, the scroll offset and the pane size into the
//! rows to show. Pure: no terminal, so tests check the exact rows.

use crate::store::Pin;

/// Width of the `[x] ` and `[ ] ` prefix.
const PREFIX_WIDTH: usize = 4;

/// A line of a pin: the place of the cursor and the target of a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinePos {
    pub pin_index: usize,
    pub line_index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaneSize {
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Header,
    Line { marked: bool, under_cursor: bool },
}

/// What a row shows, so a click can find its line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowTarget {
    Header { pin_index: usize },
    Line(LinePos),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub text: String,
    pub kind: RowKind,
    pub target: RowTarget,
}

/// The rows that fit in the pane, from row `scroll` down.
pub fn draw(pins: &[Pin], cursor: Option<LinePos>, scroll: usize, size: PaneSize) -> Vec<Row> {
    layout_rows(pins, cursor, size.width)
        .into_iter()
        .skip(scroll)
        .take(usize::from(size.height))
        .collect()
}

/// All rows of the stack, before scrolling: a header for each pin, then its
/// lines. A line longer than the pane continues on the next rows, indented.
pub fn layout_rows(pins: &[Pin], cursor: Option<LinePos>, width: u16) -> Vec<Row> {
    let width = usize::from(width);
    let mut rows = Vec::new();
    for (pin_index, pin) in pins.iter().enumerate() {
        rows.push(Row {
            text: header_text(pin, width),
            kind: RowKind::Header,
            target: RowTarget::Header { pin_index },
        });
        for (line_index, line) in pin.lines.iter().enumerate() {
            let position = LinePos {
                pin_index,
                line_index,
            };
            let kind = RowKind::Line {
                marked: line.marked,
                under_cursor: cursor == Some(position),
            };
            let prefix = if line.marked { "[x] " } else { "[ ] " };
            for text in wrap(prefix, &line.text, width) {
                rows.push(Row {
                    text,
                    kind,
                    target: RowTarget::Line(position),
                });
            }
        }
    }
    rows
}

/// `PIN 1` on the left and `marked/total` on the right.
fn header_text(pin: &Pin, width: usize) -> String {
    let marked = pin.lines.iter().filter(|line| line.marked).count();
    let left = format!("PIN {}", pin.id);
    let right = format!("{marked}/{}", pin.lines.len());
    let used = left.chars().count() + right.chars().count();
    if used < width {
        format!("{left}{}{right}", " ".repeat(width - used))
    } else {
        truncate(&format!("{left} {right}"), width)
    }
}

/// The prefix and the text, cut into rows of `width` characters. Rows after
/// the first start with spaces in place of the prefix. A pane too narrow for
/// the prefix gets one cut row.
fn wrap(prefix: &str, text: &str, width: usize) -> Vec<String> {
    if width <= PREFIX_WIDTH {
        return vec![truncate(&format!("{prefix}{text}"), width)];
    }
    let characters: Vec<char> = text.chars().collect();
    if characters.is_empty() {
        return vec![prefix.trim_end().to_string()];
    }
    characters
        .chunks(width - PREFIX_WIDTH)
        .enumerate()
        .map(|(index, chunk)| {
            let lead = if index == 0 { prefix } else { "    " };
            format!("{lead}{}", chunk.iter().collect::<String>())
        })
        .collect()
}

fn truncate(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Pin, PinLine};

    fn pin(id: u64, lines: &[(&str, bool)]) -> Pin {
        Pin {
            id,
            created_at: "2026-12-08T10:15:00Z".into(),
            source_pane_id: None,
            lines: lines
                .iter()
                .map(|(text, marked)| PinLine {
                    text: (*text).to_string(),
                    marked: *marked,
                })
                .collect(),
        }
    }

    fn size(width: u16, height: u16) -> PaneSize {
        PaneSize { width, height }
    }

    fn texts(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|row| row.text.as_str()).collect()
    }

    const FIRST_LINE: LinePos = LinePos {
        pin_index: 0,
        line_index: 0,
    };

    #[test]
    fn one_pin_shows_a_header_and_its_lines() {
        let pins = [pin(1, &[("alpha", false), ("beta", false)])];

        let rows = draw(&pins, Some(FIRST_LINE), 0, size(20, 10));

        assert_eq!(
            texts(&rows),
            ["PIN 1            0/2", "[ ] alpha", "[ ] beta"]
        );
        assert_eq!(rows[0].kind, RowKind::Header);
        assert_eq!(
            rows[1].kind,
            RowKind::Line {
                marked: false,
                under_cursor: true
            }
        );
        assert_eq!(
            rows[2].kind,
            RowKind::Line {
                marked: false,
                under_cursor: false
            }
        );
    }

    #[test]
    fn marked_line_shows_x_and_counts_in_the_header() {
        let pins = [pin(3, &[("alpha", true), ("beta", false)])];

        let rows = draw(&pins, None, 0, size(20, 10));

        assert_eq!(
            texts(&rows),
            ["PIN 3            1/2", "[x] alpha", "[ ] beta"]
        );
        assert_eq!(
            rows[1].kind,
            RowKind::Line {
                marked: true,
                under_cursor: false
            }
        );
    }

    #[test]
    fn many_pins_stack_in_order_with_their_targets() {
        let pins = [
            pin(1, &[("a", false)]),
            pin(4, &[("b", false), ("c", false)]),
        ];

        let rows = draw(&pins, None, 0, size(12, 10));

        assert_eq!(
            texts(&rows),
            ["PIN 1    0/1", "[ ] a", "PIN 4    0/2", "[ ] b", "[ ] c"]
        );
        assert_eq!(rows[2].target, RowTarget::Header { pin_index: 1 });
        assert_eq!(
            rows[4].target,
            RowTarget::Line(LinePos {
                pin_index: 1,
                line_index: 1
            })
        );
    }

    #[test]
    fn pane_that_is_too_short_shows_only_the_first_rows() {
        let pins = [
            pin(1, &[("a", false), ("b", false)]),
            pin(2, &[("c", false)]),
        ];

        let rows = draw(&pins, None, 0, size(12, 3));

        assert_eq!(texts(&rows), ["PIN 1    0/2", "[ ] a", "[ ] b"]);
    }

    #[test]
    fn scroll_skips_the_first_rows() {
        let pins = [
            pin(1, &[("a", false), ("b", false)]),
            pin(2, &[("c", false)]),
        ];

        let rows = draw(&pins, None, 2, size(12, 10));

        assert_eq!(texts(&rows), ["[ ] b", "PIN 2    0/1", "[ ] c"]);
    }

    #[test]
    fn long_line_continues_on_indented_rows_with_the_same_target() {
        let pins = [pin(1, &[("abcdefghijkl", false)])];

        let rows = draw(&pins, None, 0, size(10, 10));

        assert_eq!(texts(&rows), ["PIN 1  0/1", "[ ] abcdef", "    ghijkl"]);
        assert_eq!(rows[1].target, rows[2].target);
    }

    #[test]
    fn very_narrow_pane_cuts_rows_to_its_width() {
        let pins = [pin(12, &[("abc", false)])];

        let rows = draw(&pins, None, 0, size(4, 10));

        assert_eq!(texts(&rows), ["PIN ", "[ ] "]);
    }

    #[test]
    fn empty_input_and_empty_pins_give_sensible_rows() {
        // An empty line shows its box with no trailing space.
        let empty_lines = [pin(1, &[("", false), ("", true)])];
        let rows = draw(&empty_lines, None, 0, size(10, 10));
        assert_eq!(texts(&rows), ["PIN 1  1/2", "[ ]", "[x]"]);

        // A pin with no lines gives its header only.
        let no_lines = [pin(7, &[])];
        let rows = draw(&no_lines, None, 0, size(10, 10));
        assert_eq!(texts(&rows), ["PIN 7  0/0"]);
        assert_eq!(rows[0].target, RowTarget::Header { pin_index: 0 });

        // No pins give no rows.
        assert!(draw(&[], None, 0, size(10, 10)).is_empty());

        // Height 0 shows no rows.
        let one_line = [pin(1, &[("abc", false)])];
        assert!(draw(&one_line, None, 0, size(10, 0)).is_empty());

        // Width 0 cuts every row to nothing but keeps the rows.
        let rows = draw(&one_line, None, 0, size(0, 10));
        assert_eq!(texts(&rows), ["", ""]);
    }

    #[test]
    fn cursor_marks_every_row_of_a_wrapped_line() {
        let pins = [pin(1, &[("abcdefghijkl", false)])];

        let rows = draw(&pins, Some(FIRST_LINE), 0, size(10, 10));

        assert_eq!(texts(&rows), ["PIN 1  0/1", "[ ] abcdef", "    ghijkl"]);
        let under_cursor = RowKind::Line {
            marked: false,
            under_cursor: true,
        };
        assert_eq!(rows[1].kind, under_cursor);
        assert_eq!(rows[2].kind, under_cursor);
    }

    #[test]
    fn header_too_wide_for_its_gap_is_cut_to_the_width() {
        let pins = [pin(12, &[("a", true)])];

        // `PIN 12` and `1/1` use 9 characters: no room for a gap.
        let exact = draw(&pins, None, 0, size(9, 10));
        let tight = draw(&pins, None, 0, size(8, 10));

        assert_eq!(exact[0].text, "PIN 12 1/");
        assert_eq!(tight[0].text, "PIN 12 1");
        assert_eq!(exact[0].kind, RowKind::Header);
    }
}
