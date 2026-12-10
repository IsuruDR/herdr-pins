use std::process::Command;

#[test]
fn unknown_subcommand_prints_usage_and_fails() {
    let output = Command::new(env!("CARGO_BIN_EXE_herdr-pin"))
        .arg("nope")
        .output()
        .expect("run herdr-pin");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("usage: herdr-pin <add|focus|clear|view|restore>"),
        "stderr was: {stderr}"
    );
}
