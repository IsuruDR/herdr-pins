//! Every call from herdr-pins to Herdr goes through this module.
//!
//! Commands and the viewer take `&impl Herdr`, so tests replace Herdr with
//! `fake::FakeHerdr`. `HerdrCli` runs the Herdr CLI through `HERDR_BIN_PATH`, and
//! uses the socket only for `pane.focus`: the 0.9.0 CLI cannot focus a pane by id.

use crate::env::{PluginEnv, SPLIT_FROM_PANE_VAR};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

/// The pane entrypoint id in `herdr-plugin.toml`.
pub const PIN_PANE_ENTRYPOINT: &str = "view";
/// The pane title in `herdr-plugin.toml`. Herdr shows it as the pane label,
/// and `pin_panes_in_tab` finds the pin pane by it.
pub const PIN_PANE_TITLE: &str = "herdr-pins";

/// One entry of `herdr pane list`. Herdr 0.9.0 gives more fields (`cwd`,
/// `terminal_id`, `workspace_id` and others); herdr-pins reads these four.
/// No field tells which process runs in the pane.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PaneEntry {
    pub pane_id: String,
    pub tab_id: String,
    /// The manifest title for a plugin pane, null for a shell pane.
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub focused: bool,
}

impl PaneEntry {
    /// A pin pane has the label `PIN_PANE_TITLE`. After a Herdr restart the
    /// label stays, but the pane holds a plain shell (spike R8).
    pub fn is_pin_pane(&self) -> bool {
        self.label.as_deref() == Some(PIN_PANE_TITLE)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeDirection {
    Left,
    Right,
}

impl ResizeDirection {
    pub fn as_arg(self) -> &'static str {
        match self {
            ResizeDirection::Left => "left",
            ResizeDirection::Right => "right",
        }
    }
}

pub trait Herdr {
    /// Every pane that `herdr pane list` reports.
    fn list_panes(&self) -> Result<Vec<PaneEntry>, HerdrError>;
    /// The ids of the pin panes in a tab: the panes with the label `PIN_PANE_TITLE`.
    fn pin_panes_in_tab(&self, tab_id: &str) -> Result<Vec<String>, HerdrError>;
    /// Opens the pin pane to the right of `target_pane_id` and leaves the focus
    /// where it is. Returns the id of the new pane.
    fn open_pin_pane(&self, target_pane_id: &str) -> Result<String, HerdrError>;
    /// Closes any pane, also a pin pane that Herdr restored as a shell.
    fn close_pane(&self, pane_id: &str) -> Result<(), HerdrError>;
    /// Moves the focus to a plugin pane.
    fn focus_plugin_pane(&self, pane_id: &str) -> Result<(), HerdrError>;
    /// Moves the focus to any pane, with the socket method `pane.focus`.
    fn focus_pane(&self, pane_id: &str) -> Result<(), HerdrError>;
    /// Moves the split edge of a pane by `amount` (a fraction of the split).
    fn resize_pane(
        &self,
        pane_id: &str,
        direction: ResizeDirection,
        amount: f32,
    ) -> Result<(), HerdrError>;
}

#[derive(Debug)]
pub enum HerdrError {
    /// The Herdr binary did not start, or the socket did not answer.
    Unreachable(io::Error),
    /// Herdr answered with an error.
    Refused { code: String, message: String },
    /// Herdr answered with something we cannot read.
    UnexpectedAnswer(String),
}

impl fmt::Display for HerdrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HerdrError::Unreachable(err) => write!(f, "cannot reach Herdr: {err}"),
            HerdrError::Refused { code, message } => {
                write!(f, "Herdr refused the request ({code}): {message}")
            }
            HerdrError::UnexpectedAnswer(answer) => {
                write!(f, "unexpected answer from Herdr: {answer}")
            }
        }
    }
}

impl std::error::Error for HerdrError {}

/// Reads one Herdr answer: `{"id", "result"}` or `{"id", "error": {"code", "message"}}`.
fn parse_answer(answer: &str) -> Result<Value, HerdrError> {
    let value: Value = serde_json::from_str(answer.trim())
        .map_err(|_| HerdrError::UnexpectedAnswer(answer.trim().to_string()))?;
    if let Some(error) = value.get("error") {
        return Err(HerdrError::Refused {
            code: error["code"].as_str().unwrap_or("unknown").to_string(),
            message: error["message"].as_str().unwrap_or("").to_string(),
        });
    }
    value
        .get("result")
        .cloned()
        .ok_or_else(|| HerdrError::UnexpectedAnswer(answer.trim().to_string()))
}

/// The entries in the result of `herdr pane list`.
fn parse_panes(pane_list: &Value) -> Result<Vec<PaneEntry>, HerdrError> {
    serde_json::from_value(pane_list["panes"].clone())
        .map_err(|_| HerdrError::UnexpectedAnswer(pane_list.to_string()))
}

/// The pin panes of a tab.
fn pin_pane_ids(panes: &[PaneEntry], tab_id: &str) -> Vec<String> {
    panes
        .iter()
        .filter(|pane| pane.tab_id == tab_id && pane.is_pin_pane())
        .map(|pane| pane.pane_id.clone())
        .collect()
}

pub struct HerdrCli {
    bin_path: PathBuf,
    socket_path: PathBuf,
    plugin_id: String,
}

impl HerdrCli {
    pub fn new(env: &PluginEnv) -> Self {
        Self {
            bin_path: env.bin_path.clone(),
            socket_path: env.socket_path.clone(),
            plugin_id: env.plugin_id.clone(),
        }
    }

    /// Runs one CLI command. Herdr prints the answer on stdout, or the error
    /// answer on stderr with exit status 1.
    fn cli(&self, args: &[&str]) -> Result<Value, HerdrError> {
        let output = Command::new(&self.bin_path)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(HerdrError::Unreachable)?;
        let answer = if output.status.success() {
            &output.stdout
        } else {
            &output.stderr
        };
        parse_answer(&String::from_utf8_lossy(answer))
    }

    /// Sends one request over the socket: one JSON line out, one JSON line back.
    fn request(&self, method: &str, params: Value) -> Result<Value, HerdrError> {
        let mut stream = UnixStream::connect(&self.socket_path).map_err(HerdrError::Unreachable)?;
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .map_err(HerdrError::Unreachable)?;
        let request =
            json!({ "id": format!("herdr-pins:{method}"), "method": method, "params": params });
        writeln!(stream, "{request}").map_err(HerdrError::Unreachable)?;
        let mut answer = String::new();
        BufReader::new(stream)
            .read_line(&mut answer)
            .map_err(HerdrError::Unreachable)?;
        parse_answer(&answer)
    }
}

impl Herdr for HerdrCli {
    fn list_panes(&self) -> Result<Vec<PaneEntry>, HerdrError> {
        parse_panes(&self.cli(&["pane", "list"])?)
    }

    fn pin_panes_in_tab(&self, tab_id: &str) -> Result<Vec<String>, HerdrError> {
        Ok(pin_pane_ids(&self.list_panes()?, tab_id))
    }

    fn open_pin_pane(&self, target_pane_id: &str) -> Result<String, HerdrError> {
        let split_from = format!("{SPLIT_FROM_PANE_VAR}={target_pane_id}");
        let opened = self.cli(&[
            "plugin",
            "pane",
            "open",
            "--plugin",
            &self.plugin_id,
            "--entrypoint",
            PIN_PANE_ENTRYPOINT,
            "--placement",
            "split",
            "--direction",
            "right",
            "--target-pane",
            target_pane_id,
            "--no-focus",
            "--env",
            &split_from,
        ])?;
        opened["plugin_pane"]["pane"]["pane_id"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| HerdrError::UnexpectedAnswer(opened.to_string()))
    }

    fn close_pane(&self, pane_id: &str) -> Result<(), HerdrError> {
        self.cli(&["pane", "close", pane_id]).map(drop)
    }

    fn focus_plugin_pane(&self, pane_id: &str) -> Result<(), HerdrError> {
        self.cli(&["plugin", "pane", "focus", pane_id]).map(drop)
    }

    fn focus_pane(&self, pane_id: &str) -> Result<(), HerdrError> {
        self.request("pane.focus", json!({ "pane_id": pane_id }))
            .map(drop)
    }

    fn resize_pane(
        &self,
        pane_id: &str,
        direction: ResizeDirection,
        amount: f32,
    ) -> Result<(), HerdrError> {
        let amount = format!("{amount:.2}");
        self.cli(&[
            "pane",
            "resize",
            "--pane",
            pane_id,
            "--direction",
            direction.as_arg(),
            "--amount",
            &amount,
        ])
        .map(drop)
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::cell::RefCell;

    /// Answers from its fields and records every call as one line of text.
    #[derive(Default)]
    pub(crate) struct FakeHerdr {
        /// The answer of `list_panes`.
        pub panes: Vec<PaneEntry>,
        /// The answer of `pin_panes_in_tab`, for any tab.
        pub pin_panes: Vec<String>,
        pub focus_fails: bool,
        pub close_fails: bool,
        pub calls: RefCell<Vec<String>>,
    }

    impl FakeHerdr {
        fn record(&self, call: String) {
            self.calls.borrow_mut().push(call);
        }

        pub fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl Herdr for FakeHerdr {
        fn list_panes(&self) -> Result<Vec<PaneEntry>, HerdrError> {
            self.record("list_panes".into());
            Ok(self.panes.clone())
        }

        fn pin_panes_in_tab(&self, tab_id: &str) -> Result<Vec<String>, HerdrError> {
            self.record(format!("pin_panes_in_tab {tab_id}"));
            Ok(self.pin_panes.clone())
        }

        fn open_pin_pane(&self, target_pane_id: &str) -> Result<String, HerdrError> {
            self.record(format!("open_pin_pane {target_pane_id}"));
            Ok("w1:p9".into())
        }

        fn close_pane(&self, pane_id: &str) -> Result<(), HerdrError> {
            self.record(format!("close_pane {pane_id}"));
            if self.close_fails {
                return Err(HerdrError::Refused {
                    code: "pane_not_found".into(),
                    message: format!("pane {pane_id} not found"),
                });
            }
            Ok(())
        }

        fn focus_plugin_pane(&self, pane_id: &str) -> Result<(), HerdrError> {
            self.record(format!("focus_plugin_pane {pane_id}"));
            Ok(())
        }

        fn focus_pane(&self, pane_id: &str) -> Result<(), HerdrError> {
            self.record(format!("focus_pane {pane_id}"));
            if self.focus_fails {
                return Err(HerdrError::Refused {
                    code: "pane_not_found".into(),
                    message: format!("pane {pane_id} not found"),
                });
            }
            Ok(())
        }

        fn resize_pane(
            &self,
            pane_id: &str,
            direction: ResizeDirection,
            amount: f32,
        ) -> Result<(), HerdrError> {
            self.record(format!(
                "resize_pane {pane_id} {} {amount:.2}",
                direction.as_arg()
            ));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::test_env;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    use std::path::Path;

    /// Writes a shell script that stands in for the Herdr binary. It saves its
    /// arguments to `args.txt` and then runs `body`.
    fn fake_herdr_binary(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("fake-herdr");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n{body}\n",
            dir.join("args.txt").display()
        );
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn cli_with_binary(dir: &Path, body: &str) -> HerdrCli {
        let mut env = test_env(dir);
        env.bin_path = fake_herdr_binary(dir, body);
        HerdrCli::new(&env)
    }

    #[test]
    fn open_pin_pane_never_takes_the_focus_and_returns_the_new_pane_id() {
        let dir = tempfile::tempdir().unwrap();
        let herdr = cli_with_binary(
            dir.path(),
            r#"echo '{"id":"cli","result":{"type":"plugin_pane_opened","plugin_pane":{"plugin_id":"isurudr.pins","entrypoint":"view","pane":{"pane_id":"w1:p9"}}}}'"#,
        );

        let pane_id = herdr.open_pin_pane("w1:p1").unwrap();

        assert_eq!(pane_id, "w1:p9");
        let args = fs::read_to_string(dir.path().join("args.txt")).unwrap();
        assert_eq!(
            args.lines().collect::<Vec<_>>(),
            [
                "plugin",
                "pane",
                "open",
                "--plugin",
                "isurudr.pins",
                "--entrypoint",
                "view",
                "--placement",
                "split",
                "--direction",
                "right",
                "--target-pane",
                "w1:p1",
                "--no-focus",
                "--env",
                "PIN_SPLIT_FROM_PANE=w1:p1",
            ]
        );
    }

    #[test]
    fn error_answer_on_stderr_becomes_refused() {
        let dir = tempfile::tempdir().unwrap();
        let herdr = cli_with_binary(
            dir.path(),
            r#"echo '{"error":{"code":"pane_not_found","message":"pane w1:p1 not found"},"id":"cli"}' >&2; exit 1"#,
        );

        let err = herdr.open_pin_pane("w1:p1").unwrap_err();

        assert!(
            matches!(err, HerdrError::Refused { ref code, .. } if code == "pane_not_found"),
            "error was: {err:?}"
        );
    }

    #[test]
    fn pin_panes_are_the_panes_of_the_tab_with_the_pin_pane_label() {
        let dir = tempfile::tempdir().unwrap();
        let herdr = cli_with_binary(
            dir.path(),
            r#"echo '{"id":"cli","result":{"type":"pane_list","panes":[
              {"pane_id":"w1:p1","tab_id":"w1:t1"},
              {"pane_id":"w1:p2","tab_id":"w1:t1","label":"herdr-pins"},
              {"pane_id":"w1:p3","tab_id":"w1:t2","label":"herdr-pins"},
              {"pane_id":"w1:p4","tab_id":"w1:t1","label":"notes"}]}}'"#,
        );

        assert_eq!(herdr.pin_panes_in_tab("w1:t1").unwrap(), ["w1:p2"]);
    }

    #[test]
    fn list_panes_reads_the_tab_the_label_and_the_focus() {
        let dir = tempfile::tempdir().unwrap();
        let herdr = cli_with_binary(
            dir.path(),
            r#"echo '{"id":"cli","result":{"type":"pane_list","panes":[
              {"pane_id":"w1:p1","tab_id":"w1:t1","label":null,"focused":true,"terminal_id":"term_1","workspace_id":"w1"},
              {"pane_id":"w1:p2","tab_id":"w1:t1","label":"herdr-pins","focused":false,"terminal_id":"term_2","workspace_id":"w1"}]}}'"#,
        );

        let panes = herdr.list_panes().unwrap();

        assert_eq!(
            panes,
            [
                PaneEntry {
                    pane_id: "w1:p1".into(),
                    tab_id: "w1:t1".into(),
                    label: None,
                    focused: true,
                },
                PaneEntry {
                    pane_id: "w1:p2".into(),
                    tab_id: "w1:t1".into(),
                    label: Some("herdr-pins".into()),
                    focused: false,
                },
            ]
        );
        assert!(!panes[0].is_pin_pane());
        assert!(panes[1].is_pin_pane());
    }

    #[test]
    fn close_pane_uses_pane_close_which_also_closes_a_restored_pane() {
        let dir = tempfile::tempdir().unwrap();
        let herdr = cli_with_binary(
            dir.path(),
            r#"echo '{"id":"cli:pane:close","result":{"type":"ok"}}'"#,
        );

        herdr.close_pane("w1:p2").unwrap();

        let args = fs::read_to_string(dir.path().join("args.txt")).unwrap();
        assert_eq!(args.lines().collect::<Vec<_>>(), ["pane", "close", "w1:p2"]);
    }

    #[test]
    fn focus_pane_sends_one_json_line_over_the_socket() {
        let dir = tempfile::tempdir().unwrap();
        let env = test_env(dir.path());
        let listener = UnixListener::bind(&env.socket_path).unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut request = String::new();
            reader.read_line(&mut request).unwrap();
            writeln!(
                reader.get_mut(),
                r#"{{"id":"herdr-pins:pane.focus","result":{{"type":"pane_info","pane":{{"pane_id":"w1:p1"}}}}}}"#
            )
            .unwrap();
            request
        });

        HerdrCli::new(&env).focus_pane("w1:p1").unwrap();

        let request: Value = serde_json::from_str(&server.join().unwrap()).unwrap();
        assert_eq!(request["method"], "pane.focus");
        assert_eq!(request["params"]["pane_id"], "w1:p1");
    }
}
