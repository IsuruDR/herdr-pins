//! `restore`: the startup hook. After a restart Herdr restores the layout, but
//! a pin pane comes back as a plain shell with its label. For each tab with
//! such a pane, `restore` closes it, and opens a new pin pane beside the
//! stored work pane when the tab still has pins.

use crate::env::PluginEnv;
use crate::herdr::{Herdr, HerdrError, PaneEntry};
use crate::store::PinFile;
use std::collections::HashMap;
use std::error::Error;

/// What `restore` does in one tab that has a stale pin pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabRestore {
    pub tab_id: String,
    /// The panes with the pin label. After a restart each one is a shell.
    pub close: Vec<String>,
    /// The work pane to open the new pin pane beside. None when the tab has
    /// no pins, or when its stored work pane is not a pane of the tab any more.
    pub open_beside: Option<String>,
}

/// The decision, without Herdr: the pane list and the pin files in, the steps
/// of each tab out, in the order of the pane list. A tab with no pane with the
/// pin label gets no steps. The hook knows only the focused pane, so the work
/// pane of a tab comes from the pin file of that tab.
pub fn restore_steps(panes: &[PaneEntry], pin_files: &HashMap<String, PinFile>) -> Vec<TabRestore> {
    let mut tabs = stale_pin_panes_by_tab(panes);
    for tab in &mut tabs {
        tab.open_beside = reopen_beside(&tab.tab_id, panes, pin_files.get(&tab.tab_id));
    }
    tabs
}

/// The panes with the pin label, by tab. After a restart every one of them is
/// stale, so we do not check what runs in it.
fn stale_pin_panes_by_tab(panes: &[PaneEntry]) -> Vec<TabRestore> {
    let mut tabs: Vec<TabRestore> = Vec::new();
    for pane in panes.iter().filter(|pane| pane.is_pin_pane()) {
        match tabs.iter_mut().find(|tab| tab.tab_id == pane.tab_id) {
            Some(tab) => tab.close.push(pane.pane_id.clone()),
            None => tabs.push(TabRestore {
                tab_id: pane.tab_id.clone(),
                close: vec![pane.pane_id.clone()],
                open_beside: None,
            }),
        }
    }
    tabs
}

/// The stored work pane of the tab, when the tab has pins and that pane is
/// still a pane of the same tab that is not a pin pane.
fn reopen_beside(tab_id: &str, panes: &[PaneEntry], pin_file: Option<&PinFile>) -> Option<String> {
    let pin_file = pin_file.filter(|file| !file.pins.is_empty())?;
    let work_pane_id = pin_file.work_pane_id.as_deref()?;
    panes
        .iter()
        .find(|pane| pane.pane_id == work_pane_id && pane.tab_id == tab_id && !pane.is_pin_pane())
        .map(|pane| pane.pane_id.clone())
}

#[derive(Debug, PartialEq, Eq)]
enum TabOutcome {
    Reopened,
    ClosedOnly,
}

/// Runs the steps with Herdr and returns the number of pin panes it opened. A
/// tab whose pin file cannot be read, or whose close fails, is reported in the
/// error, and the other tabs still run. With no stale pin pane, `restore`
/// lists the panes and returns: at a restart the layout is ready when the hook
/// runs, so there is nothing to wait for.
pub fn restore(env: &PluginEnv, herdr: &impl Herdr) -> Result<usize, Box<dyn Error>> {
    let panes = herdr.list_panes()?;
    let mut failures = Vec::new();
    let stale_tabs = stale_pin_panes_by_tab(&panes);
    let pin_files = read_pin_files(env, &stale_tabs, &mut failures);
    let mut reopened = 0;
    for tab in restore_steps(&panes, &pin_files) {
        match run_tab(&tab, herdr) {
            Ok(TabOutcome::Reopened) => reopened += 1,
            Ok(TabOutcome::ClosedOnly) => {}
            Err(err) => failures.push(format!("tab {}: {err}", tab.tab_id)),
        }
    }
    if failures.is_empty() {
        Ok(reopened)
    } else {
        Err(failures.join("\n").into())
    }
}

/// The pin files of the tabs with a stale pin pane. A file that cannot be read
/// goes to `failures`, and its tab counts as a tab with no pins: its stale
/// pane is still closed. `restore` only reads; the next `add` moves a damaged
/// file aside.
fn read_pin_files(
    env: &PluginEnv,
    stale_tabs: &[TabRestore],
    failures: &mut Vec<String>,
) -> HashMap<String, PinFile> {
    let mut pin_files = HashMap::new();
    for tab in stale_tabs {
        match env.pin_store(&tab.tab_id).and_then(|store| store.load()) {
            Ok(file) => {
                pin_files.insert(tab.tab_id.clone(), file);
            }
            Err(err) => failures.push(format!("tab {}: {err}", tab.tab_id)),
        }
    }
    pin_files
}

/// Closes the stale panes of one tab, then opens the new pin pane. A failed
/// close stops the tab: a new pin pane beside a stale one would give the tab
/// two panes with the pin label.
fn run_tab(tab: &TabRestore, herdr: &impl Herdr) -> Result<TabOutcome, HerdrError> {
    for pane_id in &tab.close {
        herdr.close_pane(pane_id)?;
    }
    match &tab.open_beside {
        Some(work_pane_id) => {
            herdr.open_pin_pane(work_pane_id)?;
            Ok(TabOutcome::Reopened)
        }
        None => Ok(TabOutcome::ClosedOnly),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::test_env;
    use crate::herdr::PIN_PANE_TITLE;
    use crate::herdr::fake::FakeHerdr;
    use crate::store::lines_from_text;
    use std::fs;

    fn shell(pane_id: &str, tab_id: &str) -> PaneEntry {
        PaneEntry {
            pane_id: pane_id.into(),
            tab_id: tab_id.into(),
            label: None,
            focused: false,
        }
    }

    /// A pane with the pin label, as Herdr restores it after a restart.
    fn stale(pane_id: &str, tab_id: &str) -> PaneEntry {
        PaneEntry {
            label: Some(PIN_PANE_TITLE.into()),
            ..shell(pane_id, tab_id)
        }
    }

    fn pin_file(work_pane_id: Option<&str>, pin_count: usize) -> PinFile {
        let mut file = PinFile {
            work_pane_id: work_pane_id.map(str::to_string),
            ..PinFile::default()
        };
        for _ in 0..pin_count {
            file.append(lines_from_text("a"), None, "t".into());
        }
        file
    }

    fn steps(tab_id: &str, close: &[&str], open_beside: Option<&str>) -> TabRestore {
        TabRestore {
            tab_id: tab_id.into(),
            close: close.iter().map(|pane_id| pane_id.to_string()).collect(),
            open_beside: open_beside.map(str::to_string),
        }
    }

    #[test]
    fn each_tab_gets_a_close_and_an_open_beside_its_own_work_pane() {
        let panes = [
            shell("w1:p1", "w1:t1"),
            stale("w1:p2", "w1:t1"),
            shell("w1:p5", "w1:t2"),
            stale("w1:p6", "w1:t2"),
            shell("w1:p7", "w1:t3"),
        ];
        let pin_files = HashMap::from([
            ("w1:t1".to_string(), pin_file(Some("w1:p1"), 1)),
            ("w1:t2".to_string(), pin_file(Some("w1:p5"), 2)),
            ("w1:t3".to_string(), pin_file(Some("w1:p7"), 1)),
        ]);

        assert_eq!(
            restore_steps(&panes, &pin_files),
            [
                steps("w1:t1", &["w1:p2"], Some("w1:p1")),
                steps("w1:t2", &["w1:p6"], Some("w1:p5")),
            ]
        );
    }

    #[test]
    fn stale_pane_without_pins_is_only_closed() {
        let panes = [
            shell("w1:p1", "w1:t1"),
            stale("w1:p2", "w1:t1"),
            stale("w1:p6", "w1:t2"),
        ];
        let pin_files = HashMap::from([("w1:t1".to_string(), pin_file(Some("w1:p1"), 0))]);

        assert_eq!(
            restore_steps(&panes, &pin_files),
            [
                steps("w1:t1", &["w1:p2"], None),
                steps("w1:t2", &["w1:p6"], None),
            ]
        );
    }

    #[test]
    fn stale_pane_whose_work_pane_is_gone_is_only_closed() {
        let panes = [
            stale("w1:p2", "w1:t1"),
            shell("w1:p5", "w1:t2"),
            stale("w1:p6", "w1:t2"),
        ];
        let pin_files = HashMap::from([
            ("w1:t1".to_string(), pin_file(Some("w1:p1"), 1)),
            ("w1:t2".to_string(), pin_file(None, 1)),
        ]);

        assert_eq!(
            restore_steps(&panes, &pin_files),
            [
                steps("w1:t1", &["w1:p2"], None),
                steps("w1:t2", &["w1:p6"], None),
            ]
        );
    }

    #[test]
    fn stale_pane_whose_work_pane_is_a_pin_pane_is_only_closed() {
        let panes = [shell("w1:p1", "w1:t1"), stale("w1:p2", "w1:t1")];
        let pin_files = HashMap::from([("w1:t1".to_string(), pin_file(Some("w1:p2"), 1))]);

        assert_eq!(
            restore_steps(&panes, &pin_files),
            [steps("w1:t1", &["w1:p2"], None)]
        );
    }

    #[test]
    fn stale_pane_whose_work_pane_belongs_to_another_tab_is_only_closed() {
        let panes = [
            shell("w1:p1", "w1:t1"),
            stale("w1:p2", "w1:t1"),
            shell("w1:p5", "w1:t2"),
        ];
        let pin_files = HashMap::from([("w1:t1".to_string(), pin_file(Some("w1:p5"), 1))]);

        assert_eq!(
            restore_steps(&panes, &pin_files),
            [steps("w1:t1", &["w1:p2"], None)]
        );
    }

    #[test]
    fn several_stale_panes_in_one_tab_are_all_closed_and_the_viewer_opens_once() {
        let panes = [
            shell("w1:p1", "w1:t1"),
            stale("w1:p2", "w1:t1"),
            stale("w1:p3", "w1:t1"),
        ];
        let pin_files = HashMap::from([("w1:t1".to_string(), pin_file(Some("w1:p1"), 1))]);

        assert_eq!(
            restore_steps(&panes, &pin_files),
            [steps("w1:t1", &["w1:p2", "w1:p3"], Some("w1:p1"))]
        );
    }

    #[test]
    fn restore_closes_the_stale_pane_and_reports_one_reopened_viewer() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        env.pin_store("w1:t1")
            .unwrap()
            .update(|file| *file = pin_file(Some("w1:p1"), 1))
            .unwrap();
        let herdr = FakeHerdr {
            panes: vec![shell("w1:p1", "w1:t1"), stale("w1:p2", "w1:t1")],
            ..FakeHerdr::default()
        };

        assert_eq!(restore(&env, &herdr).unwrap(), 1);
        assert_eq!(
            herdr.calls(),
            ["list_panes", "close_pane w1:p2", "open_pin_pane w1:p1"]
        );
    }

    #[test]
    fn restore_closes_every_stale_pane_of_a_tab_and_opens_one_viewer() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        env.pin_store("w1:t1")
            .unwrap()
            .update(|file| *file = pin_file(Some("w1:p1"), 1))
            .unwrap();
        let herdr = FakeHerdr {
            panes: vec![
                shell("w1:p1", "w1:t1"),
                stale("w1:p2", "w1:t1"),
                stale("w1:p3", "w1:t1"),
            ],
            ..FakeHerdr::default()
        };

        assert_eq!(restore(&env, &herdr).unwrap(), 1);
        assert_eq!(
            herdr.calls(),
            [
                "list_panes",
                "close_pane w1:p2",
                "close_pane w1:p3",
                "open_pin_pane w1:p1"
            ]
        );
    }

    #[test]
    fn restore_without_a_pin_pane_only_lists_the_panes() {
        let dir = tempfile::tempdir().unwrap();
        let herdr = FakeHerdr {
            panes: vec![shell("w1:p1", "w1:t1")],
            ..FakeHerdr::default()
        };

        assert_eq!(restore(&test_env(dir.path()), &herdr).unwrap(), 0);
        assert_eq!(herdr.calls(), ["list_panes"]);
    }

    #[test]
    fn restore_reads_the_pin_file_of_each_tab_and_reports_a_damaged_one() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        env.pin_store("w1:t1")
            .unwrap()
            .update(|file| *file = pin_file(Some("w1:p1"), 1))
            .unwrap();
        let damaged = env.pin_store("w1:t2").unwrap();
        fs::write(damaged.path(), "{not json").unwrap();
        let herdr = FakeHerdr {
            panes: vec![
                shell("w1:p1", "w1:t1"),
                stale("w1:p2", "w1:t1"),
                shell("w1:p5", "w1:t2"),
                stale("w1:p6", "w1:t2"),
            ],
            ..FakeHerdr::default()
        };

        let err = restore(&env, &herdr).unwrap_err();

        assert!(err.to_string().contains("tab w1:t2"), "error was: {err}");
        assert_eq!(
            herdr.calls(),
            [
                "list_panes",
                "close_pane w1:p2",
                "open_pin_pane w1:p1",
                "close_pane w1:p6"
            ]
        );
    }

    #[test]
    fn failed_close_skips_the_open_of_that_tab() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        env.pin_store("w1:t1")
            .unwrap()
            .update(|file| *file = pin_file(Some("w1:p1"), 1))
            .unwrap();
        let herdr = FakeHerdr {
            panes: vec![shell("w1:p1", "w1:t1"), stale("w1:p2", "w1:t1")],
            close_fails: true,
            ..FakeHerdr::default()
        };

        let err = restore(&env, &herdr).unwrap_err();

        assert!(err.to_string().contains("tab w1:t1"), "error was: {err}");
        assert_eq!(herdr.calls(), ["list_panes", "close_pane w1:p2"]);
    }
}
