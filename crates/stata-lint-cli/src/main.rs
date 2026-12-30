use std::env;

fn main() {
    let command = clap::Command::new(env!("CARGO_BIN_NAME")).version(env!("CARGO_PKG_VERSION"));
    let arguments = env::args_os();

    if arguments.len() == 1 {
        command.get_matches_from([env!("CARGO_BIN_NAME"), "--help"]);
    } else {
        command.get_matches_from(arguments);
    }
}
