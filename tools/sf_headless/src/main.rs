//! Runs the simulation without a screen: tests, balance, AI-vs-AI.
//!
//! See the `sf_headless` library documentation for the scenario format, the
//! log and the exit codes; `sf_headless --help` for the options.

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = Vec::new();
    for arg in std::env::args_os().skip(1) {
        match arg.into_string() {
            Ok(arg) => args.push(arg),
            Err(arg) => {
                eprintln!("sf_headless: argument {arg:?} is not valid UTF-8");
                return ExitCode::from(sf_headless::cli::EXIT_INVALID);
            }
        }
    }
    // The work runs on its own thread with 8 MiB of stack, the size of the Linux main thread: the Windows
    // main thread has 1 MiB, and a debug build of the world builder once ran over it (WP10.1b-fix). The
    // frames themselves are kept small (`scenario::then`, `tests/small_stack.rs`); this is the margin.
    let worker = std::thread::Builder::new()
        .name("sf_headless".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            sf_headless::cli::run_cli(
                args,
                &mut std::io::stdout().lock(),
                &mut std::io::stderr().lock(),
            )
        });
    let code = match worker.map(std::thread::JoinHandle::join) {
        Ok(Ok(code)) => code,
        Ok(Err(panic)) => std::panic::resume_unwind(panic),
        Err(e) => {
            eprintln!("sf_headless: cannot start the worker thread: {e}");
            return ExitCode::from(sf_headless::cli::EXIT_INVALID);
        }
    };
    ExitCode::from(code)
}
