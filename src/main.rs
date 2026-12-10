use std::process::ExitCode;

fn main() -> ExitCode {
    let subcommand = std::env::args().nth(1).unwrap_or_default();
    match herdr_pins::commands::run(&subcommand) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("herdr-pins: {err}");
            ExitCode::FAILURE
        }
    }
}
