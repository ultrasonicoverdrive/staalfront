//! `cargo run -p sf_icon_gen [-- [--cursors] [<dir>] [--check]]`: write the
//! placeholder strategic icons (and `icons.ron`) to `assets/icons`, or with
//! `--cursors` the placeholder mouse cursors (and `cursors.ron`) to
//! `assets/ui/cursors`; with `--check` only compare them with what is there.
//! Deterministic: running it twice changes nothing.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut check = false;
    let mut cursors = false;
    let mut pictures = false;
    let mut hardware = false;
    let mut only = None;
    let mut sheet = None;
    let mut dir = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--check" => check = true,
            "--cursors" => cursors = true,
            "--pictures" => pictures = true,
            "--hardware" => hardware = true,
            "--sheet" => sheet = args.next().map(PathBuf::from),
            "--only" => only = args.next(),
            "-h" | "--help" => {
                println!(
                    "usage: sf_icon_gen [--cursors] [<output dir, default assets/icons, \
                     or assets/ui/cursors with --cursors>] [--check]\n       \
                     sf_icon_gen --pictures [--hardware] [--only <file stem>] [<output dir, default \
                     assets/ui/pictures>]  (the build pictures; staleness is sf_asset_check's)"
                );
                return ExitCode::SUCCESS;
            }
            other => dir = Some(PathBuf::from(other)),
        }
    }
    if let Some(out) = sheet {
        return write_sheets(&out);
    }
    if pictures {
        return write_pictures(dir, hardware, only.as_deref());
    }
    let (files, side) = if cursors {
        (
            sf_icon_gen::cursors::files(),
            sf_icon_gen::cursors::SIDE as u32,
        )
    } else {
        (sf_icon_gen::files(), sf_icon_gen::SIDE as u32)
    };
    let dir = dir.unwrap_or_else(|| {
        PathBuf::from(if cursors {
            "assets/ui/cursors"
        } else {
            "assets/icons"
        })
    });
    let mut stale = 0;
    for (name, bytes) in files {
        let path = dir.join(&name);
        if check {
            let same = std::fs::read(&path).is_ok_and(|on_disk| {
                if name.ends_with(".png") {
                    match (
                        sf_icon_gen::decode_png_sized(&on_disk, side),
                        sf_icon_gen::decode_png_sized(&bytes, side),
                    ) {
                        (Ok(a), Ok(b)) => a == b,
                        _ => false,
                    }
                } else {
                    sf_icon_gen::same_text(&on_disk, &bytes)
                }
            });
            if !same {
                println!("out of date: {}", path.display());
                stale += 1;
            }
        } else {
            if let Err(e) =
                std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &bytes))
            {
                eprintln!("{}: {e}", path.display());
                return ExitCode::FAILURE;
            }
            println!("wrote {}", path.display());
        }
    }
    if stale > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// `--pictures`: render every build picture (WP11.17h) on the software adapter (or the machine's own
/// GPU with `--hardware`) and write the files and `pictures.ron`. With `--only` one picture is written
/// and the manifest is left alone (for measuring).
fn write_pictures(dir: Option<PathBuf>, hardware: bool, only: Option<&str>) -> ExitCode {
    let assets = PathBuf::from("assets");
    let dir = dir.unwrap_or_else(|| assets.join(sf_data::pictures::PICTURE_DIR));
    let adapter = if hardware {
        sf_render::GpuOptions::test_hardware()
    } else {
        sf_render::GpuOptions::software_only()
    };
    let made = match sf_icon_gen::pictures::generate(&assets, &adapter, only) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("sf_icon_gen --pictures: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("{}: {e}", dir.display());
        return ExitCode::FAILURE;
    }
    for m in &made {
        for (name, png, _) in &m.files {
            let path = dir.join(name);
            if let Err(e) = std::fs::write(&path, png) {
                eprintln!("{}: {e}", path.display());
                return ExitCode::FAILURE;
            }
            println!("wrote {}", path.display());
        }
    }
    if only.is_none() {
        let entries: Vec<_> = made.iter().map(|m| m.entry.clone()).collect();
        let path = dir.join("pictures.ron");
        if let Err(e) = std::fs::write(&path, sf_icon_gen::pictures::manifest_text(&entries)) {
            eprintln!("{}: {e}", path.display());
            return ExitCode::FAILURE;
        }
        println!("wrote {} ({} pictures)", path.display(), entries.len());
    }
    ExitCode::SUCCESS
}

/// `--sheet <dir>`: the contact sheets of the committed build pictures (WP11.17h), one per faction,
/// `pictures_<faction>.png`: each picture at 1:1 and at 4 times, and one of the portraits at 1:1,
/// `portraits_<faction>.png`; the team area in a red player colour. Read from `assets/ui/pictures`; nothing is rendered.
fn write_sheets(out: &std::path::Path) -> ExitCode {
    use sf_data::pictures::{Manifest, PICTURE_DIR, Recipe, faction_word};
    let manifest = Manifest::embedded();
    let recipe = Recipe::embedded();
    let kinds = [
        ("pictures", recipe.largest(), (4, 4)),
        ("portraits", recipe.portrait.size, (0, 9)),
    ];
    // A finished picture has no see-through pixel: what lies under it does not show.
    let well = [0, 0, 0];
    let tint = [190, 60, 50];
    let dir = PathBuf::from("assets").join(PICTURE_DIR);
    let mut factions: Vec<_> = manifest.pictures.iter().map(|e| e.faction).collect();
    factions.sort();
    factions.dedup();
    let sheets = factions
        .into_iter()
        .flat_map(|f| kinds.iter().map(move |k| (f, *k)));
    for (faction, (name, size, layout)) in sheets {
        let mut pics = Vec::new();
        for e in manifest.pictures.iter().filter(|e| e.faction == faction) {
            let path = dir.join(e.file_of(size));
            let img = match sf_render::image::read_png(&path) {
                Ok(i) => i,
                Err(err) => {
                    eprintln!("{}: {err}", path.display());
                    return ExitCode::FAILURE;
                }
            };
            let Some(p) =
                sf_icon_gen::pictures::Picture::from_stacked(img.width, img.height, &img.pixels)
            else {
                eprintln!("{}: not a picture over its mask", path.display());
                return ExitCode::FAILURE;
            };
            println!("{}: {}", faction_word(faction), e.role);
            pics.push((e.role.clone(), p));
        }
        let (w, h, rgba) = sf_icon_gen::pictures::contact_sheet(&pics, well, tint, layout);
        let path = out.join(format!("{name}_{}.png", faction_word(faction)));
        let img = sf_render::image::Rgba8::new(w, h, rgba);
        if let Err(e) = std::fs::create_dir_all(out)
            .map_err(|e| e.to_string())
            .and_then(|()| sf_render::image::write_png(&path, &img).map_err(|e| e.to_string()))
        {
            eprintln!("{}: {e}", path.display());
            return ExitCode::FAILURE;
        }
        println!("wrote {}", path.display());
    }
    ExitCode::SUCCESS
}
