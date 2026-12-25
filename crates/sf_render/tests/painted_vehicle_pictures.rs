//! WP11.12b pictures: every painted vehicle of `assets/set_v6` drawn by the engine's own renderer
//! offscreen (lavapipe in the container). Ignored unless asked, because it only writes pictures:
//!
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test painted_vehicle_pictures -- --ignored`
//!
//! It writes `lineup_three_quarter.png` (the 16 vehicles, 45 degrees down, 4 x 4 tiles of 320 x 240),
//! `lineup_game_size.png` (top row: set v5 as shipped, bottom row: set v6, the vehicles at game size
//! drawn at 128 x 96 and magnified 2 times with nearest-neighbour; the two vessels from further away)
//! and `lineup_top.png` (80 degrees down, the team mask seen from above).

use std::path::PathBuf;

use glam::camera::rh;
use glam::{Mat4, Vec3};
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::glb::{self, AxisConvention, LoadedModel};
use sf_render::image::{self, Rgba8};
use sf_render::{FrameView, Frustum, GpuOptions, Instancer, Motion, Renderer, Style, UnitId};

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn load(rel: &str) -> LoadedModel {
    glb::load_glb_file(&assets().join(rel), &AxisConvention::ENGINE)
        .unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn renderer(w: u32, h: u32) -> Renderer {
    let mut r = Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r
}

/// From the front-right, `elevation` degrees down, `d` metres from the centre.
fn view(centre: Vec3, d: f32, elevation_deg: f32, aspect: f32) -> Mat4 {
    // cos/sin of the azimuth (35 degrees from +X towards +Z) and of 45 and 55 degrees.
    let (ca, sa) = (0.819_f32, 0.574_f32);
    let (ce, se) = if elevation_deg > 70.0 {
        (0.174_f32, 0.985_f32)
    } else if elevation_deg > 50.0 {
        (0.574_f32, 0.819_f32)
    } else {
        (0.707_f32, 0.707_f32)
    };
    let eye = centre + Vec3::new(ca * ce, se, sa * ce) * d;
    let proj = rh::proj::directx::perspective(40_f32.to_radians(), aspect, 0.1, d * 4.0);
    let up = if elevation_deg > 70.0 {
        -Vec3::Z
    } else {
        Vec3::Y
    };
    proj * rh::view::look_at_mat4(eye, centre, up)
}

/// Which model of the list is drawn with `d(model)` metres of distance; one picture per model.
fn draw_each(
    models: &[LoadedModel],
    w: u32,
    h: u32,
    d: impl Fn(&LoadedModel) -> f32,
    elevation: f32,
) -> Vec<Rgba8> {
    let set = glb::model_set(models, &[60.0, 30.0]).unwrap();
    let style = Style::embedded()
        .with_palette(&[("blue".into(), [40, 90, 230])])
        .expect("palette");
    let mut inst = Instancer::new(style, (64.0, 64.0));
    inst.set_models(set);
    let mut r = renderer(w, h);
    let at = (128.0_f32, 128.0_f32);
    let mut out = Vec::new();
    for (shape, model) in models.iter().enumerate() {
        let b = glb::bounds_of(model);
        let mid = (b.min + b.max) * 0.5;
        let centre = Vec3::new(at.0 + mid.x, mid.y, at.1 + mid.z);
        let p = Vec2::new(metres_to_cells(at.0), metres_to_cells(at.1));
        let unit = Motion::from_fixed(shape as u16, 0, p, p, Facing::new(0), Facing::new(0))
            .with_id(UnitId::from_parts(1, 0));
        inst.update_tick([unit]);
        let vp = view(centre, d(model), elevation, w as f32 / h as f32);
        let frustum = Frustum::from_view_proj(vp);
        inst.build_frame(&FrameView::models_only(&frustum, 1.0), |_, _| 0.0);
        r.set_view_proj(vp);
        r.upload_units(&inst);
        out.push(r.render_to_image().expect("render"));
    }
    out
}

/// `cols` tiles per row, magnified `scale` times.
fn grid(tiles: &[Rgba8], cols: usize, scale: u32) -> Rgba8 {
    let (tw, th) = (tiles[0].width * scale, tiles[0].height * scale);
    let rows = tiles.len().div_ceil(cols) as u32;
    let w = tw * cols as u32;
    let mut px = vec![0u8; (w * th * rows * 4) as usize];
    for (k, t) in tiles.iter().enumerate() {
        let (cx, cy) = ((k % cols) as u32 * tw, (k / cols) as u32 * th);
        for y in 0..th {
            for x in 0..tw {
                let o = (((cy + y) * w + cx + x) * 4) as usize;
                px[o..o + 4].copy_from_slice(&t.pixel(x / scale, y / scale));
            }
        }
    }
    Rgba8::new(w, th * rows, px)
}

fn diagonal(m: &LoadedModel) -> f32 {
    let b = glb::bounds_of(m);
    (b.max - b.min).length()
}

fn is_vessel(m: &LoadedModel) -> bool {
    glb::bounds_of(m).max.x - glb::bounds_of(m).min.x > 12.0
}

#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_painted_vehicles_in_lineups() {
    let dir = PathBuf::from(
        std::env::var_os("SF_SAVE_SHOTS").expect("set SF_SAVE_SHOTS to the output folder"),
    );
    let stems = sf_stems();
    let v6: Vec<LoadedModel> = stems
        .iter()
        .map(|s| load(&format!("set_v6/{s}.glb")))
        .collect();
    let v5: Vec<LoadedModel> = stems
        .iter()
        .map(|s| load(&format!("set_v5/{s}.glb")))
        .collect();
    let big = draw_each(&v6, 320, 240, |m| diagonal(m) * 1.05, 45.0);
    image::write_png(&dir.join("lineup_three_quarter.png"), &grid(&big, 4, 1)).unwrap();
    let top = draw_each(&v6, 320, 240, |m| diagonal(m) * 0.95, 80.0);
    image::write_png(&dir.join("lineup_top.png"), &grid(&top, 4, 1)).unwrap();
    let dist = |m: &LoadedModel| if is_vessel(m) { 44.0 } else { 22.0 };
    let mut small = draw_each(&v5, 128, 96, dist, 55.0);
    small.extend(draw_each(&v6, 128, 96, dist, 55.0));
    image::write_png(
        &dir.join("lineup_game_size.png"),
        &grid(&small, stems.len() / 2, 2),
    )
    .unwrap();
}

/// The stems of the vehicles: the files of `assets/set_v6`, sorted.
fn sf_stems() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(assets().join("set_v6"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "glb"))
        // The map props of WP11.12o and the construction center of WP11.12l-2 live in the same folder; they are
        // not vehicles.
        .filter(|p| {
            let n = p.file_name().unwrap().to_string_lossy();
            !n.starts_with("neutral_prop_")
                && !n.starts_with("meridian_construction_center")
                && !n.starts_with("meridian_vehicle_factory")
                && !n.starts_with("meridian_barracks")
                && !n.starts_with("meridian_refinery")
                && !n.starts_with("meridian_power_plant")
                && !n.starts_with("meridian_radar")
                && !n.starts_with("meridian_ore_silo")
                && !n.contains("_wreck_")
        })
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

/// A measurement, not a test that can fail: the time the engine's loader needs for the 16 vehicles of
/// set v5 and of set v6 (PNG decode, mip chain and all), five rounds, alternating. Relative timings on
/// a shared machine only.
///
/// `cargo test --release -p sf_render --test painted_vehicle_pictures load_time -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, run by hand"]
fn load_time_of_the_vehicles_in_set_v5_and_v6() {
    let stems = sf_stems();
    let bytes = |set: &str| -> Vec<Vec<u8>> {
        stems
            .iter()
            .map(|s| std::fs::read(assets().join(set).join(format!("{s}.glb"))).unwrap())
            .collect()
    };
    let (v5, v6) = (bytes("set_v5"), bytes("set_v6"));
    let time = |files: &[Vec<u8>]| {
        let t = std::time::Instant::now();
        for f in files {
            let m = glb::load_glb(f, &AxisConvention::ENGINE).unwrap();
            std::hint::black_box(m);
        }
        t.elapsed().as_secs_f64() * 1000.0
    };
    for round in 0..5 {
        println!(
            "round {round}: set v5 {:.1} ms, set v6 {:.1} ms (16 files, {} and {} bytes)",
            time(&v5),
            time(&v6),
            v5.iter().map(Vec::len).sum::<usize>(),
            v6.iter().map(Vec::len).sum::<usize>()
        );
    }
}
