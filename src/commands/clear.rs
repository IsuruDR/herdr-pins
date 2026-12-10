//! `clear`: removes all pins of the tab. The viewer sees a pin file with no
//! pins and exits, and Herdr closes the pin pane when its process exits.

use crate::env::PluginEnv;
use std::error::Error;

pub fn clear(env: &PluginEnv) -> Result<(), Box<dyn Error>> {
    let tab_id = env.tab_id.as_deref().ok_or("Herdr gave no tab id")?;
    env.pin_store(tab_id)?.update(|file| file.clear())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::test_env;
    use crate::store::lines_from_text;

    #[test]
    fn clear_removes_all_pins_and_keeps_the_work_pane() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        let store = env.pin_store("w1:t1").unwrap();
        store
            .update(|file| {
                file.append(lines_from_text("a"), None, "t".into());
                file.append(lines_from_text("b"), None, "t".into());
                file.work_pane_id = Some("w1:p1".into());
            })
            .unwrap();

        clear(&env).unwrap();

        let file = store.load().unwrap();
        assert!(file.pins.is_empty());
        assert_eq!(file.work_pane_id.as_deref(), Some("w1:p1"));
    }
}
