//! WP11.12g likeness harness: one glb drawn by the engine's own renderer at the **concept camera**
//! (the angle of the concept images, to lay beside them) and at the two **game zooms** (what the player
//! sees). The views are data, `assets/design/views.ron`; this file only reads them.
//!
//! ```text
//! SF_SAVE_SHOTS=<dir> [SF_GLB=set_v6/veyran_heavy_tank.glb] \
//!   cargo test -p sf_render --test gpu -- concept_views:: --ignored
//! ```
//!
//! writes `<stem>_concept.png`, `<stem>_zoom_012.png` and `<stem>_zoom_030.png` into `<dir>`. `SF_GLB`
//! is a path under `assets/` (default the Meridian heavy tank of set v6), or several separated by commas. The side-by-side with the
//! concept image is made outside the repo (`docs/pipeline/likeness.md`). Two ordinary tests pin the
//! numbers of `views.ron` and draw the heavy tank through the same function the tool uses.

use std::path::PathBuf;

use glam::camera::rh;
use glam::{DVec2, Mat4, Vec3};
use serde::Deserialize;
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::glb::{self, AxisConvention, LoadedModel};
use sf_render::image::{self, Rgba8};
use sf_render::{
    Camera, CameraConfig, FrameView, Frustum, GpuOptions, Instancer, Motion, Renderer, Style,
    UnitId,
};

#[derive(Debug, Deserialize, PartialEq)]
struct Concept {
    azimuth_left_deg: f32,
    elevation_deg: f32,
    fov_y_deg: f32,
    distance_in_diagonals: f32,
    background: (u8, u8, u8),
    size: (u32, u32),
}

#[derive(Debug, Deserialize, PartialEq)]
struct GameView {
    name: String,
    zoom: f64,
    size: (u32, u32),
}

#[derive(Debug, Deserialize, PartialEq)]
struct Views {
    concept: Concept,
    game: Vec<GameView>,
}

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn views() -> Views {
    let text = std::fs::read_to_string(assets().join("design/views.ron")).expect("views.ron");
    ron::from_str(&text).expect("views.ron parses")
}

fn renderer(w: u32, h: u32, background: [u8; 3]) -> Renderer {
    let mut r = Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_background(background);
    r
}

/// The camera of the concept images: in front of the vehicle (+X), turned `azimuth_left_deg` towards its
/// left side (-Z), `elevation_deg` above the horizon, looking at the middle of the bounding box.
fn concept_view_proj(c: &Concept, centre: Vec3, diagonal: f32) -> Mat4 {
    let (az, el) = (
        (-c.azimuth_left_deg).to_radians(),
        c.elevation_deg.to_radians(),
    );
    let d = diagonal * c.distance_in_diagonals;
    let eye = centre + Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin()) * d;
    let aspect = c.size.0 as f32 / c.size.1 as f32;
    let proj = rh::proj::directx::perspective(c.fov_y_deg.to_radians(), aspect, 0.1, d * 4.0);
    proj * rh::view::look_at_mat4(eye, centre, Vec3::Y)
}

/// Draw the model once through `view_proj` on a `size` frame.
fn draw(
    model: &LoadedModel,
    at: (f32, f32),
    size: (u32, u32),
    background: [u8; 3],
    view_proj: Mat4,
) -> Rgba8 {
    let set = glb::model_set(std::slice::from_ref(model), &[60.0, 30.0]).unwrap();
    let style = Style::embedded()
        .with_palette(&[("blue".into(), [40, 90, 230])])
        .expect("palette");
    let mut inst = Instancer::new(style, (64.0, 64.0));
    inst.set_models(set);
    let p = Vec2::new(metres_to_cells(at.0), metres_to_cells(at.1));
    let unit = Motion::from_fixed(0, 0, p, p, Facing::new(0), Facing::new(0))
        .with_id(UnitId::from_parts(1, 0));
    inst.update_tick([unit]);
    let frustum = Frustum::from_view_proj(view_proj);
    inst.build_frame(&FrameView::models_only(&frustum, 1.0), |_, _| 0.0);
    let mut r = renderer(size.0, size.1, background);
    r.set_view_proj(view_proj);
    r.upload_units(&inst);
    r.render_to_image().expect("render")
}

/// The three pictures of a glb under `assets/`: `(file suffix, image)`. Models are drawn at their finest
/// level (the game picks the level by distance; at these zooms that is level 0 anyway).
fn render_views(glb_rel: &str) -> Vec<(String, Rgba8)> {
    let model = glb::load_glb_file(&assets().join(glb_rel), &AxisConvention::ENGINE)
        .unwrap_or_else(|e| panic!("{glb_rel}: {e}"));
    let v = views();
    let b = glb::bounds_of(&model);
    let mid = (b.min + b.max) * 0.5;
    let at = (128.0_f32, 128.0_f32);
    let centre = Vec3::new(at.0 + mid.x, mid.y, at.1 + mid.z);
    let bg = [
        v.concept.background.0,
        v.concept.background.1,
        v.concept.background.2,
    ];
    let mut out = vec![(
        "concept".to_owned(),
        draw(
            &model,
            at,
            v.concept.size,
            bg,
            concept_view_proj(&v.concept, centre, (b.max - b.min).length()),
        ),
    )];
    for g in &v.game {
        let mut cam = Camera::new(CameraConfig::default(), g.size.0, g.size.1);
        cam.set_zoom(g.zoom);
        cam.set_focus(DVec2::new(f64::from(centre.x), f64::from(centre.z)));
        out.push((
            g.name.clone(),
            draw(&model, at, g.size, bg, cam.view_proj()),
        ));
    }
    out
}

#[test]
fn views_ron_holds_the_decided_numbers() {
    let v = views();
    assert_eq!(
        v.concept,
        Concept {
            azimuth_left_deg: 35.0,
            elevation_deg: 30.0,
            fov_y_deg: 30.0,
            distance_in_diagonals: 1.5,
            background: (128, 128, 128),
            size: (800, 450),
        }
    );
    assert_eq!(
        v.game,
        vec![
            GameView {
                name: "zoom_012".into(),
                zoom: 0.12,
                size: (1280, 720)
            },
            GameView {
                name: "zoom_030".into(),
                zoom: 0.30,
                size: (1280, 720)
            },
        ]
    );
}

/// The tool's own path on a real model: three pictures of the heavy tank, each with grey ground at the
/// corner and the tank in the middle, and the tank bigger at the closer zoom.
#[test]
fn the_heavy_tank_is_drawn_at_the_concept_camera_and_both_game_zooms() {
    let shots = render_views("set_v6/meridian_heavy_tank.glb");
    let names: Vec<&str> = shots.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(names, ["concept", "zoom_012", "zoom_030"]);
    assert_eq!((shots[0].1.width, shots[0].1.height), (800, 450));
    assert_eq!((shots[1].1.width, shots[1].1.height), (1280, 720));
    // Pixels that differ from the grey background (3 per channel slack for the sRGB round trip).
    let model_pixels = |img: &Rgba8| {
        (0..img.height)
            .flat_map(|y| (0..img.width).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let p = img.pixel(x, y);
                p[..3].iter().any(|c| c.abs_diff(128) > 3)
            })
            .count()
    };
    for (name, img) in &shots {
        let corner = img.pixel(2, 2);
        assert!(
            corner[..3].iter().all(|c| c.abs_diff(128) <= 3),
            "{name}: corner is {corner:?}, not the grey background"
        );
        assert!(model_pixels(img) > 500, "{name}: no tank in the picture");
    }
    assert!(
        model_pixels(&shots[1].1) > model_pixels(&shots[2].1),
        "the closer zoom 0.12 shows the tank bigger than 0.30"
    );
}

#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn write_the_views_of_one_glb() {
    let dir = PathBuf::from(
        std::env::var_os("SF_SAVE_SHOTS").expect("set SF_SAVE_SHOTS to the output folder"),
    );
    // One file, or several separated by commas (WP11.12o: the props of a sheet).
    let list = std::env::var("SF_GLB").unwrap_or_else(|_| "set_v6/meridian_heavy_tank.glb".into());
    std::fs::create_dir_all(&dir).unwrap();
    for rel in list.split(',').filter(|r| !r.is_empty()) {
        let stem = std::path::Path::new(rel)
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        for (name, img) in render_views(rel) {
            image::write_png(&dir.join(format!("{stem}_{name}.png")), &img).unwrap();
        }
    }
}
