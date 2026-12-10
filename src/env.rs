//! The variables that Herdr gives a plugin command.

use crate::store::{PinStore, session_key};
use serde::Deserialize;
use std::io;
use std::path::PathBuf;

/// The variable that `HerdrCli::open_pin_pane` sets for the viewer process:
/// the pane that the pin pane was split from.
pub const SPLIT_FROM_PANE_VAR: &str = "PIN_SPLIT_FROM_PANE";

/// The fields of `HERDR_PLUGIN_CONTEXT_JSON` that herdr-pins reads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct PluginContext {
    #[serde(default)]
    pub tab_id: Option<String>,
    #[serde(default)]
    pub focused_pane_id: Option<String>,
    /// Filled only for a copy mode selection. A key press clears a mouse
    /// selection before the action runs.
    #[serde(default)]
    pub selected_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginEnv {
    pub plugin_id: String,
    pub bin_path: PathBuf,
    pub socket_path: PathBuf,
    pub state_dir: PathBuf,
    pub config_dir: PathBuf,
    /// `HERDR_TAB_ID`, else the tab of the plugin context.
    pub tab_id: Option<String>,
    /// `HERDR_PANE_ID`: the focused pane for an action, the pane itself for the viewer.
    pub pane_id: Option<String>,
    /// `PIN_SPLIT_FROM_PANE`: for the viewer, the pane its pane was split from.
    /// None for an action and for the startup hook.
    pub split_from_pane_id: Option<String>,
    pub context: PluginContext,
}

impl PluginEnv {
    pub fn from_process() -> Result<Self, String> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Reads the variables through `lookup`, so tests need no process environment.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let optional = |name: &str| lookup(name).filter(|value| !value.is_empty());
        let required = |name: &str| {
            optional(name)
                .ok_or_else(|| format!("{name} is missing or empty; Herdr must start herdr-pins"))
        };
        let context: PluginContext = match optional("HERDR_PLUGIN_CONTEXT_JSON") {
            Some(json) => serde_json::from_str(&json)
                .map_err(|err| format!("HERDR_PLUGIN_CONTEXT_JSON is not valid: {err}"))?,
            None => PluginContext::default(),
        };
        let tab_id = optional("HERDR_TAB_ID").or_else(|| context.tab_id.clone());
        Ok(Self {
            plugin_id: required("HERDR_PLUGIN_ID")?,
            bin_path: required("HERDR_BIN_PATH")?.into(),
            socket_path: required("HERDR_SOCKET_PATH")?.into(),
            state_dir: required("HERDR_PLUGIN_STATE_DIR")?.into(),
            config_dir: required("HERDR_PLUGIN_CONFIG_DIR")?.into(),
            tab_id,
            pane_id: optional("HERDR_PANE_ID"),
            split_from_pane_id: optional(SPLIT_FROM_PANE_VAR),
            context,
        })
    }

    /// The pin file store of one tab of this Herdr session. The session key
    /// comes from `HERDR_SOCKET_PATH`, so two sessions with the same tab id
    /// have two pin files.
    pub fn pin_store(&self, tab_id: &str) -> io::Result<PinStore> {
        let key = session_key(&self.socket_path.to_string_lossy());
        PinStore::new(&self.state_dir, &key, tab_id)
    }
}

/// A `PluginEnv` for tests: tab `w1:t1`, pane `w1:p1`, folders under `dir`.
#[cfg(test)]
pub(crate) fn test_env(dir: &std::path::Path) -> PluginEnv {
    PluginEnv {
        plugin_id: "isurudr.pins".into(),
        bin_path: "herdr".into(),
        socket_path: dir.join("herdr.sock"),
        state_dir: dir.join("state"),
        config_dir: dir.join("config"),
        tab_id: Some("w1:t1".into()),
        pane_id: Some("w1:p1".into()),
        split_from_pane_id: None,
        context: PluginContext::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn herdr_variables() -> HashMap<&'static str, &'static str> {
        HashMap::from([
            ("HERDR_PLUGIN_ID", "isurudr.pins"),
            ("HERDR_BIN_PATH", "/usr/local/bin/herdr"),
            ("HERDR_SOCKET_PATH", "/tmp/herdr.sock"),
            ("HERDR_PLUGIN_STATE_DIR", "/tmp/state"),
            ("HERDR_PLUGIN_CONFIG_DIR", "/tmp/config"),
            ("HERDR_PANE_ID", "w1:p3"),
            (
                "HERDR_PLUGIN_CONTEXT_JSON",
                r#"{"tab_id":"w1:t9","focused_pane_id":"w1:p3","selected_text":"a\nb","workspace_id":"w1"}"#,
            ),
        ])
    }

    fn read(variables: &HashMap<&'static str, &'static str>) -> Result<PluginEnv, String> {
        PluginEnv::from_lookup(|name| variables.get(name).map(|value| (*value).to_string()))
    }

    #[test]
    fn reads_ids_folders_and_selected_text() {
        let mut variables = herdr_variables();
        variables.insert("HERDR_TAB_ID", "w1:t1");
        variables.insert("PIN_SPLIT_FROM_PANE", "w1:p1");

        let env = read(&variables).unwrap();

        assert_eq!(env.tab_id.as_deref(), Some("w1:t1"));
        assert_eq!(env.pane_id.as_deref(), Some("w1:p3"));
        assert_eq!(env.split_from_pane_id.as_deref(), Some("w1:p1"));
        assert_eq!(env.state_dir, PathBuf::from("/tmp/state"));
        assert_eq!(env.context.selected_text.as_deref(), Some("a\nb"));
    }

    #[test]
    fn tab_id_comes_from_the_context_when_the_variable_is_missing() {
        let env = read(&herdr_variables()).unwrap();

        assert_eq!(env.tab_id.as_deref(), Some("w1:t9"));
    }

    #[test]
    fn missing_state_dir_names_the_variable() {
        let mut variables = herdr_variables();
        variables.remove("HERDR_PLUGIN_STATE_DIR");

        let err = read(&variables).unwrap_err();

        assert!(err.contains("HERDR_PLUGIN_STATE_DIR"), "error was: {err}");
    }

    #[test]
    fn missing_or_empty_socket_path_is_an_error() {
        let mut variables = herdr_variables();
        variables.insert("HERDR_SOCKET_PATH", "");
        let empty = read(&variables).unwrap_err();
        variables.remove("HERDR_SOCKET_PATH");
        let missing = read(&variables).unwrap_err();

        for err in [empty, missing] {
            assert!(err.contains("HERDR_SOCKET_PATH"), "error was: {err}");
        }
    }

    #[test]
    fn pin_store_is_under_the_session_key_of_the_socket_path() {
        let env = read(&herdr_variables()).unwrap();

        let store = env.pin_store("w1:t1").unwrap();

        assert_eq!(
            store.path(),
            PathBuf::from("/tmp/state/sessions/_tmp_herdr_sock/tabs/w1:t1.json")
        );
    }
}
