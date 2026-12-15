//! `cargo run -p sf_look_preview` from the repository root: writes `docs/screenshots/wp11.11a-0/`.
//! Optional: `--root <repo>` and `--out <dir>`.

use std::path::PathBuf;

fn main() {
    let mut root = PathBuf::from(".");
    let mut out = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--root" => root = PathBuf::from(args.next().expect("--root needs a path")),
            "--out" => out = Some(PathBuf::from(args.next().expect("--out needs a path"))),
            other => {
                eprintln!("unknown argument {other}; use --root <repo> --out <dir>");
                std::process::exit(2);
            }
        }
    }
    let out = out.unwrap_or_else(|| root.join(sf_look_preview::OUT_DIR));
    match sf_look_preview::run(&root, &out) {
        Ok(stats) => print!("{}", sf_look_preview::stats_table(&stats)),
        Err(e) => {
            eprintln!("sf_look_preview: {e}");
            std::process::exit(1);
        }
    }
}
