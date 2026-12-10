# herdr-pins: one check box per pin, and text that fits the pin pane

A pin showed as one check box per source line, and each line was cut at the pane edge in the middle of a word. Two things broke:

- A block of prose with a list became many small actions. We want one action per pin.
- A drawn table is wider than the pin pane, so each table line was cut and the grid was unreadable. Tables are the pins that help most.

We change the pin to one unit with one check box, and we lay out its text again for the width of the pin pane: paragraphs are joined and wrapped at words, and tables are drawn again to fit.

## Decisions

| Topic | Decision |
|---|---|
| Check boxes | One per pin, next to the first line |
| Wide table | Draw it again at the pane width, cell text wraps in its cell |
| Table that cannot fit | Show each row as `Header: value` lines |
| Prose | Join the lines of a paragraph, wrap at words |
| Look | No `PIN n` header row, one empty row between pins |
| Click | Only the check box row marks the pin. Every click returns the focus to the work pane |
| Pin files in the per-line format | Still readable. Such a pin is done only if all its lines were marked |

## Before and after

```
 BEFORE                                  AFTER
 PIN 3                       1/18        [ ] The setup is complete: the plugin
 [x] The setup is complete: the plu          is linked, the three keys are in
     gin is linked, the three keys           the configuration, and Herdr
 [ ]   diagnostics.                          applied the reload with no
 [ ]                                         diagnostics.
 [ ]   Report
 [ ]   ┌──────────────────────────           Report
     ──────┐
 [ ]   │        Item              │          ┌──────────────────┬───────────┐
     Value │                                 │ Item             │ Value     │
                                             ├──────────────────┼───────────┤
                                             │ Herdr version    │ 0.9.5     │
                                             ├──────────────────┼───────────┤
                                             │ Repository       │ ~/person  │
                                             │ folder           │ al/herdr- │
                                             │                  │ pins      │
                                             └──────────────────┴───────────┘

                                         [x] 1. Select some text ...   (dim)
```

## Design

The pin file keeps the text as it came from the clipboard. All layout is done at draw time, because it depends on the pane width, and the pane can change size.

```
 clipboard text
      |
      v
 split into lines, trim blank edges        store.rs
      |
      v
 pin file: lines + one "done" mark         store.rs
      |
      v
 group lines into blocks:                  viewer/blocks.rs
 paragraph | table | empty line
      |
      v
 fit each block to the pane width:         viewer/wrap.rs, viewer/table.rs
 wrap at words | redraw table | records
      |
      v
 rows with check box, cursor and gap       viewer/draw.rs
      |
      v
 keys, clicks, wheel                       viewer/state.rs
```

### Pin file (`src/store.rs`)

- `Pin` is `{ id, created_at, source_pane_id, lines: Vec<String>, marked: bool }`. There is no `PinLine`.
- `lines_from_text` returns `Vec<String>`. It drops `\r`, spaces at the end of each line, and blank lines at the start and the end. Blank lines inside stay.
- `toggle_mark(pin_id)` marks or unmarks the pin.
- No duplicate pins: the clipboard keeps its text after a pin, so `add` compares the lines with the pins of the tab and adds a pin only when no pin holds exactly these lines. A removed pin can be pinned again. The pane shows the newest pin at the top, and the pin file keeps the pins in the order they were pinned. `add` stores the id of its pin in `show_pin_id` in the pin file: the new pin, or the pin that already holds the text. The viewer moves its cursor to that pin, scrolls to it and removes the request, so it acts one time.
- The pin pane closes only on `q`. With no pins, after a clear or after the last `x`, it stays open and shows the hint `No pins. Select text and pin it. q closes this pane.` in dim text. After a Herdr restart, `restore` opens a pin pane only for a tab that has pins.
- `clear_requested` in the pin file is the request of the `clear` action that waits for the answer of the user.
- Per-line format: a line is read as a string or as `{ text, marked }`. The pin is `marked` when it has lines and all of them were marked. The file is written in the per-pin format at the next edit. One test covers this.

### Blocks (`src/viewer/blocks.rs`, pure)

`blocks(lines) -> Vec<Block>` with `Block::Paragraph { indent, hanging, text }`, `Block::Table(Table)` and `Block::Empty`.

- Common indent: we remove the smallest indent of lines 2 to n from all lines. Line 1 of a mouse selection can start in the middle of a line, so it does not count.
- A line that starts with a box character (`┌ ├ │ └`) is a table line. Table lines that follow each other make one table.
- A line that starts with `-`, `*`, `•` or a number and `.` or `)` starts a new paragraph. Its next rows hang under its text, not under its marker.
- Join rule: line B joins line A only when all of these are true:
  - B is not empty, not a table line and not a list start.
  - B has the same indent as A, or the indent of the text of A when A is a list start.
  - A was full: `width(A) + 1 + width(first word of B) > W`, where `W` is the width of the longest line in the pin. This means the first word of B did not fit on A, so the source pane wrapped there.
  - `W` is at least 60 columns (constant `MIN_WRAPPED_WIDTH`). A pin with only short lines was not wrapped by a pane, so we join nothing in it.
- Every other line stays a paragraph of its own. So log lines and code lines that did not fill the source pane stay apart.

### Wrap (`src/viewer/wrap.rs`, pure)

`wrap_words(text, width) -> Vec<String>` breaks at spaces, and breaks a word only when the word is longer than the width. It measures display width with the `unicode-width` crate, because a table with a wide character such as a check mark must stay aligned. `draw.rs` has no helper of its own that counts characters.

### Tables (`src/viewer/table.rs`, pure)

- Parse: each `│` line gives one text fragment per column. When the table has a separator line (`├`) between two body rows, the separator lines split the table into rows, and fragments of the same row and column are joined with a space, because the source pane wraps long cells over many lines. When the table has no separator between body rows (only the one below the header, or none), each `│` line is one row. A table whose lines do not have the same count of columns is not a table: its lines become one paragraph each, as plain text.
- Fit: each column needs its natural width, with a floor of `MIN_COLUMN_WIDTH` (8) for columns that are wider than that. If the natural widths fit the pane, we use them. If not, the columns wider than the fair share lose width until the table fits, and cell text wraps with `wrap_words`.
- Draw: the same box characters, a separator where the source had one.
- Records: when the floors do not fit, each row becomes lines of `Header: value`, wrapped at words, with one empty row between rows. The first table row gives the headers.

### Rows (`src/viewer/draw.rs`)

- No header row. The first row of a pin is `[ ] ` or `[x] ` plus the first row of its first block. All other rows have four spaces in place of the box. One `Gap` row comes between two pins.
- `RowKind`: `CheckBox { marked, under_cursor }`, `Body { marked, under_cursor }`, `Gap`.
- `RowTarget`: `CheckBox { pin_index }`, `Body { pin_index }`, `Gap`.
- The cursor is the index of a pin. There is no `LinePos`.

### Input (`src/viewer/state.rs`, `src/viewer/terminal.rs`)

| Input | Result |
|---|---|
| `j`, `k`, arrows | Move the cursor from pin to pin and scroll so the first row of the pin is visible |
| Mouse wheel | Scroll rows, then return the focus to the work pane if the wheel moved it. A pin taller than the pane is read with the wheel |
| Space | Mark or unmark the pin under the cursor |
| `x` | Remove the pin under the cursor |
| Esc | Return the focus to the work pane |
| `q` | Close the pin pane and keep the pins, return the focus to the work pane |
| Click on a check box row | Move the cursor to the pin, mark or unmark it, return the focus |
| Click on a body row | Move the cursor to the pin, return the focus |

- `Edit::ToggleMark { pin_id }`.
- Clear with a confirmation: the `clear` action removes nothing. In a tab with no pins it does nothing more. In a tab with pins it sets `clear_requested` in the pin file and moves the focus to the pin pane. If the pane is closed, it opens the pane first. The viewer shows `Clear all N pins? y = yes, other key = no` in the first row. `y` removes all pins. Any other key or a click cancels. In both cases the focus returns to the work pane. Each `add` ends a request that got no answer, also when the text is a duplicate and no pin is added.
- `terminal.rs` draws all rows of a marked pin dim, and a thin bar in a base colour of the terminal theme at the left of each row of the pin under the cursor. The bar has a column of its own at the left edge of the pane, and the rows start after it.

### Other files

- `src/commands/add.rs`, `clear.rs`, `restore.rs`, `src/viewer/mod.rs` use `lines_from_text` and the marks in code and tests. They follow the `Pin` above.
- `README.md`: the "How to use it" text describes the check box per pin and has no `PIN 1  2/11` header.
- `Cargo.toml`: `unicode-width` is a dependency.

## Tradeoffs and risks

- The join rule is a guess. It can join two lines that were separate when both nearly fill the source pane. The pin file keeps the original lines, so a later change to the rule also repairs saved pins.
- Only tables drawn with box characters are drawn again. A Markdown table written with `|` and `-` stays plain text.
- A click on body text does not mark the pin. The mark target is one row high.
- One pin has one mark. To track items one at a time, we pin each item as its own pin.

## Verification

- Unit tests, written first for each part:
  - store: per-pin format round trip, per-line format read, toggle of a pin.
  - blocks: a block with prose, a short heading, a table and bullets with continuation lines gives the expected blocks; short lines are not joined; a selection that starts in the middle of a line.
  - wrap: break at words, a word longer than the width, a wide character.
  - table: natural fit, shrink with wrapped cells, a cell that the source wrapped over two lines, records, a ragged table as plain text.
  - draw and state: check box row, body rows, gap, cursor per pin, click on a check box against click on a body row, scroll to a tall pin.
- `cargo test`, `cargo clippy --all-targets`, `cargo fmt --check`.
- By hand, after the merge: `cargo build --release` in the linked plugin folder, close the pin pane so the new viewer starts, then pin a report that holds prose, a table and a list, and compare it with the "after" picture. We do not restart Herdr.
