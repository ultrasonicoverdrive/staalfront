//! `cargo run -p sf_fx_gen [-- [<dir>] [--check] [--preview <dir>]]`: write the effect textures to
//! `assets/fx`, or with `--check` only compare them with what is there (exit code 1 when a file is
//! missing or out of date). `--preview <dir>` also writes the contact sheets for people to look at
//! (`docs/screenshots/wp11.12f`). Deterministic: running it twice changes nothing.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use sf_fx_gen::config::Config;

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
                    "usage: sf_fx_gen [<output dir, default assets/fx>] [--check] [--preview <dir>]"
                );
                return ExitCode::SUCCESS;
            }
            other => dir = Some(PathBuf::from(other)),
        }
    }
    let dir = dir.unwrap_or_else(|| PathBuf::from("assets/fx"));
    let config = Config::shipped();
    let start = Instant::now();
    let rendered = sf_fx_gen::render(&config);
    let files = sf_fx_gen::files_of(&config, &rendered);
    println!("generated in {} ms", start.elapsed().as_millis());
    let mut stale = 0;
    for (name, bytes) in &files {
        let path = dir.join(name);
        if check {
            if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
                println!("out of date: {}", path.display());
                stale += 1;
            }
        } else if let Err(e) =
            std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, bytes))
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
        for (name, bytes) in sf_fx_gen::preview::files(&config, &rendered) {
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
