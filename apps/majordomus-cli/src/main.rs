//! The executable: parse, log to stderr, run, exit with the contract's code.
#![warn(missing_docs)]

use std::process::ExitCode;

use clap::Parser;

use majordomus_cli::cli::{Cli, EXIT_USAGE};

fn main() -> ExitCode {
    // which bytes this process is, pinned before anything else runs: a server asked later
    // whether its code still exists compares against this, not against the file at that
    // path by then (I1502)
    let _ = majordomus_cli::lease::started_as();
    let cli = match Cli::try_parse_from(majordomus_cli::cli::arguments(std::env::args_os())) {
        Ok(cli) => cli,
        Err(e) => {
            // clap prints help and version to stdout with status 0, and usage errors to
            // stderr with status 2, which is the contract's usage code.
            let _ = e.print();
            return if e.use_stderr() {
                ExitCode::from(EXIT_USAGE)
            } else {
                ExitCode::SUCCESS
            };
        }
    };
    // a process that may hold the lease runs from a copy of a build output, so that a
    // rebuild of that output never replaces the file the lease names (I2059)
    majordomus_cli::served_executable::serve_from_a_copy(&cli.command);
    majordomus_cli::logging::init();
    match majordomus_cli::commands::run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("majordomus: {err}");
            ExitCode::from(err.exit_code())
        }
    }
}
