//! `focus`: stores the current pane as the work pane, then moves the focus to
//! the pin pane.

use crate::env::PluginEnv;
use crate::herdr::Herdr;
use std::error::Error;

#[derive(Debug, PartialEq, Eq)]
pub enum Focused {
    PinPane,
    /// The tab has no pin pane, so nothing changed.
    NoPinPane,
}

pub fn focus(env: &PluginEnv, herdr: &impl Herdr) -> Result<Focused, Box<dyn Error>> {
    let tab_id = env.tab_id.as_deref().ok_or("Herdr gave no tab id")?;
    let pin_panes = herdr.pin_panes_in_tab(tab_id)?;
    let Some(pin_pane_id) = pin_panes.first() else {
        return Ok(Focused::NoPinPane);
    };
    // Pressed inside the pin pane, the current pane is the pin pane: keep the
    // stored work pane.
    let work_pane_id = env
        .pane_id
        .as_ref()
        .filter(|pane_id| !pin_panes.contains(pane_id));
    if let Some(work_pane_id) = work_pane_id {
        env.pin_store(tab_id)?
            .update(|file| file.work_pane_id = Some(work_pane_id.clone()))?;
    }
    herdr.focus_plugin_pane(pin_pane_id)?;
    Ok(Focused::PinPane)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::test_env;
    use crate::herdr::fake::FakeHerdr;

    fn pin_pane_fake() -> FakeHerdr {
        FakeHerdr {
            pin_panes: vec!["w1:p9".into()],
            ..FakeHerdr::default()
        }
    }

    fn stored_work_pane(env: &PluginEnv) -> Option<String> {
        env.pin_store("w1:t1").unwrap().load().unwrap().work_pane_id
    }

    #[test]
    fn focus_stores_the_work_pane_and_focuses_the_pin_pane() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        let herdr = pin_pane_fake();

        assert_eq!(focus(&env, &herdr).unwrap(), Focused::PinPane);

        assert_eq!(stored_work_pane(&env).as_deref(), Some("w1:p1"));
        assert_eq!(
            herdr.calls(),
            ["pin_panes_in_tab w1:t1", "focus_plugin_pane w1:p9"]
        );
    }

    #[test]
    fn focus_from_inside_the_pin_pane_keeps_the_stored_work_pane() {
        let dir = tempfile::tempdir().unwrap();
        let mut env = test_env(dir.path());
        let herdr = pin_pane_fake();
        focus(&env, &herdr).unwrap();

        env.pane_id = Some("w1:p9".into());
        focus(&env, &herdr).unwrap();

        assert_eq!(stored_work_pane(&env).as_deref(), Some("w1:p1"));
    }

    #[test]
    fn focus_without_a_pin_pane_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        let herdr = FakeHerdr::default();

        assert_eq!(focus(&env, &herdr).unwrap(), Focused::NoPinPane);

        assert_eq!(stored_work_pane(&env), None);
        assert_eq!(herdr.calls(), ["pin_panes_in_tab w1:t1"]);
    }
}
