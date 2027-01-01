//! Command-line entry point for the coordinated 0.2 compatibility release.

mod fmt;
mod lint;

use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let command = clap::Command::new(env!("CARGO_BIN_NAME"))
        .version(env!("CARGO_PKG_VERSION"))
        .subcommand(fmt::command())
        .subcommand(lint::command());
    let arguments = env::args_os();

    let matches = if arguments.len() == 1 {
        command.get_matches_from([env!("CARGO_BIN_NAME"), "--help"])
    } else {
        command.get_matches_from(arguments)
    };

    match matches.subcommand() {
        Some(("fmt", matches)) => fmt::run(matches),
        Some(("lint", matches)) => lint::run(matches),
        _ => ExitCode::SUCCESS,
    }
}
