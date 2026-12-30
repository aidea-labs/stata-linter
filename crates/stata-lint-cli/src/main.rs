mod fmt;

use std::{env, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let command = clap::Command::new(env!("CARGO_BIN_NAME"))
        .version(env!("CARGO_PKG_VERSION"))
        .subcommand(fmt::command());
    let arguments = env::args_os();

    let matches = if arguments.len() == 1 {
        command.get_matches_from([env!("CARGO_BIN_NAME"), "--help"])
    } else {
        command.get_matches_from(arguments)
    };

    match matches.subcommand() {
        Some(("fmt", matches)) => fmt::run(
            matches
                .get_one::<PathBuf>("path")
                .expect("fmt has a default path"),
            matches.get_flag("dry-run"),
        ),
        _ => ExitCode::SUCCESS,
    }
}
