//! Pure grouping of the stored lines of a pin into paragraphs, tables and
//! empty lines.

use super::table::{self, Table};
use super::wrap::display_width;

/// A pin with no line wider than this was not wrapped by its source pane.
pub const MIN_WRAPPED_WIDTH: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// `indent`: spaces before the first row. `hanging`: extra columns for the
    /// next rows, the width of a list marker and its spaces. `text` starts
    /// with the marker.
    Paragraph {
        indent: usize,
        hanging: usize,
        text: String,
    },
    Table(Table),
    Empty,
}

pub fn blocks(lines: &[String]) -> Vec<Block> {
    let widest_line = lines
        .iter()
        .map(|line| display_width(line))
        .max()
        .unwrap_or(0);
    let common = common_indent(lines);
    let lines_without_common_indent: Vec<&str> = lines
        .iter()
        .map(|line| remove_leading_spaces(line, common))
        .collect();

    let mut result: Vec<Block> = Vec::new();
    let mut open_paragraph: Option<Block> = None;
    let mut index = 0;
    while index < lines_without_common_indent.len() {
        let line = lines_without_common_indent[index];
        let indent = leading_spaces(line);
        let text = &line[indent..];

        if text.is_empty() {
            close_paragraph(&mut open_paragraph, &mut result);
            result.push(Block::Empty);
            index += 1;
        } else if is_table_line(text) {
            close_paragraph(&mut open_paragraph, &mut result);
            let run_length = lines_without_common_indent[index..]
                .iter()
                .take_while(|next| is_table_line(next.trim_start_matches(' ')))
                .count();
            let table_end = index + run_length;
            result.extend(table_run_blocks(
                &lines_without_common_indent[index..table_end],
            ));
            index = table_end;
        } else if let Some(hanging) = list_marker_width(text) {
            close_paragraph(&mut open_paragraph, &mut result);
            open_paragraph = Some(Block::Paragraph {
                indent,
                hanging,
                text: text.to_string(),
            });
            index += 1;
        } else {
            let line_before = index.checked_sub(1).map(|before| lines[before].as_str());
            if !try_join(
                open_paragraph.as_mut(),
                indent,
                text,
                line_before,
                widest_line,
            ) {
                close_paragraph(&mut open_paragraph, &mut result);
                open_paragraph = Some(plain_paragraph(indent, text));
            }
            index += 1;
        }
    }
    close_paragraph(&mut open_paragraph, &mut result);
    result
}

fn plain_paragraph(indent: usize, text: &str) -> Block {
    Block::Paragraph {
        indent,
        hanging: 0,
        text: text.to_string(),
    }
}

fn close_paragraph(open_paragraph: &mut Option<Block>, result: &mut Vec<Block>) {
    result.extend(open_paragraph.take());
}

/// One table when `run` (table lines, with their leading spaces) parses as
/// one. Else one plain paragraph per line, and none of them joins another.
fn table_run_blocks(run: &[&str]) -> Vec<Block> {
    let run_without_indent: Vec<&str> = run
        .iter()
        .map(|table_line| table_line.trim_start_matches(' '))
        .collect();
    match table::parse(&run_without_indent) {
        Some(parsed) => vec![Block::Table(parsed)],
        None => run
            .iter()
            .map(|table_line| {
                plain_paragraph(
                    leading_spaces(table_line),
                    table_line.trim_start_matches(' '),
                )
            })
            .collect(),
    }
}

/// Appends the text line B (`text`, at `indent`) to `open_paragraph` and
/// returns true when the source pane wrapped between `line_before` and B.
/// `line_before` is the stored line just before B, if there is one.
fn try_join(
    open_paragraph: Option<&mut Block>,
    indent: usize,
    text: &str,
    line_before: Option<&str>,
    widest_line: usize,
) -> bool {
    let (
        Some(Block::Paragraph {
            indent: open_indent,
            hanging: open_hanging,
            text: open_text,
        }),
        Some(line_before),
    ) = (open_paragraph, line_before)
    else {
        return false;
    };
    let first_word = text.split(' ').next().unwrap_or("");
    let continues_indent = *open_indent + *open_hanging == indent;
    let wide_enough_to_be_wrapped = widest_line >= MIN_WRAPPED_WIDTH;
    let line_before_was_full =
        display_width(line_before) + 1 + display_width(first_word) > widest_line;
    if continues_indent && wide_enough_to_be_wrapped && line_before_was_full {
        open_text.push(' ');
        open_text.push_str(text);
        true
    } else {
        false
    }
}

/// The smallest indent of the non-empty lines 2 to n. Line 1 does not count,
/// because a mouse selection can start in the middle of a line.
fn common_indent(lines: &[String]) -> usize {
    lines
        .iter()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| leading_spaces(line))
        .min()
        .unwrap_or(0)
}

fn leading_spaces(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

fn remove_leading_spaces(line: &str, count: usize) -> &str {
    &line[count.min(leading_spaces(line))..]
}

/// `text` has no leading spaces.
fn is_table_line(text: &str) -> bool {
    text.starts_with(['┌', '├', '│', '└'])
}

/// The columns of the marker and the spaces after it, when `text` (without
/// leading spaces) starts a list item.
fn list_marker_width(text: &str) -> Option<usize> {
    let digit_count = text.bytes().take_while(u8::is_ascii_digit).count();
    let marker_length = if digit_count > 0 {
        match text[digit_count..].chars().next() {
            Some('.' | ')') => digit_count + 1,
            _ => return None,
        }
    } else {
        match text.chars().next() {
            Some(bullet @ ('-' | '*' | '•')) => bullet.len_utf8(),
            _ => return None,
        }
    };
    let (marker, after_marker) = text.split_at(marker_length);
    let space_count = leading_spaces(after_marker);
    (space_count > 0).then(|| display_width(marker) + space_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|line| line.to_string()).collect()
    }

    fn paragraph(indent: usize, hanging: usize, text: &str) -> Block {
        Block::Paragraph {
            indent,
            hanging,
            text: text.to_string(),
        }
    }

    #[test]
    fn prose_heading_table_and_list_give_their_blocks() {
        let lines = owned(&[
            "The setup is complete: the plugin is linked, the three keys are in",
            "the configuration, and Herdr applied the reload with no",
            "diagnostics.",
            "",
            "Report",
            "Status of each part",
            "┌──────┬───────┐",
            "│ Item │ Value │",
            "├──────┼───────┤",
            "│ a    │ 1     │",
            "└──────┴───────┘",
            "",
            "- first item that is long enough to wrap in the source pane at",
            "  sixty columns",
            "- second item",
        ]);
        assert_eq!(
            blocks(&lines),
            vec![
                paragraph(
                    0,
                    0,
                    "The setup is complete: the plugin is linked, the three keys are in the configuration, and Herdr applied the reload with no diagnostics."
                ),
                Block::Empty,
                paragraph(0, 0, "Report"),
                paragraph(0, 0, "Status of each part"),
                Block::Table(Table {
                    rows: vec![
                        vec!["Item".to_string(), "Value".to_string()],
                        vec!["a".to_string(), "1".to_string()],
                    ],
                    separators: vec![0],
                }),
                Block::Empty,
                paragraph(
                    0,
                    2,
                    "- first item that is long enough to wrap in the source pane at sixty columns"
                ),
                paragraph(0, 2, "- second item"),
            ]
        );
    }

    #[test]
    fn short_lines_are_not_joined_and_keep_their_indent() {
        let lines = owned(&["error: one", "    at main.rs:4", "error: two"]);
        assert_eq!(
            blocks(&lines),
            vec![
                paragraph(0, 0, "error: one"),
                paragraph(4, 0, "at main.rs:4"),
                paragraph(0, 0, "error: two"),
            ]
        );
    }

    #[test]
    fn selection_that_starts_in_the_middle_of_a_line_takes_the_indent_of_the_others() {
        let lines = owned(&["complete:", "  1. install it", "  2. link it"]);
        assert_eq!(
            blocks(&lines),
            vec![
                paragraph(0, 0, "complete:"),
                paragraph(0, 3, "1. install it"),
                paragraph(0, 3, "2. link it"),
            ]
        );
    }

    #[test]
    fn table_lines_that_are_not_one_table_stay_plain_lines() {
        let lines = owned(&["┌───┬───┐", "│ a │ b │", "│ c │", "└───┴───┘"]);
        assert_eq!(
            blocks(&lines),
            vec![
                paragraph(0, 0, "┌───┬───┐"),
                paragraph(0, 0, "│ a │ b │"),
                paragraph(0, 0, "│ c │"),
                paragraph(0, 0, "└───┴───┘"),
            ]
        );
    }

    /// 66 columns, so `W` is 66 and a join is possible.
    const WIDE_LINE: &str = "The setup is complete: the plugin is linked, the three keys are in";
    /// 62 columns.
    const WIDE_ITEM: &str = "- first item that is long enough to wrap in the source pane at";

    #[test]
    fn line_after_a_short_line_does_not_join() {
        // "short line" joins the full wide line; "next words" follows a short line.
        let lines = owned(&[WIDE_LINE, "short line", "next words"]);
        assert_eq!(
            blocks(&lines),
            vec![
                paragraph(0, 0, &format!("{WIDE_LINE} short line")),
                paragraph(0, 0, "next words"),
            ]
        );
    }

    #[test]
    fn continuation_joins_only_at_indent_plus_hanging() {
        // The item has indent 0 and hanging 2, so only indent 2 continues it.
        let cases = [
            ("  sixty columns", true),
            (" sixty columns", false),
            ("   sixty columns", false),
        ];
        for (continuation, joins) in cases {
            let lines = owned(&[WIDE_ITEM, continuation, "- second"]);
            let expected_first = if joins {
                vec![paragraph(0, 2, &format!("{WIDE_ITEM} sixty columns"))]
            } else {
                vec![
                    paragraph(0, 2, WIDE_ITEM),
                    paragraph(
                        continuation.len() - "sixty columns".len(),
                        0,
                        "sixty columns",
                    ),
                ]
            };
            let mut expected = expected_first;
            expected.push(paragraph(0, 2, "- second"));
            assert_eq!(blocks(&lines), expected, "continuation {continuation:?}");
        }
    }

    #[test]
    fn text_after_an_empty_line_does_not_join() {
        let lines = owned(&[WIDE_LINE, "", "continues here"]);
        assert_eq!(
            blocks(&lines),
            vec![
                paragraph(0, 0, WIDE_LINE),
                Block::Empty,
                paragraph(0, 0, "continues here"),
            ]
        );
    }

    #[test]
    fn text_after_a_rejected_table_run_does_not_join() {
        // The run is not one table, and its last line is full (66 columns),
        // so only the table rule keeps "tail" apart.
        let last_run_line = format!("└{}", "─".repeat(65));
        let lines = owned(&["┌───┬───┐", "│ a │ b │", "│ c │", &last_run_line, "tail"]);
        assert_eq!(
            blocks(&lines),
            vec![
                paragraph(0, 0, "┌───┬───┐"),
                paragraph(0, 0, "│ a │ b │"),
                paragraph(0, 0, "│ c │"),
                paragraph(0, 0, &last_run_line),
                paragraph(0, 0, "tail"),
            ]
        );
    }

    #[test]
    fn list_marker_needs_a_space_after_it_and_sets_the_hanging_width() {
        let cases = [
            ("10) a", paragraph(0, 4, "10) a")),
            ("• x", paragraph(0, 2, "• x")),
            ("-flag", paragraph(0, 0, "-flag")),
            ("1.", paragraph(0, 0, "1.")),
        ];
        for (line, expected) in cases {
            assert_eq!(blocks(&owned(&[line])), vec![expected], "line {line:?}");
        }
    }
}
