//! What the viewer does with a key, a click or a wheel turn. Pure: each input
//! changes the cursor or the scroll offset, and returns the change to the pin
//! file and where the focus goes. The caller runs both.

use super::draw::{self, PaneSize, Row, RowKind, RowTarget};
use crate::store::{Pin, PinFile};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, MouseButton, MouseEvent, MouseEventKind};

/// Rows that one turn of the mouse wheel scrolls.
pub const WHEEL_ROWS: usize = 3;

/// What a pane with no pins shows.
pub const NO_PINS_HINT: &str = "No pins. Select text and pin it. q closes this pane.";

/// A change to the pin file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    ToggleMark {
        pin_id: u64,
    },
    Unpin {
        pin_id: u64,
    },
    /// The user said yes to the clear request.
    ClearAll,
    /// The user said no to the clear request.
    CancelClear,
}

impl Edit {
    /// Applies the edit. A pin that another writer removed first is not an error.
    pub fn apply_to(self, file: &mut PinFile) {
        match self {
            Edit::ToggleMark { pin_id } => {
                file.toggle_mark(pin_id);
            }
            Edit::Unpin { pin_id } => {
                file.unpin(pin_id);
            }
            Edit::ClearAll => file.clear(),
            Edit::CancelClear => file.clear_requested = false,
        }
    }
}

/// Where the focus goes after an input.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum FocusAfter {
    /// The focus stays where it is.
    #[default]
    Stays,
    /// Back to the work pane. Esc and a click come from the pin pane, so the
    /// pin pane has the focus.
    WorkPane,
    /// Back to the work pane only when the pin pane has the focus. A wheel turn
    /// over the pin pane can move the focus there, or leave it in another pane.
    WorkPaneIfPinPaneFocused,
}

/// What the viewer must do after an input.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    pub edit: Option<Edit>,
    pub focus: FocusAfter,
    /// The viewer exits and Herdr closes the pin pane. Only `q` asks for
    /// this: a pane with no pins stays open. The pins stay in the
    /// pin file, so the next `add` shows them again.
    pub close_pane: bool,
}

#[derive(Debug)]
pub struct ViewerState {
    pins: Vec<Pin>,
    /// The index of the pin under the cursor. None only when there are no pins.
    cursor: Option<usize>,
    scroll: usize,
    size: PaneSize,
    /// `clear` asked to remove all pins: the viewer shows the question, and
    /// the next key or click is the answer.
    clear_requested: bool,
}

impl ViewerState {
    pub fn new(pins: Vec<Pin>, size: PaneSize) -> Self {
        let mut state = Self {
            pins: Vec::new(),
            cursor: None,
            scroll: 0,
            size,
            clear_requested: false,
        };
        state.set_pins(pins);
        state
    }

    pub fn pins(&self) -> &[Pin] {
        &self.pins
    }

    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    pub fn scroll(&self) -> usize {
        self.scroll
    }

    pub fn size(&self) -> PaneSize {
        self.size
    }

    pub fn clear_requested(&self) -> bool {
        self.clear_requested
    }

    pub fn set_clear_requested(&mut self, clear_requested: bool) {
        self.clear_requested = clear_requested;
    }

    /// The rows on the screen. While a clear request waits for its answer,
    /// the question takes the first row and the pins follow.
    pub fn visible_rows(&self) -> Vec<Row> {
        if self.pins.is_empty() {
            return vec![Row {
                text: NO_PINS_HINT.to_string(),
                kind: RowKind::Hint,
                target: RowTarget::Gap,
            }];
        }
        if !self.clear_requested {
            return draw::draw(&self.pins, self.cursor, self.scroll, self.size);
        }
        let pins_area = PaneSize {
            width: self.size.width,
            height: self.size.height.saturating_sub(1),
        };
        let mut rows = vec![self.clear_question()];
        rows.extend(draw::draw(&self.pins, self.cursor, self.scroll, pins_area));
        rows
    }

    fn clear_question(&self) -> Row {
        let count = self.pins.len();
        let pins = if count == 1 { "pin" } else { "pins" };
        Row {
            text: format!("Clear all {count} {pins}? y = yes, other key = no"),
            kind: RowKind::Prompt,
            target: RowTarget::Gap,
        }
    }

    /// The next key or click after a clear request is its answer: only `y`
    /// removes the pins. The focus goes back to the work pane in both cases.
    fn answer_clear_request(confirmed: bool) -> Outcome {
        Outcome {
            edit: Some(if confirmed {
                Edit::ClearAll
            } else {
                Edit::CancelClear
            }),
            focus: FocusAfter::WorkPane,
            close_pane: false,
        }
    }

    /// Takes the newest pins. The cursor stays on the same pin when that pin
    /// still exists, else it keeps its index, cut to the last pin.
    pub fn set_pins(&mut self, pins: Vec<Pin>) {
        let previous_cursor = self.cursor;
        let previous_pin_id = previous_cursor
            .and_then(|pin_index| self.pins.get(pin_index))
            .map(|pin| pin.id);
        self.pins = pins;
        self.cursor = self.cursor_after_new_pins(previous_cursor, previous_pin_id);
        self.clamp_scroll();
    }

    /// The index of the pin with the previous id, else the previous index cut
    /// to the last pin, else the first pin. None when there are no pins.
    fn cursor_after_new_pins(
        &self,
        previous_cursor: Option<usize>,
        previous_pin_id: Option<u64>,
    ) -> Option<usize> {
        let last_pin = self.pins.len().checked_sub(1)?;
        let same_pin =
            previous_pin_id.and_then(|pin_id| self.pins.iter().position(|pin| pin.id == pin_id));
        let same_index = previous_cursor.map(|pin_index| pin_index.min(last_pin));
        Some(same_pin.or(same_index).unwrap_or(0))
    }

    pub fn resize(&mut self, size: PaneSize) {
        self.size = size;
        self.clamp_scroll();
        self.scroll_to_cursor();
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Outcome {
        if key.kind == KeyEventKind::Release {
            return Outcome::default();
        }
        if self.clear_requested {
            return Self::answer_clear_request(key.code == KeyCode::Char('y'));
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.move_cursor(-1);
                Outcome::default()
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.move_cursor(1);
                Outcome::default()
            }
            KeyCode::Char(' ') => Outcome {
                edit: self.cursor.and_then(|cursor| self.toggle_edit(cursor)),
                ..Outcome::default()
            },
            KeyCode::Char('x') => Outcome {
                edit: self
                    .cursor
                    .and_then(|pin_index| self.pins.get(pin_index))
                    .map(|pin| Edit::Unpin { pin_id: pin.id }),
                focus: FocusAfter::Stays,
                close_pane: false,
            },
            KeyCode::Esc => Outcome {
                focus: FocusAfter::WorkPane,
                ..Outcome::default()
            },
            KeyCode::Char('q') => Outcome {
                focus: FocusAfter::WorkPane,
                close_pane: true,
                ..Outcome::default()
            },
            _ => Outcome::default(),
        }
    }

    /// A click comes as `Down(Left)` and then `Up(Left)`: only the press acts.
    /// A wheel turn scrolls and asks for a focus check. Mouse moves and the
    /// other events change nothing.
    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> Outcome {
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) if self.clear_requested => {
                Self::answer_clear_request(false)
            }
            MouseEventKind::Down(MouseButton::Left) => self.click(usize::from(mouse.row)),
            MouseEventKind::ScrollUp => {
                self.scroll = self.scroll.saturating_sub(WHEEL_ROWS);
                self.after_wheel()
            }
            MouseEventKind::ScrollDown => {
                self.scroll += WHEEL_ROWS;
                self.clamp_scroll();
                self.after_wheel()
            }
            _ => Outcome::default(),
        }
    }

    /// Herdr moved the focus here on the click. A click on a check box marks
    /// or unmarks its pin, a click on a pin moves the cursor to it, and every
    /// click sends the focus back.
    fn click(&mut self, screen_row: usize) -> Outcome {
        let target = self.visible_rows().get(screen_row).map(|row| row.target);
        let edit = match target {
            Some(RowTarget::CheckBox { pin_index }) => {
                self.cursor = Some(pin_index);
                self.toggle_edit(pin_index)
            }
            Some(RowTarget::Body { pin_index }) => {
                self.cursor = Some(pin_index);
                None
            }
            Some(RowTarget::Gap) | None => None,
        };
        Outcome {
            edit,
            focus: FocusAfter::WorkPane,
            close_pane: false,
        }
    }

    /// A wheel turn over the pin pane can move the focus there. The caller
    /// checks which pane has the focus before it sends the focus back.
    fn after_wheel(&self) -> Outcome {
        if self.clear_requested {
            // The question waits for its answer, so the focus stays here.
            return Outcome::default();
        }
        Outcome {
            edit: None,
            focus: FocusAfter::WorkPaneIfPinPaneFocused,
            close_pane: false,
        }
    }

    fn toggle_edit(&self, pin_index: usize) -> Option<Edit> {
        self.pins
            .get(pin_index)
            .map(|pin| Edit::ToggleMark { pin_id: pin.id })
    }

    /// Moves the cursor `step` pins, held between the first and the last pin.
    fn move_cursor(&mut self, step: isize) {
        let last_pin = self.pins.len().saturating_sub(1);
        self.cursor = self
            .cursor
            .map(|pin_index| pin_index.saturating_add_signed(step).min(last_pin));
        self.scroll_to_cursor();
    }

    /// Moves the cursor to the pin with this id and scrolls to it. A pin that
    /// is gone changes nothing.
    pub fn move_cursor_to_pin(&mut self, pin_id: u64) {
        if let Some(pin_index) = self.pins.iter().position(|pin| pin.id == pin_id) {
            self.cursor = Some(pin_index);
            self.scroll_to_cursor();
        }
    }

    /// Scrolls so the first row of the cursor pin is visible, and shows as
    /// much of the pin below it as fits.
    fn scroll_to_cursor(&mut self) {
        let Some(cursor) = self.cursor else {
            return;
        };
        let rows = draw::layout_rows(&self.pins, Some(cursor), self.size.width);
        let is_cursor_row = |row: &Row| pin_index_of(row.target) == Some(cursor);
        let (Some(first_row), Some(last_row)) = (
            rows.iter().position(is_cursor_row),
            rows.iter().rposition(is_cursor_row),
        ) else {
            return;
        };
        let height = usize::from(self.size.height).max(1);
        if first_row < self.scroll {
            self.scroll = first_row;
        } else if last_row >= self.scroll + height {
            self.scroll = first_row.min(last_row + 1 - height);
        }
    }

    fn clamp_scroll(&mut self) {
        let total_rows = draw::layout_rows(&self.pins, self.cursor, self.size.width).len();
        let last_top = total_rows.saturating_sub(usize::from(self.size.height));
        self.scroll = self.scroll.min(last_top);
    }
}

/// The pin that a row belongs to. A gap row belongs to no pin.
fn pin_index_of(target: RowTarget) -> Option<usize> {
    match target {
        RowTarget::CheckBox { pin_index } | RowTarget::Body { pin_index } => Some(pin_index),
        RowTarget::Gap => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::lines_from_text;
    use crossterm::event::KeyModifiers;

    fn pin(id: u64, text: &str) -> Pin {
        Pin {
            id,
            created_at: "t".into(),
            source_pane_id: None,
            lines: lines_from_text(text),
            marked: false,
        }
    }

    /// Pin 1 with lines a, b. Pin 2 with line c. Pane 20 wide, 10 high. The
    /// rows are `[ ] a`, `    b`, a gap and `[ ] c`.
    fn two_pins() -> ViewerState {
        ViewerState::new(
            vec![pin(1, "a\nb"), pin(2, "c")],
            PaneSize {
                width: 20,
                height: 10,
            },
        )
    }

    /// Pins with ids 1, 2, ... in a pane 20 wide and `height` high.
    fn viewer(pin_texts: &[&str], height: u16) -> ViewerState {
        ViewerState::new(pins(pin_texts), PaneSize { width: 20, height })
    }

    fn pins(pin_texts: &[&str]) -> Vec<Pin> {
        (1..)
            .zip(pin_texts)
            .map(|(id, text)| pin(id, text))
            .collect()
    }

    fn press(state: &mut ViewerState, code: KeyCode) -> Outcome {
        state.handle_key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn at(pin_index: usize) -> Option<usize> {
        Some(pin_index)
    }

    #[test]
    fn down_and_j_move_from_pin_to_pin_and_stop_at_the_last_pin() {
        let mut state = two_pins();
        assert_eq!(state.cursor(), at(0));

        press(&mut state, KeyCode::Down);
        assert_eq!(state.cursor(), at(1));
        press(&mut state, KeyCode::Char('j'));
        assert_eq!(state.cursor(), at(1));
    }

    #[test]
    fn up_and_k_stop_at_the_first_pin() {
        let mut state = two_pins();
        press(&mut state, KeyCode::Down);

        press(&mut state, KeyCode::Up);
        assert_eq!(state.cursor(), at(0));
        press(&mut state, KeyCode::Char('k'));
        assert_eq!(state.cursor(), at(0));
    }

    #[test]
    fn space_toggles_the_pin_under_the_cursor() {
        let mut state = two_pins();
        press(&mut state, KeyCode::Down);

        let outcome = press(&mut state, KeyCode::Char(' '));

        assert_eq!(
            outcome,
            Outcome {
                edit: Some(Edit::ToggleMark { pin_id: 2 }),
                focus: FocusAfter::Stays,
                close_pane: false,
            }
        );
    }

    #[test]
    fn x_unpins_the_pin_under_the_cursor() {
        let mut state = two_pins();
        press(&mut state, KeyCode::Down);

        let outcome = press(&mut state, KeyCode::Char('x'));

        assert_eq!(outcome.edit, Some(Edit::Unpin { pin_id: 2 }));
    }

    #[test]
    fn esc_asks_to_return_the_focus_and_other_keys_do_nothing() {
        let mut state = two_pins();

        assert_eq!(
            press(&mut state, KeyCode::Esc),
            Outcome {
                edit: None,
                focus: FocusAfter::WorkPane,
                close_pane: false,
            }
        );
        assert_eq!(press(&mut state, KeyCode::Char('z')), Outcome::default());
    }

    #[test]
    fn q_asks_to_close_the_pane_and_return_the_focus_and_keeps_the_pins() {
        let mut state = two_pins();

        assert_eq!(
            press(&mut state, KeyCode::Char('q')),
            Outcome {
                edit: None,
                focus: FocusAfter::WorkPane,
                close_pane: true,
            }
        );
        assert_eq!(state.pins().len(), 2);
    }

    #[test]
    fn key_release_is_ignored() {
        let mut state = two_pins();
        let mut release = KeyEvent::new(KeyCode::Down, KeyModifiers::NONE);
        release.kind = KeyEventKind::Release;

        assert_eq!(state.handle_key(release), Outcome::default());
        assert_eq!(state.cursor(), at(0));
    }

    #[test]
    fn moving_the_cursor_shows_the_first_row_of_the_pin_and_as_much_of_it_as_fits() {
        // Rows 0 to 7, gaps at 2 and 5.
        let mut state = viewer(&["a\nb", "c\nd", "e\nf"], 4);

        press(&mut state, KeyCode::Char('j'));
        assert_eq!(state.scroll(), 1);
        press(&mut state, KeyCode::Char('j'));
        assert_eq!(state.scroll(), 4);
        press(&mut state, KeyCode::Char('k'));
        assert_eq!(state.scroll(), 3);
        press(&mut state, KeyCode::Char('k'));
        assert_eq!(state.scroll(), 0);

        // A pin taller than the pane: its check box row comes first.
        let mut state = viewer(&["x", "a\nb\nc\nd\ne\nf"], 4);

        press(&mut state, KeyCode::Char('j'));
        assert_eq!(state.scroll(), 2);
        assert_eq!(
            state.visible_rows().first().map(|row| row.target),
            Some(RowTarget::CheckBox { pin_index: 1 })
        );
        press(&mut state, KeyCode::Char('k'));
        assert_eq!(state.scroll(), 0);
    }

    /// Pins `a` and `b c d e` are 6 rows: `[ ] a`, a gap, then 4 rows.
    #[test]
    fn scroll_never_goes_past_the_last_screenful_of_rows() {
        let both_pins = || pins(&["a", "b\nc\nd\ne"]);
        let mut state = ViewerState::new(
            both_pins(),
            PaneSize {
                width: 20,
                height: 3,
            },
        );
        press(&mut state, KeyCode::Char('j'));
        assert_eq!(state.scroll(), 2);
        state.handle_mouse(mouse(MouseEventKind::ScrollDown, 0));
        assert_eq!(state.scroll(), 3);

        // 1 row fits in the pane: scroll 3 would draw nothing.
        state.set_pins(pins(&["a"]));
        assert_eq!(state.cursor(), at(0));
        assert_eq!(state.scroll(), 0);
        assert_eq!(state.visible_rows().len(), 1);

        // Back to 6 rows and the last screenful.
        state.set_pins(both_pins());
        press(&mut state, KeyCode::Char('j'));
        state.handle_mouse(mouse(MouseEventKind::ScrollDown, 0));
        assert_eq!(state.scroll(), 3);

        // Height 5 shows rows 1 to 5. Scroll 3 would leave 2 rows empty at
        // the bottom, so the scroll drops to 6 - 5 = 1.
        state.resize(PaneSize {
            width: 20,
            height: 5,
        });
        assert_eq!(state.scroll(), 1);
        let rows = state.visible_rows();
        assert_eq!(rows.len(), 5);
        assert_eq!(
            rows.last().map(|row| row.target),
            Some(RowTarget::Body { pin_index: 1 })
        );
    }

    #[test]
    fn new_pins_keep_the_cursor_on_the_same_pin() {
        let mut state = two_pins();
        press(&mut state, KeyCode::Down);
        assert_eq!(state.cursor(), at(1));

        state.set_pins(vec![pin(2, "c")]);
        assert_eq!(state.cursor(), at(0));

        state.set_pins(vec![pin(3, "d")]);
        assert_eq!(state.cursor(), at(0));

        state.set_pins(Vec::new());
        assert_eq!(state.cursor(), None);

        // Pin 2 under the cursor goes away: the cursor keeps its index.
        let mut state = viewer(&["a", "b", "c"], 10);
        press(&mut state, KeyCode::Down);
        state.set_pins(vec![pin(1, "a"), pin(3, "c")]);
        assert_eq!(state.cursor(), at(1));
    }

    #[test]
    fn edit_apply_to_changes_the_pin_file() {
        let mut file = PinFile::default();
        file.append(lines_from_text("a\nb"), None, "t".into());

        Edit::ToggleMark { pin_id: 1 }.apply_to(&mut file);
        assert!(file.pins[0].marked);

        Edit::Unpin { pin_id: 1 }.apply_to(&mut file);
        assert!(file.pins.is_empty());
    }

    fn mouse(kind: MouseEventKind, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column: 2,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn click(state: &mut ViewerState, row: u16) -> Outcome {
        state.handle_mouse(mouse(MouseEventKind::Down(MouseButton::Left), row))
    }

    #[test]
    fn click_on_a_check_box_marks_the_pin_moves_the_cursor_and_returns_the_focus() {
        let mut state = two_pins();

        let outcome = click(&mut state, 3);

        assert_eq!(
            outcome,
            Outcome {
                edit: Some(Edit::ToggleMark { pin_id: 2 }),
                focus: FocusAfter::WorkPane,
                close_pane: false,
            }
        );
        assert_eq!(state.cursor(), at(1));
    }

    #[test]
    fn click_on_a_body_row_a_gap_or_below_the_rows_does_not_mark() {
        // Rows `[ ] a`, a gap, `[ ] b`, `    c`.
        let mut state = viewer(&["a", "b\nc"], 10);
        let only_focus = Outcome {
            edit: None,
            focus: FocusAfter::WorkPane,
            close_pane: false,
        };

        assert_eq!(click(&mut state, 3), only_focus);
        assert_eq!(state.cursor(), at(1));

        assert_eq!(click(&mut state, 1), only_focus);
        assert_eq!(click(&mut state, 9), only_focus);
        assert_eq!(state.cursor(), at(1));
    }

    #[test]
    fn click_counts_rows_from_the_scroll_offset() {
        // 7 rows: 5 rows of pin 1, a gap, `[ ] f`.
        let mut state = viewer(&["a\nb\nc\nd\ne", "f"], 3);
        state.handle_mouse(mouse(MouseEventKind::ScrollDown, 0));
        state.handle_mouse(mouse(MouseEventKind::ScrollDown, 0));
        assert_eq!(state.scroll(), 4);

        let outcome = click(&mut state, 2);

        assert_eq!(outcome.edit, Some(Edit::ToggleMark { pin_id: 2 }));
    }

    #[test]
    fn wheel_scrolls_stops_at_both_ends_and_asks_for_a_focus_check() {
        // 7 rows in a pane 3 high: the last screenful starts at row 4.
        let mut state = viewer(&["a\nb\nc\nd\ne\nf\ng"], 3);
        let focus_check = Outcome {
            edit: None,
            focus: FocusAfter::WorkPaneIfPinPaneFocused,
            close_pane: false,
        };

        assert_eq!(
            state.handle_mouse(mouse(MouseEventKind::ScrollDown, 0)),
            focus_check
        );
        assert_eq!(state.scroll(), 3);
        state.handle_mouse(mouse(MouseEventKind::ScrollDown, 0));
        assert_eq!(state.scroll(), 4);
        state.handle_mouse(mouse(MouseEventKind::ScrollUp, 0));
        assert_eq!(state.scroll(), 1);
        assert_eq!(
            state.handle_mouse(mouse(MouseEventKind::ScrollUp, 0)),
            focus_check
        );
        assert_eq!(state.scroll(), 0);
    }

    #[test]
    fn mouse_move_and_button_release_change_nothing() {
        let mut state = two_pins();

        let moved = state.handle_mouse(mouse(MouseEventKind::Moved, 1));
        let released = state.handle_mouse(mouse(MouseEventKind::Up(MouseButton::Left), 1));

        assert_eq!(moved, Outcome::default());
        assert_eq!(released, Outcome::default());
        assert_eq!(state.cursor(), at(0));
        assert_eq!(state.scroll(), 0);
    }

    #[test]
    fn clear_request_shows_the_question_above_the_pins_and_only_y_clears() {
        let mut state = two_pins();
        state.set_clear_requested(true);

        let rows = state.visible_rows();
        assert_eq!(rows[0].text, "Clear all 2 pins? y = yes, other key = no");
        assert_eq!(rows[0].kind, RowKind::Prompt);
        assert_eq!(rows[1].text, "[ ] a");

        let answer = |edit| Outcome {
            edit: Some(edit),
            focus: FocusAfter::WorkPane,
            close_pane: false,
        };
        assert_eq!(
            press(&mut state, KeyCode::Char('y')),
            answer(Edit::ClearAll)
        );
        // `x` and `q` are answers too: they do not unpin and do not close.
        assert_eq!(
            press(&mut state, KeyCode::Char('x')),
            answer(Edit::CancelClear)
        );
        assert_eq!(
            press(&mut state, KeyCode::Char('q')),
            answer(Edit::CancelClear)
        );
        // A click on the check box row of pin 1 is a no, and marks nothing.
        assert_eq!(click(&mut state, 1), answer(Edit::CancelClear));
    }

    #[test]
    fn clear_answers_change_the_pin_file() {
        let mut file = PinFile::default();
        file.append(lines_from_text("a"), None, "t".into());
        file.clear_requested = true;

        let mut cancelled = file.clone();
        Edit::CancelClear.apply_to(&mut cancelled);
        assert_eq!(cancelled.pins.len(), 1);
        assert!(!cancelled.clear_requested);

        Edit::ClearAll.apply_to(&mut file);
        assert!(file.pins.is_empty());
        assert!(!file.clear_requested);
    }

    #[test]
    fn question_for_one_pin_uses_the_singular_and_takes_one_row_of_the_pane() {
        // 7 rows of pin text in a pane 3 high: the question and 2 pin rows.
        let mut state = viewer(&["a\nb\nc\nd\ne\nf\ng"], 3);
        state.set_clear_requested(true);

        let rows = state.visible_rows();

        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].text, "Clear all 1 pin? y = yes, other key = no");
        assert_eq!(rows[2].text, "    b");
    }

    #[test]
    fn move_cursor_to_pin_goes_to_that_pin_and_scrolls_it_into_view() {
        // Rows: `[ ] a`, a gap, `[ ] b`, a gap, `[ ] c`. The pane is 2 high.
        let mut state = viewer(&["a", "b", "c"], 2);

        // The last screenful is rows 3 and 4: a gap and `[ ] c`.
        state.move_cursor_to_pin(3);
        assert_eq!(state.cursor(), at(2));
        assert_eq!(state.scroll(), 3);

        state.move_cursor_to_pin(1);
        assert_eq!(state.cursor(), at(0));
        assert_eq!(state.scroll(), 0);

        state.move_cursor_to_pin(9);
        assert_eq!(state.cursor(), at(0));
    }
}
