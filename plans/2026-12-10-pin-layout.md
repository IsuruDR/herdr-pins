# herdr-pins: one check box per pin, and text that fits the pin pane (implementation plan)

Design spec: `plans/2026-12-10-pin-layout-design.md`. It is the source of truth. If a task seems to contradict the spec, stop and ask.

We build the three pure layout modules first (wrap, table, blocks). They are new files, so nothing else breaks. Then we change the pin file format with all its users in one task, and keep the old per-line drawing alive with a small adapter. Then we replace the drawing and the input handling in one task, because the cursor type and the row targets are shared by `draw.rs`, `state.rs` and `terminal.rs`. The README follows, and the user does the last check by hand.

```text
 Task 1: wrap at words, display width, new crate unicode-width
    |
    v
 Task 2: parse and fit box tables  (uses Task 1)
    |
    v
 Task 3: group pin lines into blocks  (uses Tasks 1 and 2)
    |
    v
 Task 4: pin file with one mark per pin, and all its users
         (old drawing kept alive with an adapter)
    |
    v
 Task 5: rows per pin, cursor per pin, clicks, styles
         (replaces the adapter, uses Tasks 1 to 3)
    |
    v
 Task 6: README
    |
    v
 Task 7: check by hand, done by the user after the merge
```

How the parts fit at run time (all layout happens at draw time, the pin file keeps the text as it came):

```text
 pin file: lines + one mark (store.rs)
      |
      v
 group lines into paragraphs, tables, empty lines   (blocks.rs)
      |
      v
 fit each block to the pane width:
 wrap at words (wrap.rs) | draw the table again or as records (table.rs)
      |
      v
 add the check box column, the gap between pins, the cursor   (draw.rs)
      |
      v
 keys, clicks, wheel (state.rs)  -->  dim and reverse styles (terminal.rs)
```

## How each task runs

- Work in the worktree `/Users/isuru/.worktrees/herdr-pins/pin-layout`. Every path below is relative to it.
- The file list of a task is complete. Change only those files. Any other change is drift.
- Before you add tests to a module, read all its existing tests. No trivial tests. Sequential steps of one behaviour go in one test.
- Red, then green. Write the tests and the new functions with `todo!()` bodies, run the red command and see the new tests fail with `not yet implemented` (or with the assertion the task names). Then write the bodies and run the green commands.
- Every task ends with these three commands from the worktree root. All three must pass, and the task report holds their real output:

  ```
  cargo test
  cargo clippy --all-targets -- -D warnings
  cargo fmt --check
  ```

  `cargo test` must end with `test result: ok` for the library (with the count that the task gives) and for `tests/cli.rs` (1 test). Clippy must print no `warning:` and no `error:`. `cargo fmt --check` must print nothing. Before this plan the library has 80 tests.
- The `Found with:` searches must show every hit. The shell of this machine can shorten grep output (rtk). If you see a `+N more` line, run the same search as `rtk proxy grep ...`.
- Do not commit and do not push, unless the rules of the team lead tell you to. The user runs another agent in the same repositories: never `git add -A` or `git add .`. Stage only the files of the task, by name.
- Do not restart Herdr, do not stop a Herdr session and do not run a plugin action. Task 7 is for the user.

## Crate

| Crate | Version | Use | Checked |
|---|---|---|---|
| `unicode-width` | 0.2.3 | display width of text in terminal columns | crates.io: released 2026-10-28, not yanked. Context7 `/unicode-rs/unicode-width` v0.2.3: `UnicodeWidthStr::width(&str) -> usize`, `UnicodeWidthChar::width(char) -> Option<usize>` (None for control characters). In 0.2.3, `"✅".width()` is 2, `"日本".width()` is 4, and the box characters `┌ │ ─` are 1. |

The implementer reads the current documentation with the Context7 tools (`/unicode-rs/unicode-width`) before using the crate, and checks with `cargo info unicode-width` that the version it pins is at least 1 day old. If a newer release is less than 1 day old, pin 0.2.3 with `cargo update -p unicode-width --precise 0.2.3`.

---

## Task 1: Wrap at words with display widths

Route: Sonnet. Two code files and the crate files.

Files:
- `Cargo.toml`: add `unicode-width = "0.2.3"` under `[dependencies]`, in alphabetical order.
- `Cargo.lock`: updated by cargo.
- `src/viewer/mod.rs`: add `pub mod wrap;` beside `pub mod draw;` and `pub mod state;`. Nothing else.
- `src/viewer/wrap.rs`: new.

Found with: `grep -rn "unicode\|chars()\|pub mod\|^\[dependencies\]" Cargo.toml src tests`
- `Cargo.toml:10` `[dependencies]`: this task.
- `src/viewer/mod.rs:5-6` `pub mod`: this task adds the module line.
- `src/viewer/draw.rs:89,104,119` count characters: Task 5 removes them (the spec says `draw.rs` has no helper of its own that counts characters).
- `src/store.rs:47` `session_key` maps characters: stays.
- `src/lib.rs`, `src/commands/mod.rs` `pub mod`: stay.

New functions in `src/viewer/wrap.rs` (module doc: pure, measures text in terminal columns):

```rust
/// Columns that `text` takes in a terminal (unicode-width).
pub fn display_width(text: &str) -> usize
/// `text` with spaces added at the end until it is `width` columns wide.
/// Text that is already as wide or wider comes back unchanged.
pub fn pad_to_width(text: &str, width: usize) -> String
/// Rows of at most `width` columns.
pub fn wrap_words(text: &str, width: usize) -> Vec<String>
```

Rules of `wrap_words`:
- A `width` of 0 counts as 1.
- Text that fits comes back as one row, unchanged, with its inner spaces. Empty text gives `[""]`.
- Text that does not fit breaks at spaces. The spaces at a break are dropped.
- A word that does not fit on the current row starts a new row. A word that is wider than `width` is cut into pieces of at most `width` columns. A wide character that does not fit goes to the next row whole. The last piece stays open, so the next words can follow it on the same row.

Tests (`mod tests` in `wrap.rs`):

| Test | Cases and expected values |
|---|---|
| `wrap_words_breaks_at_the_last_space_that_fits` | `("the setup is complete", 10)` gives `["the setup", "is", "complete"]`; `("a  b", 10)` gives `["a  b"]`; `("", 10)` gives `[""]` |
| `word_wider_than_the_width_is_cut_and_the_rest_continues` | `("abcdefghij k", 4)` gives `["abcd", "efgh", "ij k"]`; `("ab abcdefgh", 4)` gives `["ab", "abcd", "efgh"]`; `("ab", 0)` gives `["a", "b"]` |
| `width_is_counted_in_display_columns` | `display_width("日本")` is 4; `wrap_words("日本語", 5)` gives `["日本", "語"]`; `wrap_words("✅ done", 6)` gives `["✅", "done"]`; `pad_to_width("日本", 6)` is `"日本  "` |

Red: `cargo test --lib viewer::wrap` fails with `not yet implemented`.
Green: the three commands of "How each task runs". Library count: 83.

---

## Task 2: Parse and fit tables drawn with box characters

Route: Sonnet. One new file and one line in `mod.rs`.

Files:
- `src/viewer/mod.rs`: add `pub mod table;`. Nothing else.
- `src/viewer/table.rs`: new.

Found with: `grep -rln "┌\|├\|│\|└\|MIN_COLUMN_WIDTH\|table::" src tests README.md herdr-plugin.toml` gives no hits, and `grep -rn "table" src tests` gives no hits. No other file draws or reads a table.

New items in `src/viewer/table.rs` (module doc: pure, parses a table drawn with `┌ ├ │ └` and draws it again for a width):

```rust
pub const MIN_COLUMN_WIDTH: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// Cell text by row, then by column. The first row gives the headers.
    pub rows: Vec<Vec<String>>,
    /// Indexes of the rows that have a separator line below them, in order.
    pub separators: Vec<usize>,
}

/// None when the lines are not one table.
pub fn parse(lines: &[&str]) -> Option<Table>
/// The rows to show: the table drawn again, or records when it cannot fit.
pub fn fit(table: &Table, width: usize) -> Vec<String>
```

Private helpers, one concern each: `column_widths(table, width) -> Option<Vec<usize>>` (None means records), `grid(table, widths) -> Vec<String>`, `records(table, width) -> Vec<String>`. Use `wrap::display_width`, `wrap::pad_to_width` and `wrap::wrap_words` from Task 1; do not count characters here.

Parse rules. The lines come without their indent.
- A line that starts with `│` gives one fragment per column: split at `│`, drop the part before the first `│` and the part after the last `│`, trim each fragment.
- All `│` lines must give the same count of columns. If not, or if there is no `│` line, `parse` returns None.
- An inner separator is a `├` line with a `│` line somewhere above it and somewhere below it. The first inner separator is the one below the header. Any later one is a separator between two body rows.
- Joined rows, when the table has a separator between two body rows (two or more inner separators): a line that starts with `┌`, `├` or `└` ends the row that is open. The fragments of one row and one column are joined with one space, because the source pane wraps long cells over many lines. Empty fragments are skipped.
- One row per line, when the table has no separator between body rows (one inner separator below the header, or none): each `│` line is one row, with its trimmed fragments as the cells.
- `separators`: in both cases, for each inner separator, the index of the row that ends just above it. So the table is drawn again with a separator where the source had one.

Fit rules. A column of content width `w` takes `w + 3` columns (a space on each side and one border), and the table takes one more for the last border.
- Natural width of a column: the widest cell text in it. If the natural widths fit `width`, use them.
- Floor of a column: `min(natural, MIN_COLUMN_WIDTH)`. If the floors do not fit, show records.
- Else, while the table is too wide, take one column away from the widest column that is still above its floor (on a tie, the leftmost one). Cell text wraps in its cell with `wrap_words`.
- Draw: `┌─┬─┐` on top, `├─┼─┤` below each row in `separators`, `└─┴─┘` at the bottom, `│ text │` for the cell rows. A row is as tall as its tallest cell.
- Records: for each row after the first, one line `Header: value` per column (with no space at the end when the value is empty), wrapped with `wrap_words` at `width`. One empty line between two rows. A table with only one row has no headers: each cell is its own wrapped line.

Tests (`mod tests` in `table.rs`). `report()` is a test helper: `Table { rows: [["Item", "Value"], ["Herdr version", "0.9.5"], ["Repository folder", "~/personal/herdr-pins"]], separators: [0, 1] }`.

| Test | Cases and expected values |
|---|---|
| `parse_joins_the_fragments_of_a_row_that_the_source_wrapped` | the 8 lines of "Wrapped cell" below give rows `[["Item", "Value"], ["Repository folder", "~/p"], ["Herdr", "0.9.5"]]` and separators `[0, 1]` |
| `table_without_separators_between_body_rows_keeps_one_row_per_line` | the 6 lines of "Header separator only" below give rows `[["Item", "Value"], ["a", "1"], ["b", "2"]]` and separators `[0]`; `fit` of that table at width 30 gives the same 6 lines back, with a separator only below the header. The lines `┌───┬───┐`, `│ a │ 1 │`, `│ b │ 2 │`, `└───┴───┘` (no separator) give rows `[["a", "1"], ["b", "2"]]` and separators `[]` |
| `parse_refuses_lines_that_are_not_one_table` | `┌───┬───┐`, `│ a │ b │`, `│ c │`, `└───┴───┘` (column counts 2 and 1) give None; `┌───┐`, `└───┘` (no `│` line) give None |
| `fit_uses_the_natural_widths_when_they_fit` | `fit(&report(), 50)` gives the 7 rows below, column widths 17 and 21 |
| `fit_shrinks_the_widest_columns_and_wraps_the_cells` | `fit(&report(), 30)` gives the 9 rows below, column widths 11 and 12 |
| `fit_shows_records_when_the_floors_do_not_fit` | `fit(&report(), 22)` gives `["Item: Herdr version", "Value: 0.9.5", "", "Item: Repository", "folder", "Value:", "~/personal/herdr-pins"]`; `fit(&Table { rows: [["a b", "c"]], separators: [] }, 3)` gives `["a b", "c"]` |

Wrapped cell (a separator between body rows, so the two lines of `Repository folder` are one row):

```text
┌────────────┬───────┐
│ Item       │ Value │
├────────────┼───────┤
│ Repository │ ~/p   │
│ folder     │       │
├────────────┼───────┤
│ Herdr      │ 0.9.5 │
└────────────┴───────┘
```

Header separator only (each body line is one row). At width 30 the natural widths 4 and 5 fit, and `fit` gives exactly these lines:

```text
┌──────┬───────┐
│ Item │ Value │
├──────┼───────┤
│ a    │ 1     │
│ b    │ 2     │
└──────┴───────┘
```

Expected rows at width 50:

```text
┌───────────────────┬───────────────────────┐
│ Item              │ Value                 │
├───────────────────┼───────────────────────┤
│ Herdr version     │ 0.9.5                 │
├───────────────────┼───────────────────────┤
│ Repository folder │ ~/personal/herdr-pins │
└───────────────────┴───────────────────────┘
```

Expected rows at width 30:

```text
┌─────────────┬──────────────┐
│ Item        │ Value        │
├─────────────┼──────────────┤
│ Herdr       │ 0.9.5        │
│ version     │              │
├─────────────┼──────────────┤
│ Repository  │ ~/personal/h │
│ folder      │ erdr-pins    │
└─────────────┴──────────────┘
```

Red: `cargo test --lib viewer::table` fails with `not yet implemented`.
Green: the three commands. Library count: 89.

---

## Task 3: Group pin lines into blocks

Route: Sonnet. The rules are complete below, but read them twice; the join rule is the core of the feature.

Files:
- `src/viewer/mod.rs`: add `pub mod blocks;`. Nothing else.
- `src/viewer/blocks.rs`: new.

Found with: `grep -rn "blocks\|Block\|MIN_WRAPPED_WIDTH\|indent" src tests`
- `src/viewer/draw.rs:52` doc comment "continues on the next rows, indented" and `draw.rs:249` test name: Task 5 replaces both.
- No other hit.

New items in `src/viewer/blocks.rs` (module doc: pure, groups the stored lines of a pin into paragraphs, tables and empty lines):

```rust
/// A pin with no line wider than this was not wrapped by its source pane.
pub const MIN_WRAPPED_WIDTH: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// `indent`: spaces before the first row. `hanging`: extra columns for the
    /// next rows, the width of a list marker and its spaces. `text` starts
    /// with the marker.
    Paragraph { indent: usize, hanging: usize, text: String },
    Table(Table),
    Empty,
}

pub fn blocks(lines: &[String]) -> Vec<Block>
```

Rules, in this order:
1. Common indent: the smallest count of leading spaces of the non-empty lines 2 to n (0 when there are none). Remove up to that many leading spaces from every line. Line 1 does not count, because a mouse selection can start in the middle of a line; it loses only the spaces it has.
2. A line is one of: empty; a table line (after its leading spaces it starts with `┌`, `├`, `│` or `└`); a list start (after its leading spaces it starts with `-`, `*`, `•`, or digits and then `.` or `)`, and then at least one space); a text line.
3. Table lines that follow each other go to `table::parse` without their leading spaces. `Some(table)` gives `Block::Table`. None gives one `Paragraph { indent, hanging: 0, text }` per line, and none of these lines joins another line.
4. An empty line gives `Block::Empty`.
5. A list start opens a new paragraph with `hanging` = the columns of the marker and the spaces after it (`- a` gives 2, `1. a` gives 3, `10) a` gives 4).
6. A text line B joins the open paragraph (append one space and B without its leading spaces) only when all of these are true. Else it opens a new paragraph with `hanging: 0`.
   - B has the indent `indent + hanging` of the open paragraph.
   - `W >= MIN_WRAPPED_WIDTH`, where `W` is the display width of the widest stored line of the pin.
   - The line before B was full: `display_width(A) + 1 + display_width(first word of B) > W`, where A is the stored line just before B. Measure the stored lines, before the common indent is removed.
7. `indent` of a paragraph is the count of leading spaces of its first line after step 1. `text` has no leading spaces.

Tests (`mod tests` in `blocks.rs`). A helper turns `&[&str]` into `Vec<String>`, and a helper `paragraph(indent, hanging, text)` builds a `Block::Paragraph`.

| Test | Lines | Expected blocks |
|---|---|---|
| `prose_heading_table_and_list_give_their_blocks` | see below | see below |
| `short_lines_are_not_joined_and_keep_their_indent` | `error: one`, `    at main.rs:4`, `error: two` | `paragraph(0, 0, "error: one")`, `paragraph(4, 0, "at main.rs:4")`, `paragraph(0, 0, "error: two")` |
| `selection_that_starts_in_the_middle_of_a_line_takes_the_indent_of_the_others` | `complete:`, `  1. install it`, `  2. link it` | `paragraph(0, 0, "complete:")`, `paragraph(0, 3, "1. install it")`, `paragraph(0, 3, "2. link it")` |
| `table_lines_that_are_not_one_table_stay_plain_lines` | `┌───┬───┐`, `│ a │ b │`, `│ c │`, `└───┴───┘` | four `paragraph(0, 0, <the line>)` |

Lines of the first test (the first line is 66 columns, so `W` is 66):

```text
The setup is complete: the plugin is linked, the three keys are in
the configuration, and Herdr applied the reload with no
diagnostics.

Report
Status of each part
┌──────┬───────┐
│ Item │ Value │
├──────┼───────┤
│ a    │ 1     │
└──────┴───────┘

- first item that is long enough to wrap in the source pane at
  sixty columns
- second item
```

Expected blocks of the first test:
1. `paragraph(0, 0, "The setup is complete: the plugin is linked, the three keys are in the configuration, and Herdr applied the reload with no diagnostics.")`
2. `Block::Empty`
3. `paragraph(0, 0, "Report")` (short, so `Status of each part` does not join it)
4. `paragraph(0, 0, "Status of each part")`
5. `Block::Table(Table { rows: [["Item", "Value"], ["a", "1"]], separators: [0] })`
6. `Block::Empty`
7. `paragraph(0, 2, "- first item that is long enough to wrap in the source pane at sixty columns")`
8. `paragraph(0, 2, "- second item")`

Red: `cargo test --lib viewer::blocks` fails with `not yet implemented`.
Green: the three commands. Library count: 93.

---

## Task 4: One mark per pin in the pin file, with all its users

Route: higher model. Five files change together, because the type `Pin` changes. The changes outside `store.rs` are mechanical.

Files:
- `src/store.rs`: the format change and its tests.
- `src/commands/add.rs`: two test assertions.
- `src/viewer/mod.rs`: one test, two assertions.
- `src/viewer/state.rs`: `Edit::ToggleMark`, `toggle_edit`, the test helper and four tests.
- `src/viewer/draw.rs`: an adapter so the old per-line drawing compiles, its test helper and two tests. Task 5 replaces all of this.

Found with: `grep -rn "PinLine\|lines_from_text\|toggle_mark\|ToggleMark\|\.marked\|\.lines\b\|line\.text\|fn append\|\.append(\|Pin {" src tests`
- `src/store.rs` (struct, `lines_from_text`, `append`, `toggle_mark`, tests): this task.
- `src/commands/add.rs:28,36`: stays (the code passes the lines through). `add.rs:89-91,112-114` (`line.text` in tests): this task.
- `src/commands/clear.rs:17,26-27` and `src/commands/restore.rs:136,162`: stay. `append(lines_from_text(..), ..)` compiles with the new types.
- `src/herdr.rs:383,480` (`args.lines()`): stays, not about pins.
- `src/viewer/mod.rs:168,179`: stay. `mod.rs:215-216` (`lines[0].marked`): this task.
- `src/viewer/state.rs:15,23-24,213,282-292,350,483-495,524,563`: this task. `state.rs:271` (`pin.lines.len()` in `line_positions`): stays until Task 5.
- `src/viewer/draw.rs:62-72,86-88,125-140` and the tests that pass marks: this task.

`src/store.rs`:
- `Pin` is `{ id, created_at, source_pane_id, lines: Vec<String>, marked: bool }`. Remove `PinLine`. `Pin` keeps `#[derive(Serialize)]` and the `skip_serializing_if` on `source_pane_id`, and reads through `#[serde(from = "StoredPin")]`.
- Private `StoredPin { id, created_at, #[serde(default)] source_pane_id, lines: Vec<StoredLine>, marked: Option<bool> }` and private `#[serde(untagged)] enum StoredLine { Text(String), Marked { text: String, #[serde(default)] marked: bool } }`.
- `impl From<StoredPin> for Pin`: `lines` are the texts. `marked` is the stored `marked` when it is there. When it is not there (the per-line format), the pin is marked when it has lines and all of them are `Marked { marked: true }`.
- `pub fn lines_from_text(text: &str) -> Vec<String>`: same trimming as now.
- `pub fn append(&mut self, lines: Vec<String>, source_pane_id: Option<String>, created_at: String) -> u64`: new pins are not marked.
- `pub fn toggle_mark(&mut self, pin_id: u64) -> bool`: false when the pin does not exist.
- The next `update` writes the per-pin format, because it writes what it read. No extra code.

Tests in `src/store.rs` (read all nine first):
- Helper `lines(texts)` returns `Vec<String>`.
- `lines_from_text_trims_blank_edges_and_trailing_spaces`: compare `lines_from_text(text)` directly with `["  a", "b", "", " c"]`.
- Replace `toggle_mark_flips_one_line_and_reports_a_missing_line` with `toggle_mark_flips_one_pin_and_reports_a_missing_pin`: `file_with_pins(2)`; `toggle_mark(1)` is true, pin 1 is marked and pin 2 is not; `toggle_mark(1)` again unmarks it; `toggle_mark(7)` is false.
- `update_writes_the_design_format_and_load_reads_it_back`: `json["pins"][0]["lines"][0]` is `"1 drrs-v2"` and `json["pins"][0]["marked"]` is `false`.
- New `per_line_format_is_read_and_written_back_per_pin`: write this file to `store.path()` by hand:
  `{"pins":[{"id":1,"created_at":"t","lines":[{"text":"a","marked":true},{"text":"b","marked":true}]},{"id":2,"created_at":"t","lines":[{"text":"c","marked":true},{"text":"d"}]},{"id":3,"created_at":"t","lines":[]}]}`.
  `load` gives pin 1 marked with lines `["a", "b"]`, pin 2 not marked with lines `["c", "d"]`, pin 3 not marked. Then `store.update(|_| ())`, read the raw JSON: `pins[0].lines[0]` is the string `"a"` and `pins[0].marked` is `true`.

Users:
- `src/commands/add.rs` tests: compare `pin.lines` with `["1 drrs-v2", "2 S3 NoSuchKey"]` and `file.pins[0].lines` with `["first", "f"]`.
- `src/viewer/mod.rs` test `space_writes_the_mark_to_the_pin_file`: assert `store.load().unwrap().pins[0].marked` and `state.pins()[0].marked`.
- `src/viewer/state.rs`: `Edit::ToggleMark { pin_id: u64 }`; `apply_to` calls `file.toggle_mark(pin_id)`; `toggle_edit` gives `ToggleMark { pin_id }` of the pin at `position.pin_index`. Test helper `pin` sets `marked: false` and imports only `lines_from_text`. Expected edits: `space_toggles_the_line_under_the_cursor` gives `ToggleMark { pin_id: 1 }`, the click on row 4 gives `ToggleMark { pin_id: 2 }`, `click_counts_rows_from_the_scroll_offset` gives `ToggleMark { pin_id: 1 }`. `edit_apply_to_changes_the_pin_file` asserts `file.pins[0].marked` after `ToggleMark { pin_id: 1 }`.
- `src/viewer/draw.rs` adapter (a hack that lives only until Task 5): each line row uses `pin.marked` for its box and its `RowKind::Line { marked }`, the line text is the `String`, and the header count is `pin.lines.len()` when the pin is marked, else 0. Test helper becomes `fn pin(id: u64, lines: &[&str], marked: bool) -> Pin`; update its call sites. `marked_line_shows_x_and_counts_in_the_header` becomes `marked_pin_shows_x_on_every_line_and_counts_in_the_header` with `pin(3, &["alpha", "beta"], true)` and the rows `["PIN 3            2/2", "[x] alpha", "[x] beta"]`. In `empty_input_and_empty_pins_give_sensible_rows`, the empty-lines pin is `pin(1, &["", ""], true)` with the rows `["PIN 1  2/2", "[x]", "[x]"]`.

Red: with `todo!()` in `From<StoredPin> for Pin` and in `toggle_mark`, `cargo test --lib store` fails with `not yet implemented`.
Green: the three commands. Library count: 94.

---

## Task 5: Rows per pin, cursor per pin, clicks and styles

Route: higher model. Three files share the row and cursor types, so they change together. This task also makes the design calls on scrolling that the spec leaves open; they are written below.

Files:
- `src/viewer/draw.rs`: rewritten, tests replaced.
- `src/viewer/state.rs`: cursor per pin, click rules, scroll rule, tests updated.
- `src/viewer/terminal.rs`: styles of the new row kinds.

Found with: `grep -rn "LinePos\|RowKind\|RowTarget\|layout_rows\|line_positions\|visible_rows\|draw::draw\|fn draw\|PREFIX_WIDTH\|header_text\|truncate\|\.cursor()\|scroll_to_cursor" src tests`
- `src/viewer/draw.rs` (32 hits): this task.
- `src/viewer/state.rs` (39 hits): this task.
- `src/viewer/terminal.rs:4,49-50` (`RowKind`): this task.
- `src/store.rs:192` (`.truncate(false)` on the lock file): stays.
- `src/viewer/mod.rs` has no hit: it uses only `PaneSize`, `ViewerState`, `Outcome` and `FocusAfter`, whose shapes stay.

`src/viewer/draw.rs`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    CheckBox { marked: bool, under_cursor: bool },
    Body { marked: bool, under_cursor: bool },
    Gap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowTarget {
    CheckBox { pin_index: usize },
    Body { pin_index: usize },
    Gap,
}

/// The rows that fit in the pane, from row `scroll` down. `cursor` is a pin index.
pub fn draw(pins: &[Pin], cursor: Option<usize>, scroll: usize, size: PaneSize) -> Vec<Row>
/// All rows of the stack, before scrolling.
pub fn layout_rows(pins: &[Pin], cursor: Option<usize>, width: u16) -> Vec<Row>
/// The text rows of one block for a content width.
fn block_rows(block: &Block, width: usize) -> Vec<String>
```

- Remove `LinePos`, `header_text`, `wrap`, `truncate` and every character count. `PaneSize` and `Row` stay.
- Content width: pane width minus 4, at least 1. A row wider than a very narrow pane is cut by the terminal, because the screen runs with line wrap off.
- Text rows of a pin: `blocks::blocks(&pin.lines)`, then `block_rows` of each block. A pin with no lines has one empty text row.
- `block_rows`: `Paragraph` wraps `text` with `wrap_words` at `width - indent - hanging` (at least 1); the first row gets `indent` spaces in front, the next rows `indent + hanging` spaces. This is a simplification: the first row, which holds the marker, can end up to `hanging` columns short. `Table` gives `table::fit(table, width)`. `Empty` gives one empty row.
- The first text row of a pin gets `[ ] ` or `[x] ` in front (kind `CheckBox`, target `CheckBox`). The others get four spaces (kind `Body`, target `Body`). Each row is trimmed at the end, so an empty row is `""` and an empty check box row is `[ ]`.
- One row `""` with kind `Gap` and target `Gap` between two pins, none after the last pin.
- `marked` is `pin.marked`. `under_cursor` is true on every row of the pin at the cursor index.

Tests in `draw.rs`. Replace all ten tests. Keep the helper `pin(id, lines, marked)` from Task 4 and the helpers `size` and `texts`.

| Test | Cases and expected values |
|---|---|
| `pin_shows_a_check_box_row_then_body_rows` | `pin(1, &["alpha beta gamma"], false)`, cursor `Some(0)`, size 14 by 10: rows `["[ ] alpha beta", "    gamma"]`; kinds `CheckBox { marked: false, under_cursor: true }` and `Body { marked: false, under_cursor: true }`; targets `CheckBox { pin_index: 0 }` and `Body { pin_index: 0 }` |
| `marked_pin_shows_x_and_marks_every_row` | `pin(1, &["alpha beta gamma"], true)`, cursor None, size 14 by 10: rows `["[x] alpha beta", "    gamma"]`; kinds `CheckBox { marked: true, under_cursor: false }` and `Body { marked: true, under_cursor: false }` |
| `pins_are_separated_by_one_gap_row_and_the_cursor_covers_one_pin` | pins `["a"]` and `["b", "c"]`, cursor `Some(1)`, size 20 by 10: rows `["[ ] a", "", "[ ] b", "    c"]`; row 1 is kind `Gap`, target `Gap`; row 0 has `under_cursor: false`; rows 2 and 3 have `under_cursor: true`; row 3 has target `Body { pin_index: 1 }` |
| `scroll_and_height_pick_the_visible_rows` | the same two pins (stack `["[ ] a", "", "[ ] b", "    c"]`): scroll 1 and height 2 give `["", "[ ] b"]`; scroll 0 and height 3 give `["[ ] a", "", "[ ] b"]` |
| `paragraph_indent_and_list_hang_are_kept` | `["Steps:", "- install the plugin now"]` at width 18: `["[ ] Steps:", "    - install", "      the plugin", "      now"]`; `["error: one", "    at main.rs:4", "error: two"]` at width 30: `["[ ] error: one", "        at main.rs:4", "    error: two"]` |
| `table_block_is_drawn_again_under_the_check_box_column` | `["┌───┬───┐", "│ a │ b │", "└───┴───┘"]` at width 20: `["[ ] ┌───┬───┐", "    │ a │ b │", "    └───┴───┘"]` |
| `empty_rows_empty_pins_and_tiny_panes_give_sensible_rows` | `["a", "", "b"]` at width 20: `["[ ] a", "", "    b"]`; a pin with no lines: `["[ ]"]` with target `CheckBox { pin_index: 0 }`; no pins: no rows; height 0: no rows; `["ab"]` at width 0: `["[ ] a", "    b"]` |

`src/viewer/state.rs`:
- `cursor: Option<usize>`, a pin index. `pub fn cursor(&self) -> Option<usize>`. Remove `line_positions` and every `LinePos`.
- `set_pins`: when the pin under the cursor still exists, the cursor follows its id. Else the cursor keeps its index, cut to the last pin. With no cursor before, it is on pin 0. With no pins, it is None. Then clamp the scroll, as now.
- `move_cursor(step)`: the index plus `step`, held between 0 and the last pin, then `scroll_to_cursor`.
- `scroll_to_cursor`: take the first and the last row of the cursor pin from `layout_rows`. If the first row is above the view, scroll to it. Else, if the last row is below the view, scroll down so the last row is at the bottom, but never past the first row: `scroll = min(first, last + 1 - height)`. The spec asks only that the first row is visible; we also show as much of the pin as fits, else `j` onto a short pin below the view shows only its check box row.
- `Edit::ToggleMark { pin_id }` from Task 4 stays. `toggle_edit(pin_index: usize) -> Option<Edit>`.
- Space toggles the pin under the cursor, `x` removes it, Esc returns the focus: as now, by pin index.
- Click on a `CheckBox` row: cursor to that pin, `ToggleMark`, focus `WorkPane`. Click on a `Body` row: cursor to that pin, no edit, focus `WorkPane`. Click on a `Gap` row or below the rows: no edit, focus `WorkPane`.
- The wheel, `resize` and `clamp_scroll` stay as they are. Note: `resize` calls `scroll_to_cursor`, so a resize while you read the lower part of a tall pin goes back to its first row. We accept that; resizes are rare.

Tests in `state.rs` (read all fifteen first). `two_pins()` is now pin 1 `"a\nb"` and pin 2 `"c"`, so the rows are `["[ ] a", "    b", "", "[ ] c"]`. `at(i)` returns `Some(i)`.

| Test | Change and expected values |
|---|---|
| `down_and_j_move_from_pin_to_pin_and_stop_at_the_last_pin` | replaces `down_and_j_move_across_pins_and_stop_at_the_last_line`: start `at(0)`; Down gives `at(1)`; `j` keeps `at(1)` |
| `up_and_k_stop_at_the_first_pin` | replaces `up_and_k_stop_at_the_first_line`: Down, then Up gives `at(0)`, `k` keeps `at(0)` |
| `space_toggles_the_pin_under_the_cursor` | replaces `space_toggles_the_line_under_the_cursor`: Down, Space gives `ToggleMark { pin_id: 2 }` and `FocusAfter::Stays` |
| `x_unpins_the_pin_under_the_cursor` | one Down (not two) gives `Unpin { pin_id: 2 }` |
| `esc_asks_to_return_the_focus_and_other_keys_do_nothing`, `key_release_is_ignored`, `mouse_move_and_button_release_change_nothing`, `edit_apply_to_changes_the_pin_file` | stay; the cursor checks use `at(0)` |
| `moving_the_cursor_shows_the_first_row_of_the_pin_and_as_much_of_it_as_fits` | replaces `moving_the_cursor_scrolls_to_keep_it_visible`. Pins `"a\nb"`, `"c\nd"`, `"e\nf"`, height 4 (rows 0 to 7, gaps at 2 and 5): `j` gives scroll 1, `j` gives scroll 4, `k` gives scroll 3, `k` gives scroll 0. Then a tall pin: pins `"x"` and `"a\nb\nc\nd\ne\nf"`, height 4 (8 rows): `j` gives scroll 2, and the first visible row is the check box row of pin 2; `k` gives scroll 0 |
| `scroll_never_goes_past_the_last_screenful_of_rows` | rewritten. Pins `"a"` and `"b\nc\nd\ne"` (6 rows), height 3: `j` gives scroll 2; a wheel turn down gives 3 (the last screenful). `set_pins` with only `"a"`: cursor `at(0)`, scroll 0, 1 visible row. `set_pins` with both pins again, `j`, wheel down: scroll 3. `resize` to height 5: scroll 1, 5 visible rows, the last one has target `Body { pin_index: 1 }` |
| `new_pins_keep_the_cursor_on_the_same_pin` | Down gives `at(1)`; `set_pins([pin 2])` gives `at(0)`; `set_pins([pin 3])` gives `at(0)`; `set_pins([])` gives None. Add: with pins 1, 2, 3 and the cursor on pin 2, `set_pins([pin 1, pin 3])` gives `at(1)` |
| `click_on_a_check_box_marks_the_pin_moves_the_cursor_and_returns_the_focus` | replaces `click_on_a_line_marks_it_...`: `two_pins()`, click row 3 gives `ToggleMark { pin_id: 2 }`, `FocusAfter::WorkPane`, cursor `at(1)` |
| `click_on_a_body_row_a_gap_or_below_the_rows_does_not_mark` | replaces `click_on_a_header_or_below_the_rows_only_returns_the_focus`. Pins `"a"` and `"b\nc"`, size 20 by 10 (rows `[ ] a`, gap, `[ ] b`, `    c`): click row 3 gives no edit, `WorkPane`, cursor `at(1)`; click row 1 (gap) and row 9 give no edit, `WorkPane`, cursor stays `at(1)` |
| `click_counts_rows_from_the_scroll_offset` | rewritten. Pins `"a\nb\nc\nd\ne"` and `"f"` (7 rows), height 3: two wheel turns down give scroll 4; click row 2 gives `ToggleMark { pin_id: 2 }` |
| `wheel_scrolls_stops_at_both_ends_and_asks_for_a_focus_check` | pin `"a\nb\nc\nd\ne\nf\ng"` is 7 rows now: down gives 3, down gives 4, up gives 1, up gives 0 |

`src/viewer/terminal.rs`:
- `CheckBox` and `Body` rows: dim when `marked`, reverse when `under_cursor`. A reverse row is padded to the pane width with `wrap::pad_to_width`, so wide characters do not make it too long. `Gap` rows get no style. There is no bold header any more.
- No tests: this file has none, and it needs a real terminal. Clippy and the build check it; Task 7 checks it by eye.

Red: write the new tests and `layout_rows` with a `todo!()` body; `cargo test --lib viewer` fails with `not yet implemented`.
Green: the three commands. Library count: 91 (draw has 7 tests instead of 10; state keeps 15).

---

## Task 6: README

Route: Sonnet. One file.

Files: `README.md`.

Found with: `grep -rn "PIN \|2/11\|\[x\]\|own mark\|cursor line\|a line\|Wide characters\|border lines" README.md herdr-plugin.toml`
- `README.md:8-12` (the picture with `PIN 1  2/11` and per-line boxes): this task.
- `README.md:157,163,169,175,179,182` (How to use it): this task.
- `README.md:216` ("a table keeps its border lines") and `README.md:217` ("Wide characters ... count as one column"): this task. Both are false after Task 5.
- `herdr-plugin.toml`: no hit, stays.

Changes:
1. Replace the picture at the top with:

   ```text
   +------------------------------------+---------------------------+
   | work pane (focus stays here)       | herdr-pins                |
   |                                    | [x] drrs-v2 certificate   |
   | > _                                |                           |
   |                                    | [ ] S3 NoSuchKey: retry   |
   |                                    |     the upload after the  |
   |                                    |     bucket fix            |
   +------------------------------------+---------------------------+
   ```

2. In "How to use it":
   - Second line of the flow: `click the [ ] box of a pin  -->  the pin is marked as done, and you type on in your pane`.
   - First table: "Mark a pin as done" with "Click its `[ ]` box in the pin pane"; "Remove the mark" with "Click the box again".
   - Replace the paragraph "One selection makes one pin. ..." with: one selection makes one pin with one check box; for two pins, select and pin two times; to check off items one at a time, pin each item as its own pin; a selection in copy mode works too. Then a second paragraph: the pin pane lays the text out again for its width. The lines of a paragraph are joined and wrapped at words, a table drawn with box characters is drawn again to fit, and a table that cannot fit shows each row as `Header: value` lines. The pin keeps the text as you selected it.
   - Keys table: Up, Down, `j`, `k` move the cursor to the next or the previous pin. Space marks or unmarks the pin under the cursor. "Click on a `[ ]` box": mark or unmark that pin, then send the focus back. New row "Click on the text of a pin": move the cursor to that pin, then send the focus back. Mouse wheel: add "Use it to read a pin that is taller than the pane."
   - Replace the last paragraph with: a marked pin shows `[x]` and all its text is dim; one empty row separates two pins; when you remove the last pin, the pin pane closes. No `PIN 1  2/11` text.
3. In "Where it falls short":
   - Line 216 becomes: the pin keeps the text as you selected it, and a mouse selection can end with a part of the next line.
   - Line 217 becomes: the pin pane joins two lines of a paragraph when the first line was full, because the source pane wrapped there; it can join two lines that were separate when both nearly fill the source pane. Only tables drawn with box characters are drawn again; a Markdown table written with `|` and `-` stays plain text.

Write in the voice of the rest of the README: short sentences, "you", no emojis.

Verification: no new test. Run the three commands (library count stays 91), then `grep -n "PIN \|2/11\|own mark\|cursor line\|Wide characters" README.md` prints nothing.

---

## Task 7: Check by hand (the user, after the merge)

Route: the user. No agent runs these steps. They need a live Herdr session, and the plan must not restart Herdr, stop a session or run a plugin action.

1. In the linked plugin folder: `cd ~/personal/herdr-pins && git pull --ff-only && cargo build --release`.
2. Close the pin pane of a tab by hand, so the next pin starts the new viewer. Do not restart Herdr.
3. Existing pins: pin any short line to open the pane. The pins of the tab show one check box each. A pin that had all its lines marked shows `[x]`.
4. In a work pane, print a report that has a paragraph the pane wraps, a table drawn with box characters that is wider than the pin pane, and a list with a long item. Select it and press `prefix+a`.
5. Compare with the "after" picture of the spec: one `[ ]` on the first row, the paragraph joined and wrapped at words, the table drawn again to fit (or `Header: value` lines when the pin pane is very narrow), list rows hang under the item text, one empty row before the next pin.
6. Click the `[ ]` box: the pin dims and the focus goes back to the work pane. Click the body text of a pin: no mark, the focus goes back. Use the wheel on a pin that is taller than the pane.

---

## Spec coverage

| Spec item | Task |
|---|---|
| `Pin` with `lines: Vec<String>` and `marked`, no `PinLine` | 4 |
| `lines_from_text` returns `Vec<String>`, same trimming | 4 |
| `toggle_mark(pin_id)` | 4 |
| Per-line format read, pin marked only when all lines were marked, written per pin at the next edit, one test | 4 |
| Blocks: common indent from lines 2 to n, table lines, list starts with hanging rows, join rule with `W` and `MIN_WRAPPED_WIDTH`, other lines stay apart | 3 |
| `wrap_words` breaks at spaces, cuts only long words, measures with `unicode-width` | 1 |
| `draw.rs` has no helper of its own that counts characters | 5 |
| Table parse: rows split at separators when one is between two body rows, else one row per `│` line; ragged table as plain text; fit with natural widths and `MIN_COLUMN_WIDTH`, wrap in cells; redraw with the same box characters and a separator where the source had one; records | 2 (ragged as plain lines: 3) |
| No header row, check box on the first row, four spaces on the others, one gap between pins | 5 |
| `RowKind`, `RowTarget`, cursor is a pin index, no `LinePos` | 5 |
| `j`, `k`, arrows move from pin to pin and scroll to the first row of the pin | 5 |
| Wheel scrolls rows and returns the focus; tall pins are read with the wheel | 5 (behaviour stays, tests updated) |
| Space marks the pin, `x` removes it, Esc returns the focus | 4 (`Edit`), 5 (cursor) |
| Click on the check box row marks; click on a body row only moves the cursor; every click returns the focus | 5 |
| `Edit::ToggleMark { pin_id }` | 4 |
| `terminal.rs`: marked pin dim, pin under the cursor in reverse | 5 |
| `add.rs`, `clear.rs`, `restore.rs`, `viewer/mod.rs` follow the new `Pin` | 4 |
| README "How to use it": check box per pin, no `PIN 1  2/11` | 6 |
| `Cargo.toml`: `unicode-width` | 1 |
| Unit tests per part, `cargo test`, `cargo clippy --all-targets`, `cargo fmt --check` | 1 to 5 |
| Check by hand after the merge, no Herdr restart | 7 |

## Watch out for

- The join rule is a guess, as the spec says. Two full lines that were separate in the source are joined. The pin file keeps the stored lines, so a later change of the rule also repairs saved pins.
- A table with no separator between its body rows has one row per `│` line. When the source wrapped a long cell in such a table, or wrapped the header, each of those lines is drawn as a row of its own. We cannot tell a wrapped cell from the next row there.
- Joining the fragments of a cell with a space puts a space into a word or a path that the source cut in the middle.
- A table loses its indent and starts at the check box column.
- `layout_rows` lays out all pins again on each key, click and wheel turn. Pins are small, so this is cheap; do not add a cache.
