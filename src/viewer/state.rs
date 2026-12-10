//! What the viewer does with a key, a click or a wheel turn. Pure: each input
//! changes the cursor or the scroll offset, and returns the change to the pin
//! file and where the focus goes. The caller runs both.

use super::draw::{self, LinePos, PaneSize, Row, RowTarget};
use crate::store::{Pin, PinFile};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, MouseButton, MouseEvent, MouseEventKind};

/// Rows that one turn of the mouse wheel scrolls.
pub const WHEEL_ROWS: usize = 3;

/// A change to the pin file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    ToggleMark { pin_id: u64, line_index: usize },
    Unpin { pin_id: u64 },
}

impl Edit {
    /// Applies the edit. A pin that another writer removed first is not an error.
    pub fn apply_to(self, file: &mut PinFile) {
        match self {
            Edit::ToggleMark { pin_id, line_index } => {
                file.toggle_mark(pin_id, line_index);
            }
            Edit::Unpin { pin_id } => {
                file.unpin(pin_id);
            }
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
}

#[derive(Debug)]
pub struct ViewerState {
    pins: Vec<Pin>,
    cursor: Option<LinePos>,
    scroll: usize,
    size: PaneSize,
}

impl ViewerState {
    pub fn new(pins: Vec<Pin>, size: PaneSize) -> Self {
        let mut state = Self {
            pins: Vec::new(),
            cursor: None,
            scroll: 0,
            size,
        };
        state.set_pins(pins);
        state
    }

    pub fn pins(&self) -> &[Pin] {
        &self.pins
    }

    pub fn cursor(&self) -> Option<LinePos> {
        self.cursor
    }

    pub fn scroll(&self) -> usize {
        self.scroll
    }

    pub fn size(&self) -> PaneSize {
        self.size
    }

    pub fn visible_rows(&self) -> Vec<Row> {
        draw::draw(&self.pins, self.cursor, self.scroll, self.size)
    }

    /// Takes the newest pins. The cursor stays on the same pin when that pin
    /// still exists, else it moves to the next pin.
    pub fn set_pins(&mut self, pins: Vec<Pin>) {
        let previous = self
            .cursor
            .and_then(|cursor| Some((self.pins.get(cursor.pin_index)?.id, cursor)));
        self.pins = pins;
        let positions = line_positions(&self.pins);
        self.cursor = match previous {
            Some((pin_id, cursor)) => self
                .pins
                .iter()
                .position(|pin| pin.id == pin_id)
                .and_then(|pin_index| {
                    positions
                        .iter()
                        .filter(|position| position.pin_index == pin_index)
                        .take_while(|position| position.line_index <= cursor.line_index)
                        .last()
                        .copied()
                })
                .or_else(|| {
                    positions
                        .iter()
                        .find(|position| position.pin_index >= cursor.pin_index)
                        .copied()
                })
                .or_else(|| positions.last().copied()),
            None => positions.first().copied(),
        };
        self.clamp_scroll();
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
                focus: FocusAfter::Stays,
            },
            KeyCode::Char('x') => Outcome {
                edit: self
                    .cursor
                    .and_then(|cursor| self.pins.get(cursor.pin_index))
                    .map(|pin| Edit::Unpin { pin_id: pin.id }),
                focus: FocusAfter::Stays,
            },
            KeyCode::Esc => Outcome {
                edit: None,
                focus: FocusAfter::WorkPane,
            },
            _ => Outcome::default(),
        }
    }

    /// A click comes as `Down(Left)` and then `Up(Left)`: only the press acts.
    /// A wheel turn scrolls and asks for a focus check. Mouse moves and the
    /// other events change nothing.
    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> Outcome {
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => self.click(usize::from(mouse.row)),
            MouseEventKind::ScrollUp => {
                self.scroll = self.scroll.saturating_sub(WHEEL_ROWS);
                Self::after_wheel()
            }
            MouseEventKind::ScrollDown => {
                self.scroll += WHEEL_ROWS;
                self.clamp_scroll();
                Self::after_wheel()
            }
            _ => Outcome::default(),
        }
    }

    /// Herdr moved the focus here on the click. A click on a line marks or
    /// unmarks it; every click sends the focus back.
    fn click(&mut self, screen_row: usize) -> Outcome {
        let target = self.visible_rows().get(screen_row).map(|row| row.target);
        let edit = match target {
            Some(RowTarget::Line(position)) => {
                self.cursor = Some(position);
                self.toggle_edit(position)
            }
            Some(RowTarget::Header { .. }) | None => None,
        };
        Outcome {
            edit,
            focus: FocusAfter::WorkPane,
        }
    }

    /// A wheel turn over the pin pane can move the focus there. The caller
    /// checks which pane has the focus before it sends the focus back.
    fn after_wheel() -> Outcome {
        Outcome {
            edit: None,
            focus: FocusAfter::WorkPaneIfPinPaneFocused,
        }
    }

    fn toggle_edit(&self, position: LinePos) -> Option<Edit> {
        self.pins
            .get(position.pin_index)
            .map(|pin| Edit::ToggleMark {
                pin_id: pin.id,
                line_index: position.line_index,
            })
    }

    fn move_cursor(&mut self, step: isize) {
        let positions = line_positions(&self.pins);
        let current = self
            .cursor
            .and_then(|cursor| positions.iter().position(|position| *position == cursor));
        self.cursor = match current {
            Some(index) => positions
                .get(index.saturating_add_signed(step).min(positions.len() - 1))
                .copied(),
            None => positions.first().copied(),
        };
        self.scroll_to_cursor();
    }

    /// Scrolls so the first row of the cursor line is visible. On the first
    /// line of a pin, the header shows too.
    fn scroll_to_cursor(&mut self) {
        let Some(cursor) = self.cursor else {
            return;
        };
        let rows = draw::layout_rows(&self.pins, Some(cursor), self.size.width);
        let Some(row) = rows
            .iter()
            .position(|row| row.target == RowTarget::Line(cursor))
        else {
            return;
        };
        let height = usize::from(self.size.height).max(1);
        let top = if cursor.line_index == 0 {
            row.saturating_sub(1)
        } else {
            row
        };
        if top < self.scroll {
            self.scroll = top;
        } else if row >= self.scroll + height {
            self.scroll = row + 1 - height;
        }
    }

    fn clamp_scroll(&mut self) {
        let total_rows = draw::layout_rows(&self.pins, self.cursor, self.size.width).len();
        let last_top = total_rows.saturating_sub(usize::from(self.size.height));
        self.scroll = self.scroll.min(last_top);
    }
}

/// Every line of every pin, in screen order.
fn line_positions(pins: &[Pin]) -> Vec<LinePos> {
    pins.iter()
        .enumerate()
        .flat_map(|(pin_index, pin)| {
            (0..pin.lines.len()).map(move |line_index| LinePos {
                pin_index,
                line_index,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{PinLine, lines_from_text};
    use crossterm::event::KeyModifiers;

    fn pin(id: u64, text: &str) -> Pin {
        Pin {
            id,
            created_at: "t".into(),
            source_pane_id: None,
            lines: lines_from_text(text),
        }
    }

    /// Pin 1 with lines a, b. Pin 2 with line c. Pane 20 wide, 10 high.
    fn two_pins() -> ViewerState {
        ViewerState::new(
            vec![pin(1, "a\nb"), pin(2, "c")],
            PaneSize {
                width: 20,
                height: 10,
            },
        )
    }

    fn press(state: &mut ViewerState, code: KeyCode) -> Outcome {
        state.handle_key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn at(pin_index: usize, line_index: usize) -> Option<LinePos> {
        Some(LinePos {
            pin_index,
            line_index,
        })
    }

    #[test]
    fn down_and_j_move_across_pins_and_stop_at_the_last_line() {
        let mut state = two_pins();
        assert_eq!(state.cursor(), at(0, 0));

        press(&mut state, KeyCode::Down);
        assert_eq!(state.cursor(), at(0, 1));
        press(&mut state, KeyCode::Char('j'));
        assert_eq!(state.cursor(), at(1, 0));
        press(&mut state, KeyCode::Char('j'));
        assert_eq!(state.cursor(), at(1, 0));
    }

    #[test]
    fn up_and_k_stop_at_the_first_line() {
        let mut state = two_pins();
        press(&mut state, KeyCode::Down);

        press(&mut state, KeyCode::Up);
        assert_eq!(state.cursor(), at(0, 0));
        press(&mut state, KeyCode::Char('k'));
        assert_eq!(state.cursor(), at(0, 0));
    }

    #[test]
    fn space_toggles_the_line_under_the_cursor() {
        let mut state = two_pins();
        press(&mut state, KeyCode::Down);

        let outcome = press(&mut state, KeyCode::Char(' '));

        assert_eq!(
            outcome,
            Outcome {
                edit: Some(Edit::ToggleMark {
                    pin_id: 1,
                    line_index: 1
                }),
                focus: FocusAfter::Stays
            }
        );
    }

    #[test]
    fn x_unpins_the_pin_under_the_cursor() {
        let mut state = two_pins();
        press(&mut state, KeyCode::Down);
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
                focus: FocusAfter::WorkPane
            }
        );
        assert_eq!(press(&mut state, KeyCode::Char('q')), Outcome::default());
    }

    #[test]
    fn key_release_is_ignored() {
        let mut state = two_pins();
        let mut release = KeyEvent::new(KeyCode::Down, KeyModifiers::NONE);
        release.kind = KeyEventKind::Release;

        assert_eq!(state.handle_key(release), Outcome::default());
        assert_eq!(state.cursor(), at(0, 0));
    }

    #[test]
    fn moving_the_cursor_scrolls_to_keep_it_visible() {
        let mut state = ViewerState::new(
            vec![pin(1, "a\nb\nc\nd\ne")],
            PaneSize {
                width: 20,
                height: 3,
            },
        );

        for _ in 0..4 {
            press(&mut state, KeyCode::Down);
        }
        assert_eq!(state.cursor(), at(0, 4));
        assert_eq!(state.scroll(), 3);

        for _ in 0..4 {
            press(&mut state, KeyCode::Up);
        }
        assert_eq!(state.scroll(), 0);
    }

    /// A pin of 5 lines is 6 rows (header plus 5 lines). Scroll 3 in a pane of
    /// height 3 shows the last 3 rows.
    #[test]
    fn scroll_never_goes_past_the_last_screenful_of_rows() {
        let five_lines = || vec![pin(1, "a\nb\nc\nd\ne")];
        let mut state = ViewerState::new(
            five_lines(),
            PaneSize {
                width: 20,
                height: 3,
            },
        );
        for _ in 0..4 {
            press(&mut state, KeyCode::Down);
        }
        assert_eq!(state.scroll(), 3);

        // 1 line is 2 rows, which fit in the pane: scroll 3 would draw nothing.
        state.set_pins(vec![pin(1, "a")]);
        assert_eq!(state.scroll(), 0);
        assert_eq!(state.visible_rows().len(), 2);

        // Back to 6 rows, cursor on the last line, scroll 3 again.
        state.set_pins(five_lines());
        for _ in 0..4 {
            press(&mut state, KeyCode::Down);
        }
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
            Some(RowTarget::Line(LinePos {
                pin_index: 0,
                line_index: 4
            }))
        );
    }

    #[test]
    fn new_pins_keep_the_cursor_on_the_same_pin() {
        let mut state = two_pins();
        press(&mut state, KeyCode::Down);
        press(&mut state, KeyCode::Down);
        assert_eq!(state.cursor(), at(1, 0));

        state.set_pins(vec![pin(2, "c")]);
        assert_eq!(state.cursor(), at(0, 0));

        state.set_pins(vec![pin(3, "d")]);
        assert_eq!(state.cursor(), at(0, 0));

        state.set_pins(Vec::new());
        assert_eq!(state.cursor(), None);
    }

    #[test]
    fn edit_apply_to_changes_the_pin_file() {
        let mut file = PinFile::default();
        file.append(lines_from_text("a\nb"), None, "t".into());

        Edit::ToggleMark {
            pin_id: 1,
            line_index: 1,
        }
        .apply_to(&mut file);
        assert_eq!(
            file.pins[0].lines[1],
            PinLine {
                text: "b".into(),
                marked: true
            }
        );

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
    fn click_on_a_line_marks_it_moves_the_cursor_and_returns_the_focus() {
        let mut state = two_pins();

        let outcome = click(&mut state, 4);

        assert_eq!(
            outcome,
            Outcome {
                edit: Some(Edit::ToggleMark {
                    pin_id: 2,
                    line_index: 0
                }),
                focus: FocusAfter::WorkPane
            }
        );
        assert_eq!(state.cursor(), at(1, 0));
    }

    #[test]
    fn click_on_a_header_or_below_the_rows_only_returns_the_focus() {
        let mut state = two_pins();
        let only_focus = Outcome {
            edit: None,
            focus: FocusAfter::WorkPane,
        };

        assert_eq!(click(&mut state, 0), only_focus);
        assert_eq!(click(&mut state, 9), only_focus);
        assert_eq!(state.cursor(), at(0, 0));
    }

    #[test]
    fn click_counts_rows_from_the_scroll_offset() {
        let mut state = ViewerState::new(
            vec![pin(1, "a\nb\nc\nd\ne")],
            PaneSize {
                width: 20,
                height: 3,
            },
        );
        state.handle_mouse(mouse(MouseEventKind::ScrollDown, 0));
        assert_eq!(state.scroll(), 3);

        let outcome = click(&mut state, 0);

        assert_eq!(
            outcome.edit,
            Some(Edit::ToggleMark {
                pin_id: 1,
                line_index: 2
            })
        );
    }

    #[test]
    fn wheel_scrolls_stops_at_both_ends_and_asks_for_a_focus_check() {
        let mut state = ViewerState::new(
            vec![pin(1, "a\nb\nc\nd\ne\nf\ng")],
            PaneSize {
                width: 20,
                height: 3,
            },
        );
        let focus_check = Outcome {
            edit: None,
            focus: FocusAfter::WorkPaneIfPinPaneFocused,
        };

        assert_eq!(
            state.handle_mouse(mouse(MouseEventKind::ScrollDown, 0)),
            focus_check
        );
        assert_eq!(state.scroll(), 3);
        state.handle_mouse(mouse(MouseEventKind::ScrollDown, 0));
        assert_eq!(state.scroll(), 5);
        state.handle_mouse(mouse(MouseEventKind::ScrollUp, 0));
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
        assert_eq!(state.cursor(), at(0, 0));
        assert_eq!(state.scroll(), 0);
    }
}
