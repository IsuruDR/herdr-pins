//! `view`: the pin pane. Draws the pins of the tab, redraws when the pin file
//! changes, and reacts to keys and the mouse. Exits only on `q`, and Herdr
//! then closes the pane. A tab with no pins shows a hint.

pub mod blocks;
pub mod draw;
pub mod state;
pub mod table;
mod terminal;
pub mod wrap;

use crate::config;
use crate::env::PluginEnv;
use crate::herdr::{Herdr, ResizeDirection};
use crate::store::{Pin, PinStore};
use crossterm::event::{self, Event, MouseEventKind};
use notify::{RecursiveMode, Watcher};
use state::{FocusAfter, Outcome, ViewerState};
use std::error::Error;
use std::sync::mpsc;
use std::time::Duration;

enum Input {
    PinFileChanged,
    Terminal(Event),
}

pub fn run(env: &PluginEnv, herdr: &impl Herdr) -> Result<(), Box<dyn Error>> {
    let tab_id = env.tab_id.as_deref().ok_or("Herdr gave no tab id")?;
    let store = env.pin_store(tab_id)?;
    let file = store.load()?;
    // Workaround. Assumption: Herdr gives this pane its split size a short
    // time after the process starts; on Herdr 0.9.0 the size at start was the
    // whole tab. The first poll creates crossterm's event reader and its
    // SIGWINCH handler, so a size change after this line arrives as
    // Event::Resize, and a change before it shows in the size read below.
    // Rejected: a fixed sleep before the size read, which guesses the timing.
    event::poll(Duration::ZERO)?;
    set_width(env, herdr);

    let (sender, inputs) = mpsc::channel();
    let watch_sender = sender.clone();
    // Any change in the tabs folder can be ours. Reading the pin file again is
    // cheap, and the path in the event differs between platforms.
    let mut watcher = notify::recommended_watcher(move |_: notify::Result<notify::Event>| {
        let _ = watch_sender.send(Input::PinFileChanged);
    })?;
    watcher.watch(store.tabs_dir(), RecursiveMode::NonRecursive)?;
    std::thread::spawn(move || {
        while let Ok(event) = event::read() {
            if sender.send(Input::Terminal(event)).is_err() {
                break;
            }
        }
    });

    let mut screen = terminal::Screen::enter()?;
    let mut state = ViewerState::new(newest_first(file.pins), screen.size()?);
    state.set_clear_requested(file.clear_requested);
    show_requested_pin(file.show_pin_id, &mut state, &store)?;
    screen.render(&state)?;
    for input in inputs {
        let outcome = match input {
            Input::PinFileChanged => {
                if let Ok(file) = store.load() {
                    state.set_clear_requested(file.clear_requested);
                    let pins = newest_first(file.pins);
                    if pins != state.pins() {
                        state.set_pins(pins);
                    }
                    show_requested_pin(file.show_pin_id, &mut state, &store)?;
                }
                Outcome::default()
            }
            Input::Terminal(Event::Key(key)) => state.handle_key(key),
            Input::Terminal(Event::Mouse(mouse)) if mouse.kind == MouseEventKind::Moved => continue,
            Input::Terminal(Event::Mouse(mouse)) => state.handle_mouse(mouse),
            Input::Terminal(Event::Resize(width, height)) => {
                state.resize(terminal::rows_area(width, height));
                Outcome::default()
            }
            Input::Terminal(_) => Outcome::default(),
        };
        apply(outcome, &mut state, &store, herdr, env.pane_id.as_deref())?;
        if outcome.close_pane {
            break;
        }
        screen.render(&state)?;
    }
    Ok(())
}

/// The pins in the order of the pane: the newest pin at the top. The pin file
/// keeps them in the order they were pinned.
fn newest_first(mut pins: Vec<Pin>) -> Vec<Pin> {
    pins.reverse();
    pins
}

/// Moves the cursor to the pin that `add` asked to show, and removes the
/// request from the pin file, so it acts one time.
fn show_requested_pin(
    show_pin_id: Option<u64>,
    state: &mut ViewerState,
    store: &PinStore,
) -> std::io::Result<()> {
    let Some(pin_id) = show_pin_id else {
        return Ok(());
    };
    state.move_cursor_to_pin(pin_id);
    store.update(|file| file.show_pin_id = None)
}

/// Writes the edit to the pin file and moves the focus as the outcome asks.
/// `own_pane_id` is the pin pane: `HERDR_PANE_ID` of the viewer process.
fn apply(
    outcome: Outcome,
    state: &mut ViewerState,
    store: &PinStore,
    herdr: &impl Herdr,
    own_pane_id: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    if let Some(edit) = outcome.edit {
        let file = store.update(|file| {
            edit.apply_to(file);
            file.clone()
        })?;
        state.set_clear_requested(file.clear_requested);
        state.set_pins(newest_first(file.pins));
    }
    let send_focus_back = match outcome.focus {
        FocusAfter::Stays => false,
        FocusAfter::WorkPane => true,
        FocusAfter::WorkPaneIfPinPaneFocused => pin_pane_has_focus(own_pane_id, herdr),
    };
    if send_focus_back {
        return_focus(store, herdr);
    }
    Ok(())
}

/// True when `herdr pane list` reports the pin pane as the focused pane. When
/// Herdr does not answer, or the viewer does not know its own id, the answer
/// is false and the focus stays where it is.
fn pin_pane_has_focus(own_pane_id: Option<&str>, herdr: &impl Herdr) -> bool {
    let Some(own_pane_id) = own_pane_id else {
        return false;
    };
    herdr.list_panes().is_ok_and(|panes| {
        panes
            .iter()
            .any(|pane| pane.focused && pane.pane_id == own_pane_id)
    })
}

/// Sends the focus to the stored work pane. With no stored work pane, or when
/// that pane is closed, the focus stays in the pin pane.
fn return_focus(store: &PinStore, herdr: &impl Herdr) {
    let work_pane_id = store.load().ok().and_then(|file| file.work_pane_id);
    if let Some(work_pane_id) = work_pane_id {
        let _ = herdr.focus_pane(&work_pane_id);
    }
}

/// Sets the pane width one time at start. The width is cosmetic: when the
/// resize fails, the pane keeps the even split.
///
/// `herdr pane resize` moves the nearest split edge of a pane in the asked
/// direction, and that is another split when the pin pane has a neighbour on
/// that side. So we move our split from the side where it is the nearest
/// edge: the right edge of the pane we split from, or the left edge of the
/// pin pane. Without the split-from pane, a narrowing resize is skipped.
fn set_width(env: &PluginEnv, herdr: &impl Herdr) {
    let Some((direction, amount)) =
        config::resize_for_width(config::width_percent(&env.config_dir))
    else {
        return;
    };
    let pane_id = match direction {
        ResizeDirection::Right => env.split_from_pane_id.as_deref(),
        ResizeDirection::Left => env.pane_id.as_deref(),
    };
    if let Some(pane_id) = pane_id {
        let _ = herdr.resize_pane(pane_id, direction, amount);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::test_env;
    use crate::herdr::PaneEntry;
    use crate::herdr::fake::FakeHerdr;
    use crate::store::lines_from_text;
    use crate::viewer::draw::PaneSize;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    /// A store with pin 1 (lines a, b) and a viewer state over it.
    fn viewer_over_one_pin(
        work_pane_id: Option<&str>,
    ) -> (tempfile::TempDir, PinStore, ViewerState) {
        let dir = tempfile::tempdir().unwrap();
        let store = PinStore::new(&dir.path().join("state"), "s1", "w1:t1").unwrap();
        let file = store
            .update(|file| {
                file.append(lines_from_text("a\nb"), None, "t".into());
                file.work_pane_id = work_pane_id.map(str::to_string);
                file.clone()
            })
            .unwrap();
        let state = ViewerState::new(
            file.pins,
            PaneSize {
                width: 20,
                height: 10,
            },
        );
        (dir, store, state)
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn pane(pane_id: &str, focused: bool) -> PaneEntry {
        PaneEntry {
            pane_id: pane_id.into(),
            tab_id: "w1:t1".into(),
            label: None,
            focused,
        }
    }

    #[test]
    fn space_writes_the_mark_to_the_pin_file() {
        let (_dir, store, mut state) = viewer_over_one_pin(None);
        let herdr = FakeHerdr::default();

        let outcome = state.handle_key(key(KeyCode::Char(' ')));
        apply(outcome, &mut state, &store, &herdr, None).unwrap();

        assert!(store.load().unwrap().pins[0].marked);
        assert!(state.pins()[0].marked);
        assert!(herdr.calls().is_empty());
    }

    #[test]
    fn unpin_of_the_last_pin_leaves_an_open_viewer_that_shows_the_hint() {
        let (_dir, store, mut state) = viewer_over_one_pin(None);

        let outcome = state.handle_key(key(KeyCode::Char('x')));
        apply(outcome, &mut state, &store, &FakeHerdr::default(), None).unwrap();

        assert!(!outcome.close_pane);
        assert!(store.load().unwrap().pins.is_empty());
        let rows = state.visible_rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, draw::RowKind::Hint);
    }

    #[test]
    fn esc_focuses_the_stored_work_pane() {
        let (_dir, store, mut state) = viewer_over_one_pin(Some("w1:p1"));
        let herdr = FakeHerdr::default();

        let outcome = state.handle_key(key(KeyCode::Esc));
        apply(outcome, &mut state, &store, &herdr, None).unwrap();

        assert_eq!(herdr.calls(), ["focus_pane w1:p1"]);
    }

    #[test]
    fn without_a_work_pane_or_with_a_closed_one_the_focus_stays() {
        let (_dir, store, mut state) = viewer_over_one_pin(None);
        let herdr = FakeHerdr::default();
        let outcome = state.handle_key(key(KeyCode::Esc));
        apply(outcome, &mut state, &store, &herdr, None).unwrap();
        assert!(herdr.calls().is_empty());

        let (_dir, store, mut state) = viewer_over_one_pin(Some("w1:p1"));
        let closed = FakeHerdr {
            focus_fails: true,
            ..FakeHerdr::default()
        };
        let outcome = state.handle_key(key(KeyCode::Esc));
        assert!(apply(outcome, &mut state, &store, &closed, None).is_ok());
    }

    #[test]
    fn after_a_wheel_turn_the_focus_returns_only_from_the_pin_pane() {
        let (_dir, store, mut state) = viewer_over_one_pin(Some("w1:p1"));
        let wheel = Outcome {
            edit: None,
            focus: FocusAfter::WorkPaneIfPinPaneFocused,
            close_pane: false,
        };

        let pin_pane_focused = FakeHerdr {
            panes: vec![pane("w1:p1", false), pane("w1:p9", true)],
            ..FakeHerdr::default()
        };
        apply(wheel, &mut state, &store, &pin_pane_focused, Some("w1:p9")).unwrap();
        assert_eq!(pin_pane_focused.calls(), ["list_panes", "focus_pane w1:p1"]);

        let other_pane_focused = FakeHerdr {
            panes: vec![pane("w1:p3", true), pane("w1:p9", false)],
            ..FakeHerdr::default()
        };
        apply(
            wheel,
            &mut state,
            &store,
            &other_pane_focused,
            Some("w1:p9"),
        )
        .unwrap();
        assert_eq!(other_pane_focused.calls(), ["list_panes"]);
    }

    #[test]
    fn set_width_moves_our_split_from_the_side_where_it_is_the_nearest_edge() {
        let dir = tempfile::tempdir().unwrap();
        let mut env = test_env(dir.path());
        env.pane_id = Some("w1:p9".into());
        env.split_from_pane_id = Some("w1:p1".into());

        let narrower = FakeHerdr::default();
        set_width(&env, &narrower);
        assert_eq!(narrower.calls(), ["resize_pane w1:p1 right 0.15"]);

        env.split_from_pane_id = None;
        let unknown_split = FakeHerdr::default();
        set_width(&env, &unknown_split);
        assert!(unknown_split.calls().is_empty());

        std::fs::create_dir_all(&env.config_dir).unwrap();
        std::fs::write(env.config_dir.join("config.toml"), "width_percent = 60\n").unwrap();
        let wider = FakeHerdr::default();
        set_width(&env, &wider);
        assert_eq!(wider.calls(), ["resize_pane w1:p9 left 0.10"]);
    }

    #[test]
    fn requested_pin_gets_the_cursor_and_the_request_is_removed() {
        let (_dir, store, mut state) = viewer_over_one_pin(None);
        let file = store
            .update(|file| {
                file.append(lines_from_text("c"), None, "t".into());
                file.show_pin_id = Some(2);
                file.clone()
            })
            .unwrap();
        state.set_pins(newest_first(file.pins));
        // Pin 2 is the newest, so it is the first pin of the pane.
        assert_eq!(state.pins()[0].id, 2);
        assert_eq!(state.cursor(), Some(1));

        show_requested_pin(file.show_pin_id, &mut state, &store).unwrap();

        assert_eq!(state.cursor(), Some(0));
        assert_eq!(store.load().unwrap().show_pin_id, None);
    }
}
