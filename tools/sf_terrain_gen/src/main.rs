//! `cargo run -p sf_terrain_gen [-- [<root>] [--check] [--preview <dir>]]`: write the terrain splat
//! tiles to `<root>/splat` and the tuft atlas to `<root>/tufts` (root default `assets/terrain`), or
//! with `--check` only compare them with what is there (exit code 1 when a file is missing or out
//! of date). `--preview <dir>` also writes the contact sheets
//! (`docs/screenshots/wp11.12r`). Deterministic: running it twice changes nothing.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use sf_terrain_gen::config::Config;

fn main() -> ExitCode {
    let mut check = false;
    let mut dir = None;
    let mut preview = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--check" => check = true,
            "--preview" => preview = args.next().map(PathBuf::from),
            "-h" | "--help" => {
                println!(
                    "usage: sf_terrain_gen [<root, default assets/terrain; writes splat/ and tufts/>] [--check] [--preview <dir>]"
                );
                return ExitCode::SUCCESS;
            }
            other => dir = Some(PathBuf::from(other)),
        }
    }
    let dir = dir.unwrap_or_else(|| PathBuf::from("assets/terrain"));
    let config = Config::shipped();
    // The clock only times the run for the person at the console; it never reaches the files.
    let start = Instant::now();
    let tiles = sf_terrain_gen::render(&config);
    let atlas = sf_terrain_gen::render_tufts(&config, &tiles);
    let grounds = sf_terrain_gen::ore::build_all(&config);
    let deck = sf_terrain_gen::deck::build(&config);
    let files = sf_terrain_gen::all_files(&config, &tiles, &grounds, &deck, &atlas);
    println!("generated in {} ms", start.elapsed().as_millis());
    let mut stale = 0;
    for (name, bytes) in &files {
        let path = dir.join(name);
        if check {
            let mut on_disk = std::fs::read(&path).unwrap_or_default();
            if name.ends_with(".ron") {
                on_disk.retain(|&b| b != b'\r');
            }
            if on_disk != *bytes {
                println!("out of date: {}", path.display());
                stale += 1;
            }
        } else if let Err(e) = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, bytes))
        {
            eprintln!("{}: {e}", path.display());
            return ExitCode::FAILURE;
        } else {
            println!("wrote {} ({} bytes)", path.display(), bytes.len());
        }
    }
    if let Some(pdir) = preview {
        if let Err(e) = std::fs::create_dir_all(&pdir) {
            eprintln!("{}: {e}", pdir.display());
            return ExitCode::FAILURE;
        }
        for (name, bytes) in sf_terrain_gen::preview::files(&config, &tiles, &atlas) {
            let path = pdir.join(&name);
            if let Err(e) = std::fs::write(&path, &bytes) {
                eprintln!("{}: {e}", path.display());
                return ExitCode::FAILURE;
            }
            println!("wrote {} ({} bytes)", path.display(), bytes.len());
        }
    }
    if stale > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
