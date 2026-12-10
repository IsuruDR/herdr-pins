//! Picks the text to pin.
//!
//! A copy mode selection comes in the plugin context. A mouse selection is gone
//! before the action runs, but Herdr copied it to the clipboard
//! (`ui.copy_on_select`), so we read the clipboard. This is a workaround with a
//! cost: text copied between the selection and the shortcut is pinned instead.

use std::fmt;
use std::io;
use std::process::{Command, Stdio};

#[derive(Debug, PartialEq, Eq)]
pub enum TextError {
    /// No selection, and the clipboard is empty.
    Empty,
    /// No clipboard tool is installed for this platform.
    NoClipboardTool,
    /// A clipboard tool ran and failed.
    ClipboardFailed(String),
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TextError::Empty => write!(f, "nothing to pin: select text first"),
            TextError::NoClipboardTool => write!(
                f,
                "no clipboard tool found: herdr-pins needs pbpaste (macOS), wl-paste or xclip (Linux)"
            ),
            TextError::ClipboardFailed(reason) => {
                write!(f, "could not read the clipboard: {reason}")
            }
        }
    }
}

impl std::error::Error for TextError {}

/// The copy mode selection when there is one, else the clipboard.
pub fn pick_text(
    selected_text: Option<&str>,
    read_clipboard: impl FnOnce() -> Result<String, TextError>,
) -> Result<String, TextError> {
    if let Some(selection) = selected_text.filter(|text| !text.trim().is_empty()) {
        return Ok(selection.to_string());
    }
    let clipboard = read_clipboard()?;
    if clipboard.trim().is_empty() {
        Err(TextError::Empty)
    } else {
        Ok(clipboard)
    }
}

/// One command that prints the clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipboardCommand {
    pub program: &'static str,
    pub args: &'static [&'static str],
}

/// The clipboard commands for an operating system, in the order we try them.
pub fn clipboard_commands(os: &str) -> &'static [ClipboardCommand] {
    const MACOS: &[ClipboardCommand] = &[ClipboardCommand {
        program: "pbpaste",
        args: &[],
    }];
    const LINUX: &[ClipboardCommand] = &[
        ClipboardCommand {
            program: "wl-paste",
            args: &["--no-newline"],
        },
        ClipboardCommand {
            program: "xclip",
            args: &["-selection", "clipboard", "-o"],
        },
    ];
    match os {
        "macos" => MACOS,
        "linux" => LINUX,
        _ => &[],
    }
}

/// Reads the clipboard with the commands of this platform.
pub fn read_clipboard() -> Result<String, TextError> {
    read_with(clipboard_commands(std::env::consts::OS))
}

/// Runs the commands in order and returns the output of the first one that
/// succeeds. A command that is not installed is skipped.
pub fn read_with(commands: &[ClipboardCommand]) -> Result<String, TextError> {
    let mut failure = None;
    for command in commands {
        let output = Command::new(command.program)
            .args(command.args)
            .stdin(Stdio::null())
            .output();
        match output {
            Ok(output) if output.status.success() => {
                return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
            }
            Ok(output) => {
                failure = Some(format!(
                    "{} exited with {}: {}",
                    command.program,
                    output.status,
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => failure = Some(format!("{}: {err}", command.program)),
        }
    }
    Err(failure.map_or(TextError::NoClipboardTool, TextError::ClipboardFailed))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MISSING: ClipboardCommand = ClipboardCommand {
        program: "herdr-pin-no-such-tool",
        args: &[],
    };

    #[test]
    fn copy_mode_selection_wins_over_the_clipboard() {
        let text = pick_text(Some("from copy mode"), || {
            unreachable!("the clipboard must not be read")
        });

        assert_eq!(text.unwrap(), "from copy mode");
    }

    #[test]
    fn blank_selection_falls_back_to_the_clipboard() {
        let text = pick_text(Some("  \n"), || Ok("from the clipboard".into()));

        assert_eq!(text.unwrap(), "from the clipboard");
    }

    #[test]
    fn clipboard_text_is_taken_as_it_comes() {
        let selection = "% echo after-click\nafter-click\ni";

        let text = pick_text(None, || Ok(selection.into()));

        assert_eq!(text.unwrap(), selection);
    }

    #[test]
    fn empty_clipboard_is_an_error() {
        assert_eq!(pick_text(None, || Ok(" \n".into())), Err(TextError::Empty));
    }

    #[test]
    fn read_with_skips_a_missing_tool_and_uses_the_next() {
        let commands = [
            MISSING,
            ClipboardCommand {
                program: "sh",
                args: &["-c", "printf 'hello'"],
            },
        ];

        assert_eq!(read_with(&commands).unwrap(), "hello");
    }

    #[test]
    fn read_with_reports_a_missing_tool_and_a_failing_tool() {
        assert_eq!(read_with(&[MISSING]), Err(TextError::NoClipboardTool));

        let failing = ClipboardCommand {
            program: "sh",
            args: &["-c", "exit 3"],
        };
        let Err(TextError::ClipboardFailed(reason)) = read_with(&[failing]) else {
            panic!("expected ClipboardFailed");
        };
        assert!(reason.starts_with("sh exited"), "reason was: {reason}");
    }

    #[test]
    fn only_macos_and_linux_have_clipboard_commands() {
        assert_eq!(clipboard_commands("macos")[0].program, "pbpaste");
        assert_eq!(clipboard_commands("linux").len(), 2);
        assert!(clipboard_commands("windows").is_empty());
    }
}
