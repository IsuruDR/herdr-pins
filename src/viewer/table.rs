//! Pure table layout: parses a table drawn with `┌ ├ │ └` and draws it again
//! for a width.

use super::wrap::{display_width, pad_to_width, wrap_words};

/// A column never shrinks below this many columns of text, unless its content is shorter.
pub const MIN_COLUMN_WIDTH: usize = 8;

/// Invariant: at least one row, and every row has the same non-zero number of cells.
/// `parse` always upholds it; `fit` panics on a table built by hand that breaks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// Cell text by row, then by column. The first row gives the headers.
    pub rows: Vec<Vec<String>>,
    /// Indexes of the rows that have a separator line below them, in order.
    pub separators: Vec<usize>,
}

/// None when the lines are not one table.
pub fn parse(lines: &[&str]) -> Option<Table> {
    let fragments_by_line: Vec<Option<Vec<String>>> =
        lines.iter().map(|line| cell_fragments(line)).collect();
    let column_count = fragments_by_line.iter().flatten().next()?.len();
    if column_count == 0 {
        return None;
    }
    if fragments_by_line
        .iter()
        .flatten()
        .any(|fragments| fragments.len() != column_count)
    {
        return None;
    }

    let first_cell_line = fragments_by_line.iter().position(Option::is_some)?;
    let last_cell_line = fragments_by_line.iter().rposition(Option::is_some)?;
    let is_inner_separator = |index: usize| {
        lines[index].starts_with('├') && index > first_cell_line && index < last_cell_line
    };
    let source_wraps_rows = (0..lines.len()).filter(|&i| is_inner_separator(i)).count() >= 2;

    let (rows, separators) = if source_wraps_rows {
        join_wrapped_rows(fragments_by_line, is_inner_separator)
    } else {
        one_row_per_line(fragments_by_line, is_inner_separator)
    };
    Some(Table { rows, separators })
}

/// Rows and separators of a table with no separator between body rows: each cell line is one row.
fn one_row_per_line(
    fragments_by_line: Vec<Option<Vec<String>>>,
    is_inner_separator: impl Fn(usize) -> bool,
) -> (Vec<Vec<String>>, Vec<usize>) {
    let mut rows = Vec::new();
    let mut separators = Vec::new();
    for (index, fragments) in fragments_by_line.into_iter().enumerate() {
        rows.extend(fragments);
        if is_inner_separator(index) {
            separators.push(rows.len() - 1);
        }
    }
    (rows, separators)
}

/// Rows and separators of a table whose source wrapped cells over several lines:
/// consecutive cell lines form one row, and a line that is not a cell line ends it.
fn join_wrapped_rows(
    fragments_by_line: Vec<Option<Vec<String>>>,
    is_inner_separator: impl Fn(usize) -> bool,
) -> (Vec<Vec<String>>, Vec<usize>) {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut separators = Vec::new();
    let mut open_row: Option<Vec<String>> = None;
    for (index, fragments) in fragments_by_line.into_iter().enumerate() {
        match (fragments, open_row.as_mut()) {
            (Some(fragments), Some(open_cells)) => join_fragments(open_cells, &fragments),
            (Some(fragments), None) => open_row = Some(fragments),
            (None, _) => rows.extend(open_row.take()),
        }
        if is_inner_separator(index) {
            separators.push(rows.len() - 1);
        }
    }
    rows.extend(open_row);
    (rows, separators)
}

/// The trimmed text between the `│` characters of a line, or None for a line that is not a cell line.
fn cell_fragments(line: &str) -> Option<Vec<String>> {
    if !line.starts_with('│') {
        return None;
    }
    let parts: Vec<&str> = line.trim_end().split('│').collect();
    let between_borders = &parts[1..parts.len() - 1];
    Some(
        between_borders
            .iter()
            .map(|part| part.trim().to_string())
            .collect(),
    )
}

/// Adds each non-empty fragment to the text of its column, with one space between.
fn join_fragments(open_cells: &mut [String], fragments: &[String]) {
    for (cell, fragment) in open_cells.iter_mut().zip(fragments) {
        if fragment.is_empty() {
            continue;
        }
        if !cell.is_empty() {
            cell.push(' ');
        }
        cell.push_str(fragment);
    }
}

/// The rows to show: the table drawn again, or records when it cannot fit.
pub fn fit(table: &Table, width: usize) -> Vec<String> {
    match column_widths(table, width) {
        Some(widths) => grid(table, &widths),
        None => records(table, width),
    }
}

/// Columns that a table takes when its columns have these content widths.
fn drawn_width(widths: &[usize]) -> usize {
    widths.iter().map(|width| width + 3).sum::<usize>() + 1
}

/// Content width of each column, or None when the columns cannot fit and records are needed.
fn column_widths(table: &Table, width: usize) -> Option<Vec<usize>> {
    let column_count = table.rows[0].len();
    let natural: Vec<usize> = (0..column_count)
        .map(|column| {
            table
                .rows
                .iter()
                .map(|row| display_width(&row[column]))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let floors: Vec<usize> = natural
        .iter()
        .map(|&width| width.min(MIN_COLUMN_WIDTH))
        .collect();
    if drawn_width(&natural) <= width {
        return Some(natural);
    }
    if drawn_width(&floors) > width {
        return None;
    }

    let mut widths = natural;
    while drawn_width(&widths) > width {
        let widest_above_floor = (0..column_count)
            .filter(|&column| widths[column] > floors[column])
            .min_by_key(|&column| std::cmp::Reverse(widths[column]))
            .expect(
                "the floors fit, so a column above its floor exists while the table is too wide",
            );
        widths[widest_above_floor] -= 1;
    }
    Some(widths)
}

/// The table drawn with box characters, one column of content per entry of `widths`.
fn grid(table: &Table, widths: &[usize]) -> Vec<String> {
    let mut drawn = vec![border('┌', '┬', '┐', widths)];
    for (index, row) in table.rows.iter().enumerate() {
        drawn.extend(cell_rows(row, widths));
        if table.separators.contains(&index) {
            drawn.push(border('├', '┼', '┤', widths));
        }
    }
    drawn.push(border('└', '┴', '┘', widths));
    drawn
}

fn border(left: char, middle: char, right: char, widths: &[usize]) -> String {
    let segments: Vec<String> = widths.iter().map(|width| "─".repeat(width + 2)).collect();
    format!("{left}{}{right}", segments.join(&middle.to_string()))
}

/// The lines of one row: as many as its tallest cell needs.
fn cell_rows(row: &[String], widths: &[usize]) -> Vec<String> {
    let wrapped_cells: Vec<Vec<String>> = row
        .iter()
        .zip(widths)
        .map(|(cell, &width)| wrap_words(cell, width))
        .collect();
    let height = wrapped_cells.iter().map(Vec::len).max().unwrap_or(1);
    (0..height)
        .map(|line| {
            let cells: Vec<String> = wrapped_cells
                .iter()
                .zip(widths)
                .map(|(wrapped, &width)| {
                    pad_to_width(wrapped.get(line).map_or("", String::as_str), width)
                })
                .collect();
            format!("│ {} │", cells.join(" │ "))
        })
        .collect()
}

/// One `Header: value` line per column for each row after the first.
fn records(table: &Table, width: usize) -> Vec<String> {
    let headers = &table.rows[0];
    if table.rows.len() == 1 {
        return headers
            .iter()
            .flat_map(|cell| wrap_words(cell, width))
            .collect();
    }
    let record_lines: Vec<Vec<String>> = table.rows[1..]
        .iter()
        .map(|row| {
            headers
                .iter()
                .zip(row)
                .flat_map(|(header, value)| {
                    wrap_words(format!("{header}: {value}").trim_end(), width)
                })
                .collect()
        })
        .collect();
    let mut lines = Vec::new();
    for (index, record) in record_lines.into_iter().enumerate() {
        if index > 0 {
            lines.push(String::new());
        }
        lines.extend(record);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> Table {
        Table {
            rows: vec![
                vec!["Item".into(), "Value".into()],
                vec!["Herdr version".into(), "0.9.5".into()],
                vec!["Repository folder".into(), "~/personal/herdr-pins".into()],
            ],
            separators: vec![0, 1],
        }
    }

    fn strings(rows: &[&str]) -> Vec<String> {
        rows.iter().map(|row| row.to_string()).collect()
    }

    fn row(cells: &[&str]) -> Vec<String> {
        strings(cells)
    }

    #[test]
    fn parse_joins_the_fragments_of_a_row_that_the_source_wrapped() {
        let table = parse(&[
            "┌────────────┬───────┐",
            "│ Item       │ Value │",
            "├────────────┼───────┤",
            "│ Repository │ ~/p   │",
            "│ folder     │       │",
            "├────────────┼───────┤",
            "│ Herdr      │ 0.9.5 │",
            "└────────────┴───────┘",
        ])
        .unwrap();
        assert_eq!(
            table.rows,
            vec![
                row(&["Item", "Value"]),
                row(&["Repository folder", "~/p"]),
                row(&["Herdr", "0.9.5"]),
            ]
        );
        assert_eq!(table.separators, vec![0, 1]);
    }

    #[test]
    fn table_without_separators_between_body_rows_keeps_one_row_per_line() {
        let drawn = [
            "┌──────┬───────┐",
            "│ Item │ Value │",
            "├──────┼───────┤",
            "│ a    │ 1     │",
            "│ b    │ 2     │",
            "└──────┴───────┘",
        ];
        let table = parse(&drawn).unwrap();
        assert_eq!(
            table.rows,
            vec![row(&["Item", "Value"]), row(&["a", "1"]), row(&["b", "2"])]
        );
        assert_eq!(table.separators, vec![0]);
        assert_eq!(fit(&table, 30), strings(&drawn));

        let headerless = parse(&["┌───┬───┐", "│ a │ 1 │", "│ b │ 2 │", "└───┴───┘"]).unwrap();
        assert_eq!(headerless.rows, vec![row(&["a", "1"]), row(&["b", "2"])]);
        assert!(headerless.separators.is_empty());
    }

    #[test]
    fn parse_refuses_lines_that_are_not_one_table() {
        let uneven = ["┌───┬───┐", "│ a │ b │", "│ c │", "└───┴───┘"];
        assert_eq!(parse(&uneven), None);
        assert_eq!(parse(&["┌───┐", "└───┘"]), None);
        assert_eq!(parse(&["│"]), None);
        assert_eq!(parse(&["│   ├── foo"]), None);
    }

    #[test]
    fn fit_uses_the_natural_widths_when_they_fit() {
        assert_eq!(
            fit(&report(), 50),
            strings(&[
                "┌───────────────────┬───────────────────────┐",
                "│ Item              │ Value                 │",
                "├───────────────────┼───────────────────────┤",
                "│ Herdr version     │ 0.9.5                 │",
                "├───────────────────┼───────────────────────┤",
                "│ Repository folder │ ~/personal/herdr-pins │",
                "└───────────────────┴───────────────────────┘",
            ])
        );
    }

    #[test]
    fn fit_shrinks_the_widest_columns_and_wraps_the_cells() {
        assert_eq!(
            fit(&report(), 30),
            strings(&[
                "┌─────────────┬──────────────┐",
                "│ Item        │ Value        │",
                "├─────────────┼──────────────┤",
                "│ Herdr       │ 0.9.5        │",
                "│ version     │              │",
                "├─────────────┼──────────────┤",
                "│ Repository  │ ~/personal/h │",
                "│ folder      │ erdr-pins    │",
                "└─────────────┴──────────────┘",
            ])
        );
    }

    #[test]
    fn fit_shows_records_when_the_floors_do_not_fit() {
        assert_eq!(
            fit(&report(), 22),
            strings(&[
                "Item: Herdr version",
                "Value: 0.9.5",
                "",
                "Item: Repository",
                "folder",
                "Value:",
                "~/personal/herdr-pins",
            ])
        );
        let one_row = Table {
            rows: vec![row(&["a b", "c"])],
            separators: vec![],
        };
        assert_eq!(fit(&one_row, 3), strings(&["a b", "c"]));
    }

    #[test]
    fn fit_keeps_every_row_the_same_display_width_with_wide_characters() {
        let table = Table {
            rows: vec![row(&["Item", "Note"]), row(&["a", "日本語 日本語"])],
            separators: vec![0],
        };
        let drawn = fit(&table, 20);
        assert_eq!(
            drawn,
            strings(&[
                "┌──────┬───────────┐",
                "│ Item │ Note      │",
                "├──────┼───────────┤",
                "│ a    │ 日本語    │",
                "│      │ 日本語    │",
                "└──────┴───────────┘",
            ])
        );
        assert!(drawn.iter().all(|line| display_width(line) == 20));
    }

    #[test]
    fn records_leave_no_trailing_space_after_the_header_of_an_empty_value() {
        let table = Table {
            rows: vec![row(&["Item", "Value"]), row(&["a", "1"]), row(&["", ""])],
            separators: vec![],
        };
        assert_eq!(
            fit(&table, 8),
            strings(&["Item: a", "Value: 1", "", "Item:", "Value:"])
        );
    }
}
