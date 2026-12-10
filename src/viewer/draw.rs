//! Turns the pins, the cursor, the scroll offset and the pane size into the
//! rows to show. Pure: no terminal, so tests check the exact rows.

use super::blocks::{self, Block};
use super::table;
use super::wrap;
use crate::store::Pin;

/// Columns of the check box column in front of the text of a pin.
const CHECK_BOX_WIDTH: usize = 4;

/// The column of the cursor bar: the last column of the check box area, which
/// is a space on every row of a pin.
const CURSOR_BAR_COLUMN: usize = CHECK_BOX_WIDTH - 1;

/// The parts of a pin row on each side of the cursor bar column: the check
/// box area before it, and the content after it. A row that ends before the
/// column, such as an empty body row, is filled with spaces up to it.
pub fn split_at_cursor_bar(row_text: &str) -> (String, String) {
    let mut characters = row_text.chars();
    let check_box: String = characters.by_ref().take(CURSOR_BAR_COLUMN).collect();
    let content: String = characters.skip(1).collect();
    (format!("{check_box:<CURSOR_BAR_COLUMN$}"), content)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaneSize {
    pub width: u16,
    pub height: u16,
}

/// How a row looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    CheckBox { marked: bool, under_cursor: bool },
    Body { marked: bool, under_cursor: bool },
    Gap,
}

/// What a click on a row acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowTarget {
    CheckBox { pin_index: usize },
    Body { pin_index: usize },
    Gap,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub text: String,
    pub kind: RowKind,
    pub target: RowTarget,
}

/// The rows that fit in the pane, from row `scroll` down. `cursor` is a pin index.
pub fn draw(pins: &[Pin], cursor: Option<usize>, scroll: usize, size: PaneSize) -> Vec<Row> {
    layout_rows(pins, cursor, size.width)
        .into_iter()
        .skip(scroll)
        .take(usize::from(size.height))
        .collect()
}

/// All rows of the stack, before scrolling.
pub fn layout_rows(pins: &[Pin], cursor: Option<usize>, width: u16) -> Vec<Row> {
    let content_width = usize::from(width).saturating_sub(CHECK_BOX_WIDTH).max(1);
    let mut rows = Vec::new();
    for (pin_index, pin) in pins.iter().enumerate() {
        if pin_index > 0 {
            rows.push(Row {
                text: String::new(),
                kind: RowKind::Gap,
                target: RowTarget::Gap,
            });
        }
        let under_cursor = cursor == Some(pin_index);
        rows.extend(pin_rows(pin, pin_index, under_cursor, content_width));
    }
    rows
}

/// The check box row of a pin, then its body rows.
fn pin_rows(pin: &Pin, pin_index: usize, under_cursor: bool, content_width: usize) -> Vec<Row> {
    let marked = pin.marked;
    let check_box = if marked { "[x] " } else { "[ ] " };
    text_rows(pin, content_width)
        .into_iter()
        .enumerate()
        .map(|(row_index, text)| {
            if row_index == 0 {
                Row {
                    text: trimmed_row(check_box, &text),
                    kind: RowKind::CheckBox {
                        marked,
                        under_cursor,
                    },
                    target: RowTarget::CheckBox { pin_index },
                }
            } else {
                Row {
                    text: trimmed_row("    ", &text),
                    kind: RowKind::Body {
                        marked,
                        under_cursor,
                    },
                    target: RowTarget::Body { pin_index },
                }
            }
        })
        .collect()
}

/// The text rows of a pin, block after block. A pin with no lines has one
/// empty row, so it keeps its check box.
fn text_rows(pin: &Pin, content_width: usize) -> Vec<String> {
    if pin.lines.is_empty() {
        return vec![String::new()];
    }
    blocks::blocks(&pin.lines)
        .iter()
        .flat_map(|block| block_rows(block, content_width))
        .collect()
}

/// The text rows of one block for a content width.
fn block_rows(block: &Block, width: usize) -> Vec<String> {
    match block {
        Block::Paragraph {
            indent,
            hanging,
            text,
        } => {
            let wrap_width = width.saturating_sub(indent + hanging).max(1);
            wrap::wrap_words(text, wrap_width)
                .into_iter()
                .enumerate()
                .map(|(row_index, row)| {
                    let lead = if row_index == 0 {
                        *indent
                    } else {
                        indent + hanging
                    };
                    format!("{}{row}", " ".repeat(lead))
                })
                .collect()
        }
        Block::Table(table) => table::fit(table, width),
        Block::Empty => vec![String::new()],
    }
}

/// `lead` and `text` with no spaces at the end, so an empty row is `""`.
fn trimmed_row(lead: &str, text: &str) -> String {
    format!("{lead}{text}").trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Pin;

    fn pin(id: u64, lines: &[&str], marked: bool) -> Pin {
        Pin {
            id,
            created_at: "2026-12-08T10:15:00Z".into(),
            source_pane_id: None,
            lines: lines.iter().map(|text| (*text).to_string()).collect(),
            marked,
        }
    }

    fn size(width: u16, height: u16) -> PaneSize {
        PaneSize { width, height }
    }

    fn texts(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|row| row.text.as_str()).collect()
    }

    /// The rows of one unmarked pin with no cursor, in a tall pane.
    fn rows_of(lines: &[&str], width: u16) -> Vec<Row> {
        draw(&[pin(1, lines, false)], None, 0, size(width, 50))
    }

    #[test]
    fn pin_shows_a_check_box_row_then_body_rows() {
        let pins = [pin(1, &["alpha beta gamma"], false)];

        let rows = draw(&pins, Some(0), 0, size(14, 10));

        assert_eq!(texts(&rows), ["[ ] alpha beta", "    gamma"]);
        assert_eq!(
            rows[0].kind,
            RowKind::CheckBox {
                marked: false,
                under_cursor: true
            }
        );
        assert_eq!(
            rows[1].kind,
            RowKind::Body {
                marked: false,
                under_cursor: true
            }
        );
        assert_eq!(rows[0].target, RowTarget::CheckBox { pin_index: 0 });
        assert_eq!(rows[1].target, RowTarget::Body { pin_index: 0 });
    }

    #[test]
    fn marked_pin_shows_x_and_marks_every_row() {
        let pins = [pin(1, &["alpha beta gamma"], true)];

        let rows = draw(&pins, None, 0, size(14, 10));

        assert_eq!(texts(&rows), ["[x] alpha beta", "    gamma"]);
        assert_eq!(
            rows[0].kind,
            RowKind::CheckBox {
                marked: true,
                under_cursor: false
            }
        );
        assert_eq!(
            rows[1].kind,
            RowKind::Body {
                marked: true,
                under_cursor: false
            }
        );
    }

    #[test]
    fn pins_are_separated_by_one_gap_row_and_the_cursor_covers_one_pin() {
        let pins = [pin(1, &["a"], false), pin(2, &["b", "c"], false)];

        let rows = draw(&pins, Some(1), 0, size(20, 10));

        assert_eq!(texts(&rows), ["[ ] a", "", "[ ] b", "    c"]);
        assert_eq!(rows[1].kind, RowKind::Gap);
        assert_eq!(rows[1].target, RowTarget::Gap);
        assert_eq!(
            rows[0].kind,
            RowKind::CheckBox {
                marked: false,
                under_cursor: false
            }
        );
        assert_eq!(
            rows[2].kind,
            RowKind::CheckBox {
                marked: false,
                under_cursor: true
            }
        );
        assert_eq!(
            rows[3].kind,
            RowKind::Body {
                marked: false,
                under_cursor: true
            }
        );
        assert_eq!(rows[3].target, RowTarget::Body { pin_index: 1 });
    }

    #[test]
    fn scroll_and_height_pick_the_visible_rows() {
        let pins = [pin(1, &["a"], false), pin(2, &["b", "c"], false)];

        assert_eq!(texts(&draw(&pins, None, 1, size(20, 2))), ["", "[ ] b"]);
        assert_eq!(
            texts(&draw(&pins, None, 0, size(20, 3))),
            ["[ ] a", "", "[ ] b"]
        );
    }

    #[test]
    fn paragraph_indent_and_list_hang_are_kept() {
        assert_eq!(
            texts(&rows_of(&["Steps:", "- install the plugin now"], 18)),
            [
                "[ ] Steps:",
                "    - install",
                "      the plugin",
                "      now"
            ]
        );
        assert_eq!(
            texts(&rows_of(
                &["error: one", "    at main.rs:4", "error: two"],
                30
            )),
            ["[ ] error: one", "        at main.rs:4", "    error: two"]
        );
    }

    #[test]
    fn table_block_is_drawn_again_under_the_check_box_column() {
        let rows = rows_of(&["┌───┬───┐", "│ a │ b │", "└───┴───┘"], 20);

        assert_eq!(
            texts(&rows),
            ["[ ] ┌───┬───┐", "    │ a │ b │", "    └───┴───┘"]
        );
    }

    #[test]
    fn empty_rows_empty_pins_and_tiny_panes_give_sensible_rows() {
        // An empty line inside a pin is an empty row, trimmed to nothing.
        assert_eq!(texts(&rows_of(&["a", "", "b"], 20)), ["[ ] a", "", "    b"]);

        // A pin with no lines keeps its check box.
        let rows = rows_of(&[], 20);
        assert_eq!(texts(&rows), ["[ ]"]);
        assert_eq!(rows[0].target, RowTarget::CheckBox { pin_index: 0 });

        // No pins give no rows; height 0 shows no rows.
        assert!(draw(&[], None, 0, size(20, 10)).is_empty());
        assert!(draw(&[pin(1, &["a"], false)], None, 0, size(20, 0)).is_empty());

        // Width 0 gives a content width of 1 column.
        assert_eq!(texts(&rows_of(&["ab"], 0)), ["[ ] a", "    b"]);
    }

    #[test]
    fn cursor_bar_column_splits_a_check_box_row_a_body_row_and_an_empty_row() {
        assert_eq!(
            split_at_cursor_bar("[ ] alpha"),
            ("[ ]".to_string(), "alpha".to_string())
        );
        assert_eq!(
            split_at_cursor_bar("    beta"),
            ("   ".to_string(), "beta".to_string())
        );
        assert_eq!(split_at_cursor_bar(""), ("   ".to_string(), String::new()));
    }
}
