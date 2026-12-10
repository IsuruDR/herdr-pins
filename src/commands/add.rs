//! `add`: pins the selected text, stores the work pane when none is stored, and
//! opens the pin pane when the tab has none.

use crate::env::PluginEnv;
use crate::herdr::Herdr;
use crate::store::lines_from_text;
use crate::text_source::{TextError, pick_text};
use std::error::Error;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

#[derive(Debug, PartialEq, Eq)]
pub enum PinnedAs {
    /// The text became a new pin with this id.
    NewPin(u64),
    /// A pin with this id already holds the same text, so no pin was added.
    /// The clipboard keeps its text after a pin, and a second press of the
    /// shortcut must not pin it again.
    ExistingPin(u64),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Added {
    pub pin: PinnedAs,
    /// The pane that `add` opened, or None when the tab had a pin pane.
    pub opened_pane_id: Option<String>,
}

pub fn add(
    env: &PluginEnv,
    herdr: &impl Herdr,
    read_clipboard: impl FnOnce() -> Result<String, TextError>,
    created_at: String,
) -> Result<Added, Box<dyn Error>> {
    let tab_id = env.tab_id.as_deref().ok_or("Herdr gave no tab id")?;
    let text = pick_text(env.context.selected_text.as_deref(), read_clipboard)?;
    let store = env.pin_store(tab_id)?;
    let lines = lines_from_text(&text);
    // Write the pin first, so the viewer finds it when the pane starts. Store
    // the work pane when none is stored, so a click or Esc returns the focus
    // after the first pin.
    let pin = store.update(|file| {
        if file.work_pane_id.is_none() {
            file.work_pane_id = env.pane_id.clone();
        }
        // A request that got no answer, for example because the pin pane was
        // closed, must not ask again after a new pin.
        file.clear_requested = false;
        let pin = match file.pin_with_lines(&lines) {
            Some(pin_id) => PinnedAs::ExistingPin(pin_id),
            None => PinnedAs::NewPin(file.append(lines, env.pane_id.clone(), created_at)),
        };
        // The viewer goes to the pin of this `add`: the new pin at the top,
        // or the pin that already holds the text.
        let (PinnedAs::NewPin(pin_id) | PinnedAs::ExistingPin(pin_id)) = pin;
        file.show_pin_id = Some(pin_id);
        pin
    })?;
    let opened_pane_id = if herdr.pin_panes_in_tab(tab_id)?.is_empty() {
        let work_pane_id = env.pane_id.as_deref().ok_or("Herdr gave no pane id")?;
        Some(herdr.open_pin_pane(work_pane_id)?)
    } else {
        None
    };
    Ok(Added {
        pin,
        opened_pane_id,
    })
}

/// The time now, in UTC, as RFC 3339 to the second: `2026-12-08T10:15:00Z`.
pub fn now_utc() -> Result<String, time::error::Format> {
    let now = OffsetDateTime::now_utc();
    now.replace_nanosecond(0).unwrap_or(now).format(&Rfc3339)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::test_env;
    use crate::herdr::fake::FakeHerdr;

    const NOW: &str = "2026-12-08T10:15:00Z";

    #[test]
    fn add_pins_the_text_and_opens_the_pane_when_the_tab_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let mut env = test_env(dir.path());
        env.context.selected_text = Some("1 drrs-v2\n2 S3 NoSuchKey\n".into());
        let herdr = FakeHerdr::default();

        let added = add(&env, &herdr, || unreachable!(), NOW.into()).unwrap();

        assert_eq!(
            added,
            Added {
                pin: PinnedAs::NewPin(1),
                opened_pane_id: Some("w1:p9".into())
            }
        );
        assert_eq!(
            herdr.calls(),
            ["pin_panes_in_tab w1:t1", "open_pin_pane w1:p1"]
        );
        let file = env.pin_store("w1:t1").unwrap().load().unwrap();
        let pin = &file.pins[0];
        assert_eq!(pin.source_pane_id.as_deref(), Some("w1:p1"));
        assert_eq!(pin.created_at, NOW);
        assert_eq!(pin.lines, ["1 drrs-v2", "2 S3 NoSuchKey"]);
    }

    #[test]
    fn add_reads_the_clipboard_as_it_comes_and_does_not_open_a_second_pane() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        let herdr = FakeHerdr {
            pin_panes: vec!["w1:p9".into()],
            ..FakeHerdr::default()
        };

        add(&env, &herdr, || Ok("first\nf".into()), NOW.into()).unwrap();
        let added = add(&env, &herdr, || Ok("second".into()), NOW.into()).unwrap();

        let file = env.pin_store("w1:t1").unwrap().load().unwrap();
        assert_eq!(file.pins[0].lines, ["first", "f"]);
        assert_eq!(added.pin, PinnedAs::NewPin(2));
        assert_eq!(added.opened_pane_id, None);
        assert!(
            !herdr
                .calls()
                .iter()
                .any(|call| call.starts_with("open_pin_pane"))
        );
    }

    #[test]
    fn add_stores_the_work_pane_only_when_none_is_stored() {
        let dir = tempfile::tempdir().unwrap();
        let mut env = test_env(dir.path());
        let herdr = FakeHerdr {
            pin_panes: vec!["w1:p9".into()],
            ..FakeHerdr::default()
        };
        let store = env.pin_store("w1:t1").unwrap();

        add(&env, &herdr, || Ok("first".into()), NOW.into()).unwrap();
        assert_eq!(store.load().unwrap().work_pane_id.as_deref(), Some("w1:p1"));

        env.pane_id = Some("w1:p5".into());
        add(&env, &herdr, || Ok("second".into()), NOW.into()).unwrap();
        assert_eq!(store.load().unwrap().work_pane_id.as_deref(), Some("w1:p1"));
    }

    #[test]
    fn add_without_text_writes_nothing_and_opens_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        let herdr = FakeHerdr::default();

        let err = add(&env, &herdr, || Err(TextError::Empty), NOW.into()).unwrap_err();

        assert_eq!(err.to_string(), TextError::Empty.to_string());
        assert!(herdr.calls().is_empty());
        assert!(!env.pin_store("w1:t1").unwrap().path().exists());
    }

    #[test]
    fn add_of_text_that_a_pin_holds_adds_no_pin_until_that_pin_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        let herdr = FakeHerdr {
            pin_panes: vec!["w1:p9".into()],
            ..FakeHerdr::default()
        };
        let store = env.pin_store("w1:t1").unwrap();
        add(&env, &herdr, || Ok("same\ntext".into()), NOW.into()).unwrap();
        add(&env, &herdr, || Ok("other".into()), NOW.into()).unwrap();

        // The clipboard text differs only in blank edges and trailing spaces.
        let again = add(&env, &herdr, || Ok("\nsame  \ntext\n".into()), NOW.into()).unwrap();

        assert_eq!(again.pin, PinnedAs::ExistingPin(1));
        let file = store.load().unwrap();
        assert_eq!(file.pins.len(), 2);
        assert_eq!(file.show_pin_id, Some(1));

        store.update(|file| file.unpin(1)).unwrap();
        let after_unpin = add(&env, &herdr, || Ok("same\ntext".into()), NOW.into()).unwrap();

        assert_eq!(after_unpin.pin, PinnedAs::NewPin(3));
        let file = store.load().unwrap();
        assert_eq!(file.pins.len(), 2);
        assert_eq!(file.show_pin_id, Some(3));
    }

    #[test]
    fn now_utc_is_rfc3339_to_the_second() {
        let now = now_utc().unwrap();

        assert_eq!(now.len(), "2026-12-08T10:15:00Z".len(), "now was {now}");
        assert!(now.ends_with('Z'));
    }
}
