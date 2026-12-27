//! The economy probe (WP15.2b): prints the economy of the computer players on the seven skirmish maps as
//! Markdown tables, to paste into `docs/rules/economy.md`.
//!
//! `cargo run --release -p sf_headless --example economy_probe [-- TICKS]` (default 12000 ticks).

use std::path::Path;
use std::process::ExitCode;

use sf_headless::probe::{DEFAULT_TICKS, probe, render};

/// The computer-against-computer files of the skirmish maps (same starts as the `_ai` files the menu lists).
const MATCHES: [&str; 7] = [
    "m1_duel", "m2_duel", "m3_duel", "m4_duel", "m5_duel", "m6_duel", "m7_duel",
];

fn main() -> ExitCode {
    let ticks = match std::env::args().nth(1) {
        None => DEFAULT_TICKS,
        Some(text) => match text.parse::<u64>() {
            Ok(n) if n > 0 => n,
            _ => {
                eprintln!("economy_probe: TICKS must be a whole number above 0, got `{text}`");
                return ExitCode::from(2);
            }
        },
    };
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut probes = Vec::new();
    for name in MATCHES {
        let file = assets.join("matches").join(format!("{name}.ron"));
        match probe(&assets, &file, ticks) {
            Ok(p) => probes.push(p),
            Err(e) => {
                eprintln!("economy_probe: {name}: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    print!("{}", render(&probes));
    ExitCode::SUCCESS
}
