//! `cargo run -p sf_model_gen [-- [<dir>] [--check] [--table] [--painted] [--vehicles]]`: write the models of set v5 to
//! `assets/set_v5`, or with `--check` only compare them with what is there (exit code 1 when a
//! file is missing or out of date), or with `--table` print the triangles per level, or with
//! `--painted` write (or check) the painted proof tank to `assets/source/vehicles_rust` (WP11.12a)
//! and nothing else, or with `--vehicles` write (or check) the painted vehicles of set v6 to
//! `assets/set_v6` (WP11.12b) and print their numbers.
//! `--set v6 [--only <category>]` writes (or with `--check` compares) the categories of set v6 (WP11.12g:
//! vehicles, structures, infantry, props, bridge, outcrop) to `assets/set_v6`; `--only` picks one. The vehicles are
//! the same bytes as `--vehicles` writes.
//! Deterministic: running it twice changes nothing.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut check = false;
    let mut table = false;
    let mut painted = false;
    let mut vehicles = false;
    let mut kit_demo = false;
    let mut dir = None;
    let mut set = None;
    let mut only = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--set" => set = args.next(),
            "--only" => only = args.next(),
            "--check" => check = true,
            "--table" => table = true,
            "--painted" => painted = true,
            "--vehicles" => vehicles = true,
            "--kit-demo" => kit_demo = true,
            "-h" | "--help" => {
                println!(
                    "usage: sf_model_gen [<output dir, default assets/set_v5>] [--check] [--table] [--painted] [--vehicles] [--kit-demo <dir>] [--set v6 [--only vehicles|structures|infantry|props]]"
                );
                return ExitCode::SUCCESS;
            }
            other => dir = Some(PathBuf::from(other)),
        }
    }
    if kit_demo {
        return run_kit_demo(dir);
    }
    if let Some(set) = set {
        return run_set(&set, only.as_deref(), dir, check);
    }
    if only.is_some() {
        eprintln!("--only needs --set v6");
        return ExitCode::FAILURE;
    }
    if table {
        for m in sf_model_gen::set::all() {
            let t = m.triangles();
            println!("| `{}.glb` | {} | {} | {} |", m.stem, t[0], t[1], t[2]);
        }
        return ExitCode::SUCCESS;
    }
    if vehicles {
        let dir = dir.unwrap_or_else(|| PathBuf::from(sf_model_gen::VEHICLES_DIR));
        let mut stale = 0;
        for v in sf_model_gen::vehicles() {
            let s = &v.painted.stats;
            println!(
                "{}: tris {:?}, {} px, {} charts, {:.1} texels/m, {:.1} % covered, team mask {:.1} %, glb {} bytes, {} ms",
                v.model.stem,
                s.triangles,
                s.side,
                s.charts,
                s.texels_per_metre,
                100.0 * s.covered_texels as f64 / f64::from(s.side * s.side),
                100.0 * s.team_share,
                s.glb_bytes,
                s.millis.iter().sum::<u128>()
            );
            let path = dir.join(format!("{}.glb", v.model.stem));
            if check {
                if std::fs::read(&path).ok().as_deref() != Some(v.painted.glb.as_slice()) {
                    println!("out of date: {}", path.display());
                    stale += 1;
                }
            } else if let Err(e) =
                std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &v.painted.glb))
            {
                eprintln!("{}: {e}", path.display());
                return ExitCode::FAILURE;
            }
        }
        return if stale > 0 {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        };
    }
    if painted {
        let dir = dir.unwrap_or_else(|| PathBuf::from(sf_model_gen::PAINTED_DIR));
        let mut stale = 0;
        let (model, p) = sf_model_gen::painted();
        println!("{} {:#?}", model.stem, p.stats);
        let files = [
            (format!("{}_painted.glb", model.stem), p.glb),
            (format!("{}_painted.png", model.stem), p.png),
        ];
        for (name, bytes) in files {
            let path = dir.join(&name);
            if check {
                if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
                    println!("out of date: {}", path.display());
                    stale += 1;
                }
            } else if let Err(e) =
                std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &bytes))
            {
                eprintln!("{}: {e}", path.display());
                return ExitCode::FAILURE;
            } else {
                println!("wrote {} ({} bytes)", path.display(), bytes.len());
            }
        }
        return if stale > 0 {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        };
    }
    let dir = dir.unwrap_or_else(|| PathBuf::from("assets/set_v5"));
    let mut stale = 0;
    for (name, bytes) in sf_model_gen::files() {
        let path = dir.join(&name);
        if check {
            if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
                println!("out of date: {}", path.display());
                stale += 1;
            }
        } else if let Err(e) =
            std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &bytes))
        {
            eprintln!("{}: {e}", path.display());
            return ExitCode::FAILURE;
        } else {
            println!("wrote {}", path.display());
        }
    }
    // The restyled cutscene parts go under assets/ (only with the default output folder).
    if dir.as_path() == std::path::Path::new("assets/set_v5") {
        for (rel, bytes) in sf_model_gen::cutout_files() {
            let path = PathBuf::from("assets").join(&rel);
            if check {
                if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
                    println!("out of date: {}", path.display());
                    stale += 1;
                }
            } else if let Err(e) = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&path, &bytes))
            {
                eprintln!("{}: {e}", path.display());
                return ExitCode::FAILURE;
            }
        }
    }
    if stale > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// `--set <name> [--only <category>]`: only set v6 exists beyond the default set v5.
fn run_set(set: &str, only: Option<&str>, dir: Option<PathBuf>, check: bool) -> ExitCode {
    use sf_model_gen::v6;
    if set != "v6" {
        eprintln!("unknown set `{set}`, expected v6");
        return ExitCode::FAILURE;
    }
    let only = match only.map(v6::Category::parse).transpose() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let dir = dir.unwrap_or_else(|| PathBuf::from(v6::DIR));
    let files = v6::files(only);
    if files.is_empty() {
        println!("nothing to do: that category of set v6 has no model yet");
    }
    let mut stale = 0;
    for (name, bytes) in files {
        let path = dir.join(&name);
        if check {
            if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
                println!("out of date: {}", path.display());
                stale += 1;
            }
        } else if let Err(e) =
            std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &bytes))
        {
            eprintln!("{}: {e}", path.display());
            return ExitCode::FAILURE;
        } else {
            println!("wrote {} ({} bytes)", path.display(), bytes.len());
        }
    }
    if stale > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// `--kit-demo <dir>`: paint the demo sheets of the architecture and prop kit (WP11.12i) and the test house into `<dir>`
/// (default `target/kit_demo`). Development aid for the render tool; not part of any set.
fn run_kit_demo(dir: Option<PathBuf>) -> ExitCode {
    let dir = dir.unwrap_or_else(|| PathBuf::from("target/kit_demo"));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("{}: {e}", dir.display());
        return ExitCode::FAILURE;
    }
    for (name, bytes) in sf_model_gen::v6::kit::arch_demo::files() {
        let path = dir.join(&name);
        if let Err(e) = std::fs::write(&path, &bytes) {
            eprintln!("{}: {e}", path.display());
            return ExitCode::FAILURE;
        }
        println!("wrote {} ({} bytes)", path.display(), bytes.len());
    }
    ExitCode::SUCCESS
}
