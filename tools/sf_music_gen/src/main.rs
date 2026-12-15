//! CLI verifier and catalog reporter for Staalfront's 9 original music tracks.
//!
//! Usage:
//!   `cargo run -p sf_music_gen -- --check`
//!   `cargo run -p sf_music_gen -- --table`

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sf_music_gen::{BUDGET_BYTES, verify_all};

fn default_music_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio/music")
}

fn main() -> ExitCode {
    let mut show_table = false;
    let mut check_only = false;
    let mut music_dir = default_music_dir();

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--check" => check_only = true,
            "--table" => show_table = true,
            "--music-dir" => {
                let Some(val) = args.next() else {
                    eprintln!("sf_music_gen: --music-dir requires a path");
                    return ExitCode::from(2);
                };
                music_dir = PathBuf::from(val);
            }
            "--help" | "-h" => {
                println!(
                    "Usage: sf_music_gen [--check] [--table] [--music-dir PATH]\n\
                     Verifies assets/audio/music/*.ogg against pinned hashes, decode metrics, and budget."
                );
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("sf_music_gen: unknown option '{other}' (try --help)");
                return ExitCode::from(2);
            }
        }
    }
    if !show_table && !check_only {
        check_only = true;
    }

    let reports = match verify_all(&music_dir) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("sf_music_gen: verification failed: {e}");
            return ExitCode::FAILURE;
        }
    };

    let total_bytes: u64 = reports.iter().map(|r| r.size_bytes).sum();
    if show_table {
        println!("| Bank ID | File | Mood | BPM | Key | Len | Size (B) | RMS | Peak | FNV-1a |");
        println!("|---|---|---|---:|---|---:|---:|---:|---:|---|");
        for r in &reports {
            println!(
                "| `{}` | `{}` | {} | {} | {} | {:.1}s | {} | {:.4} | {:.4} | `0x{:016x}` |",
                r.spec.bank_name,
                r.spec.file,
                r.spec.mood.name(),
                r.spec.bpm,
                r.spec.key,
                r.duration_s,
                r.size_bytes,
                r.rms_mono,
                r.peak,
                r.fnv1a_hash
            );
        }
        println!(
            "\nTotal: {} tracks, {} bytes ({:.2} MiB / {:.2} MiB budget)",
            reports.len(),
            total_bytes,
            total_bytes as f64 / 1_048_576.0,
            BUDGET_BYTES as f64 / 1_048_576.0
        );
    }
    if check_only || !show_table {
        println!(
            "sf_music_gen: OK ({} tracks verified, {} bytes <= {} budget)",
            reports.len(),
            total_bytes,
            BUDGET_BYTES
        );
    }
    ExitCode::SUCCESS
}
