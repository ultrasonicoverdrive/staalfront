//! The command line: arguments in, report text out, exit code back.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::check::Checker;
use crate::report::{self, Totals};

/// Exit code: everything passed (warnings allowed unless `--deny-warnings`).
pub const EXIT_OK: u8 = 0;
/// Exit code: at least one file failed a rule.
pub const EXIT_FAILED: u8 = 1;
/// Exit code: the arguments or the paths are unusable.
pub const EXIT_USAGE: u8 = 2;

const HELP: &str = "\
sf_asset_check: checks .glb models against the art brief.

usage: sf_asset_check [options] <path>...
       sf_asset_check --pictures <assets dir>

  --pictures <dir>  the build pictures (WP11.17h) under <dir>/ui/pictures: every priced role with
                    a model has one, made from the inputs that are there now (the hash in
                    pictures.ron); a stale one fails, the fix is
                    `cargo run -p sf_icon_gen -- --pictures`

  <path>            a .glb file, or a folder (its .glb files, not recursive)
  -q, --quiet       only print files that have findings
  --format <f>      text (default) or markdown (a table plus the findings)
  --deny-warnings   warnings also make the exit code 1
  -h, --help        this text

exit code: 0 = no failures, 1 = a file broke a rule, 2 = bad arguments

Per file: the LOD roots <id>_LOD0..2 and their identical node structure and
origin; triangles per LOD against the budget of the file's class (infantry
1500/320/60, two-figure 2x that, vehicle and vessel 4000/1200/300, decor
and wreck 1500/500/150, building 8000/2400/500; the class comes from the role in unit_defs.ron);
at most 6 materials; base-colour textures within the class budget (largest side
1024, buildings 2048; at most 2 per infantry file, 4 otherwise); `team` present for factions and
absent for neutral objects, 20-40 % of the top-down view of LOD0; the lowest
point at Y = 0 (a vessel: the waterline); the node names of the class; the
orientation (vehicles longer along X than Z, infantry upright).
";

/// Run with `args` (without the program name). Reports go to `out`, problems
/// with the arguments to `err`.
pub fn run_cli(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let mut quiet = false;
    let mut markdown = false;
    let mut deny_warnings = false;
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                let _ = write!(out, "{HELP}");
                return EXIT_OK;
            }
            "-q" | "--quiet" => quiet = true,
            "--deny-warnings" => deny_warnings = true,
            "--pictures" => {
                let Some(dir) = it.next() else {
                    let _ = writeln!(err, "sf_asset_check: --pictures needs the assets folder");
                    return EXIT_USAGE;
                };
                return check_pictures(Path::new(dir), out, err);
            }
            "--format" => match it.next().map(String::as_str) {
                Some("text") => markdown = false,
                Some("markdown") => markdown = true,
                other => {
                    let _ = writeln!(
                        err,
                        "sf_asset_check: --format needs text or markdown, got {other:?}"
                    );
                    return EXIT_USAGE;
                }
            },
            flag if flag.starts_with('-') => {
                let _ = writeln!(err, "sf_asset_check: unknown option {flag} (try --help)");
                return EXIT_USAGE;
            }
            path => paths.push(PathBuf::from(path)),
        }
    }
    if paths.is_empty() {
        let _ = writeln!(
            err,
            "sf_asset_check: give at least one file or folder (try --help)"
        );
        return EXIT_USAGE;
    }
    let mut files = Vec::new();
    for path in &paths {
        match expand(path) {
            Ok(found) => files.extend(found),
            Err(e) => {
                let _ = writeln!(err, "sf_asset_check: {e}");
                return EXIT_USAGE;
            }
        }
    }
    let checker = Checker::embedded();
    let reports: Vec<_> = files.iter().map(|f| checker.check_path(f)).collect();
    let text = if markdown {
        report::markdown(&reports)
    } else {
        report::text(&reports, quiet)
    };
    let _ = write!(out, "{text}");
    let totals = Totals::of(&reports);
    if totals.fail > 0 || (deny_warnings && totals.warn > 0) {
        EXIT_FAILED
    } else {
        EXIT_OK
    }
}

/// A file as itself, a folder as its `.glb` files by name.
fn expand(path: &Path) -> Result<Vec<PathBuf>, String> {
    if path.is_dir() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(path)
            .map_err(|e| format!("cannot read folder {}: {e}", path.display()))?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("glb")))
            .collect();
        files.sort();
        if files.is_empty() {
            return Err(format!("no .glb files in {}", path.display()));
        }
        Ok(files)
    } else if path.is_file() {
        Ok(vec![path.to_path_buf()])
    } else {
        Err(format!("{} is neither a file nor a folder", path.display()))
    }
}

/// `--pictures <assets>`: whether the committed build pictures are all there and fresh
/// (`sf_data::pictures::stale_pictures`), with the definitions, light presets, recipe and manifest
/// read from that folder.
fn check_pictures(assets: &Path, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    use sf_data::pictures::{MANIFEST_FILE, Manifest, RECIPE_FILE, stale_pictures};
    let read = |rel: &str| std::fs::read_to_string(assets.join(rel));
    let (recipe, manifest, lights) = match (
        read(RECIPE_FILE),
        read(MANIFEST_FILE),
        read("config/light_look.ron"),
    ) {
        (Ok(r), Ok(m), Ok(l)) => (r, m, l),
        (r, m, l) => {
            let e = [r.err(), m.err(), l.err()].into_iter().flatten().next();
            let _ = writeln!(err, "sf_asset_check: {}: {e:?}", assets.display());
            return EXIT_USAGE;
        }
    };
    let parsed = Manifest::parse(&manifest)
        .map_err(|e| format!("{MANIFEST_FILE}: {e}"))
        .and_then(|m| {
            sf_data::light_look::LightLook::parse(&lights)
                .map(|l| (m, l))
                .map_err(|e| format!("light_look.ron: {e}"))
        })
        .and_then(|(m, l)| {
            sf_data::units::UnitDefs::load(&assets.join("config"), assets)
                .map(|d| (m, l, d))
                .map_err(|e| e.to_string())
        });
    let (manifest, lights, defs) = match parsed {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(out, "FAIL pictures: {e}");
            return EXIT_FAILED;
        }
    };
    let problems = stale_pictures(assets, &defs, &manifest, &recipe, &lights);
    if problems.is_empty() {
        let _ = writeln!(out, "ok   pictures: {} fresh", manifest.pictures.len());
        EXIT_OK
    } else {
        for p in &problems {
            let _ = writeln!(out, "FAIL pictures: {p}");
        }
        let _ = writeln!(
            out,
            "fix: cargo run -p sf_icon_gen -- --pictures (then commit assets/ui/pictures)"
        );
        EXIT_FAILED
    }
}
