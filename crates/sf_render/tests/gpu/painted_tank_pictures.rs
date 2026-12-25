//! WP11.12a pictures for the owner's look check: the Meridian heavy tank three times from one view,
//! left to right: set v5 (vertex colours), the Blender-script tank of WP11.8-0
//! (`assets/source/vehicles/meridian_heavy_tank.glb`), and the Rust-painted tank
//! (`assets/source/vehicles_rust/meridian_heavy_tank_painted.glb`, `tools/sf_model_gen` paint).
//! Drawn by the engine's own renderer offscreen. Ignored unless asked, because it only writes
//! pictures:
//!
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test painted_tank_pictures -- --ignored`
//!
//! It writes `compare_three_quarter.png` (45 degrees down, 480 x 360 each) and
//! `atlas.png` (the painted tank's image, doubled, the team mask in blue), `compare_top.png` (80 degrees down) and `compare_game_size.png` (the tank about 45 px long, drawn at 96 x 72 and magnified 5 times with
//! nearest-neighbour), in the order above. With `SF_SAVE_BACKGROUND=1` it also writes the empty scenes
//! (`bg_big.png`, `bg_top.png`, `bg_small.png`) that `tools/measure_painted_pictures.py` needs.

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

fn draw(models: &[LoadedModel], w: u32, h: u32, d: f32, elevation: f32) -> Vec<Rgba8> {
    let set = glb::model_set(models, &[60.0, 30.0]).unwrap();
    let style = Style::embedded()
        .with_palette(&[("blue".into(), [40, 90, 230])])
        .expect("palette");
    let mut inst = Instancer::new(style, (64.0, 64.0));
    inst.set_models(set);
    let mut r = renderer(w, h);
    let at = (128.0_f32, 128.0_f32);
    let mut out = Vec::new();
    // The empty scene first: the background the tank pixels are told from (the last picture; only
    // `tools/measure_painted_pictures.py` reads it).
    inst.update_tick([]);
    let vp = view(
        Vec3::new(at.0, 0.0, at.1),
        d,
        elevation,
        w as f32 / h as f32,
    );
    let frustum = Frustum::from_view_proj(vp);
    inst.build_frame(&FrameView::models_only(&frustum, 1.0), |_, _| 0.0);
    r.set_view_proj(vp);
    r.upload_units(&inst);
    let background = r.render_to_image().expect("render");
    for (shape, model) in models.iter().enumerate() {
        let b = glb::bounds_of(model);
        let mid = (b.min + b.max) * 0.5;
        let centre = Vec3::new(at.0 + mid.x, mid.y, at.1 + mid.z);
        let p = Vec2::new(metres_to_cells(at.0), metres_to_cells(at.1));
        let unit = Motion::from_fixed(shape as u16, 0, p, p, Facing::new(0), Facing::new(0))
            .with_id(UnitId::from_parts(1, 0));
        inst.update_tick([unit]);
        let vp = view(centre, d, elevation, w as f32 / h as f32);
        let frustum = Frustum::from_view_proj(vp);
        inst.build_frame(&FrameView::models_only(&frustum, 1.0), |_, _| 0.0);
        r.set_view_proj(vp);
        r.upload_units(&inst);
        out.push(r.render_to_image().expect("render"));
    }
    out.push(background);
    out
}

fn row(tiles: &[Rgba8], scale: u32) -> Rgba8 {
    let (w, h) = (tiles[0].width * scale, tiles[0].height * scale);
    let n = tiles.len() as u32;
    let mut px = vec![0u8; (w * n * h * 4) as usize];
    for (k, t) in tiles.iter().enumerate() {
        for y in 0..h {
            for x in 0..w {
                let p = t.pixel(x / scale, y / scale);
                let o = (((y * w * n) + k as u32 * w + x) * 4) as usize;
                px[o..o + 4].copy_from_slice(&p);
            }
        }
    }
    Rgba8::new(w * n, h, px)
}

#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_three_tanks_side_by_side() {
    let dir = PathBuf::from(
        std::env::var_os("SF_SAVE_SHOTS").expect("set SF_SAVE_SHOTS to the output folder"),
    );
    let models = [
        load("set_v5/meridian_heavy_tank.glb"),
        load("source/vehicles/meridian_heavy_tank.glb"),
        load("source/vehicles_rust/meridian_heavy_tank_painted.glb"),
    ];
    // The atlas itself, twice the size, the team mask drawn in the blue of the pictures (the shader's
    // rule: alpha 0 is the player colour times the brightness of the grey underneath).
    let tex = models[2].levels[0].parts[0]
        .mesh
        .texture
        .clone()
        .expect("textured");
    let side = tex.width();
    let rgba = tex.rgba();
    let mut px = Vec::new();
    for y in 0..side * 2 {
        for x in 0..side * 2 {
            let i = ((y / 2 * side + x / 2) * 4) as usize;
            let a = u32::from(rgba[i + 3]);
            let lum =
                (u32::from(rgba[i]) * 3 + u32::from(rgba[i + 1]) * 6 + u32::from(rgba[i + 2])) / 10;
            for (k, team) in [40u32, 90, 230].into_iter().enumerate() {
                let masked = team * lum / 255;
                px.push(((u32::from(rgba[i + k]) * a + masked * (255 - a)) / 255) as u8);
            }
            px.push(255);
        }
    }
    image::write_png(&dir.join("atlas.png"), &Rgba8::new(side * 2, side * 2, px)).unwrap();
    // The tank is about 7 m long: 8.5 m from its centre fills the 40 degree view.
    let big = draw(&models, 480, 360, 8.5, 45.0);
    image::write_png(&dir.join("compare_three_quarter.png"), &row(&big[..3], 1)).unwrap();
    // 45 px long: 240 px for the height over (2 d tan 20 degrees) pixels per metre; d = 30 m gives about 45 px.
    let top = draw(&models, 480, 360, 9.5, 80.0);
    image::write_png(&dir.join("compare_top.png"), &row(&top[..3], 1)).unwrap();
    let small = draw(&models, 96, 72, 30.0, 55.0);
    image::write_png(&dir.join("compare_game_size.png"), &row(&small[..3], 5)).unwrap();
    if std::env::var_os("SF_SAVE_BACKGROUND").is_some() {
        image::write_png(&dir.join("bg_big.png"), &big[3]).unwrap();
        image::write_png(&dir.join("bg_top.png"), &top[3]).unwrap();
        image::write_png(&dir.join("bg_small.png"), &small[3]).unwrap();
    }
}
