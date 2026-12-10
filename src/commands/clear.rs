//! `clear`: asks the viewer to remove all pins of the tab. The request goes in
//! the pin file, and the focus goes to the pin pane, where the viewer asks the
//! user to confirm. On yes, the viewer removes the pins and exits, and Herdr
//! closes the pin pane when its process exits.

use super::focus::{Focused, focus};
use crate::env::PluginEnv;
use crate::herdr::Herdr;
use std::error::Error;

#[derive(Debug, PartialEq, Eq)]
pub enum Cleared {
    /// The tab has no pins, so nothing changed.
    NoPins,
    /// The pin pane has the focus and asks the user to confirm.
    AskedInPinPane,
}

pub fn clear(env: &PluginEnv, herdr: &impl Herdr) -> Result<Cleared, Box<dyn Error>> {
    let tab_id = env.tab_id.as_deref().ok_or("Herdr gave no tab id")?;
    let store = env.pin_store(tab_id)?;
    if store.load()?.pins.is_empty() {
        return Ok(Cleared::NoPins);
    }
    // Write the request first, so the viewer finds it when the pane starts.
    store.update(|file| file.clear_requested = !file.pins.is_empty())?;
    if focus(env, herdr)? == Focused::NoPinPane {
        // The pins are there but the pane was closed: open it to ask.
        let work_pane_id = env.pane_id.as_deref().ok_or("Herdr gave no pane id")?;
        store.update(|file| file.work_pane_id = Some(work_pane_id.to_string()))?;
        let pin_pane_id = herdr.open_pin_pane(work_pane_id)?;
        herdr.focus_plugin_pane(&pin_pane_id)?;
    }
    Ok(Cleared::AskedInPinPane)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::test_env;
    use crate::herdr::fake::FakeHerdr;
    use crate::store::lines_from_text;

    #[test]
    fn clear_keeps_the_pins_and_asks_in_the_pin_pane() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        let store = env.pin_store("w1:t1").unwrap();
        store
            .update(|file| {
                file.append(lines_from_text("a"), None, "t".into());
                file.append(lines_from_text("b"), None, "t".into());
            })
            .unwrap();
        let herdr = FakeHerdr {
            pin_panes: vec!["w1:p9".into()],
            ..FakeHerdr::default()
        };

        assert_eq!(clear(&env, &herdr).unwrap(), Cleared::AskedInPinPane);

        let file = store.load().unwrap();
        assert_eq!(file.pins.len(), 2);
        assert!(file.clear_requested);
        assert_eq!(file.work_pane_id.as_deref(), Some("w1:p1"));
        assert_eq!(
            herdr.calls(),
            ["pin_panes_in_tab w1:t1", "focus_plugin_pane w1:p9"]
        );
    }

    #[test]
    fn clear_with_pins_and_no_pin_pane_opens_the_pane_to_ask() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        let store = env.pin_store("w1:t1").unwrap();
        store
            .update(|file| file.append(lines_from_text("a"), None, "t".into()))
            .unwrap();
        let herdr = FakeHerdr::default();

        assert_eq!(clear(&env, &herdr).unwrap(), Cleared::AskedInPinPane);

        let file = store.load().unwrap();
        assert!(file.clear_requested);
        assert_eq!(file.work_pane_id.as_deref(), Some("w1:p1"));
        assert_eq!(
            herdr.calls(),
            [
                "pin_panes_in_tab w1:t1",
                "open_pin_pane w1:p1",
                "focus_plugin_pane w1:p9"
            ]
        );
    }

    #[test]
    fn clear_without_pins_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        let herdr = FakeHerdr::default();

        assert_eq!(clear(&env, &herdr).unwrap(), Cleared::NoPins);

        assert!(herdr.calls().is_empty());
        assert!(!env.pin_store("w1:t1").unwrap().path().exists());
    }
}
