//! GPU tests for terrain splatting (WP11.11j1): normal signs (+X / +Z), grass family mask,
//! Mishkinis height blending (sublayers and sim-type borders), runtime wear map, far-mean fade,
//! wet mud vs matte grass specular, `splat_off` VRAM & bit-identity, photo precedence, and
//! software-adapter goldens.
//!
//! Regenerate the goldens on the software adapter (no `SF_TEST_GPU=hardware`) with
//! `SF_UPDATE_GOLDEN=1`.

use std::path::PathBuf;
use std::sync::Arc;

use glam::Vec3;
use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_data::terrain_weights::WeightMask;
use sf_render::camera::DVec2;
use sf_render::detail::DetailTexture;
use sf_render::image::{Rgba8, Tolerance, compare, read_png, write_png};
use sf_render::scene::Lighting;
use sf_render::terrain_look::{SplatLook, TerrainLooks};
use sf_render::terrain_photo::PhotoSet;
use sf_render::terrain_splat::{
    LAYER_NAMES, SPLAT_LAYERS, SPLAT_MANIFEST_PATH, SplatLayer, SplatSet, encode_nr_component,
    srgb_to_linear,
};
use sf_render::texture::BaseTexture;
use sf_render::{Camera, CameraConfig, GpuOptions, Renderer};

const W: u32 = 160;
const H: u32 = 120;
const GW: u32 = 320;
const GH: u32 = 180;

const TOLERANCE: Tolerance = Tolerance {
    channel: 16,
    max_ratio: 0.03,
};

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn headless(w: u32, h: u32) -> Renderer {
    if std::env::var("SF_TEST_GPU").as_deref() == Ok("hardware") {
        return Renderer::headless(w, h, &GpuOptions::test_hardware()).expect("hardware GPU");
    }
    Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"))
}

fn headless_software_only(w: u32, h: u32) -> Renderer {
    Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"))
}

fn flat_map(cw: u32, ch: u32, ids: Vec<u8>) -> Map {
    let (w, h) = (cw * 4, ch * 4);
    let m = Map::from_parts(
        w,
        h,
        64.0,
        vec!["grass".into(), "sand".into()],
        vec![0; ((w + 1) * (h + 1)) as usize],
        vec![0; (w * h) as usize],
    )
    .expect("map");
    m.with_terrain(
        TerrainLayer::new(cw, ch, ids).expect("layer"),
        &TerrainTypes::embedded(),
    )
    .expect("terrain")
}

fn make_layer(
    name: &str,
    side: u32,
    albedo_fn: impl Fn(u32, u32) -> [u8; 4],
    nr_fn: impl Fn(u32, u32) -> [u8; 4],
    far_srgb: [u8; 3],
    height_mean: u8,
) -> SplatLayer {
    let mut a = Vec::with_capacity((side * side * 4) as usize);
    let mut n = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            a.extend_from_slice(&albedo_fn(x, y));
            n.extend_from_slice(&nr_fn(x, y));
        }
    }
    SplatLayer {
        name: name.to_owned(),
        albedo: Arc::new(BaseTexture::from_rgba(side, side, a).unwrap()),
        nr: Arc::new(DetailTexture::from_rgba(side, side, n).unwrap()),
        far_mean_srgb: far_srgb,
        height_mean,
    }
}

fn solid_layer(name: &str, side: u32, rgb: [u8; 3], height: u8, rough: u8) -> SplatLayer {
    make_layer(
        name,
        side,
        |_, _| [rgb[0], rgb[1], rgb[2], height],
        |_, _| [128, 128, rough, 0],
        rgb,
        height,
    )
}

fn synth_set(side: u32, tile_m: f32, layers: [SplatLayer; SPLAT_LAYERS]) -> SplatSet {
    let far_mean_linear = std::array::from_fn(|i| {
        let c = layers[i].far_mean_srgb;
        [
            srgb_to_linear(c[0]),
            srgb_to_linear(c[1]),
            srgb_to_linear(c[2]),
            f32::from(layers[i].height_mean) / 255.0,
        ]
    });
    SplatSet::from_textures(side, tile_m, layers, far_mean_linear).unwrap()
}

fn base_look() -> SplatLook {
    let mut l = TerrainLooks::embedded().splat().unwrap().clone();
    l.repeat.far_amount = 0.0;
    l.repeat.vary_amount = 0.0;
    l.detail_from_m = 500.0;
    l.detail_until_m = 1000.0;
    l
}

fn mean_rgb(img: &Rgba8, x0: u32, y0: u32, x1: u32, y1: u32) -> [f64; 3] {
    let mut sums = [0.0f64; 3];
    let mut n = 0.0f64;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = img.pixel(x, y);
            sums[0] += f64::from(p[0]);
            sums[1] += f64::from(p[1]);
            sums[2] += f64::from(p[2]);
            n += 1.0;
        }
    }
    [sums[0] / n, sums[1] / n, sums[2] / n]
}

fn luma(rgb: [f64; 3]) -> f64 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn top_down_persp(w: u32, h: u32, cx: f32, cz: f32, height: f32) -> glam::Mat4 {
    let eye = Vec3::new(cx, height, cz + 0.01);
    let target = Vec3::new(cx, 0.0, cz);
    let view = glam::camera::rh::view::look_at_mat4(eye, target, Vec3::new(0.0, 0.0, -1.0));
    let proj = glam::camera::rh::proj::directx::perspective(
        std::f32::consts::FRAC_PI_3,
        w as f32 / h as f32,
        0.5,
        500.0,
    );
    proj * view
}

fn render_splat(
    map: &Map,
    splat: SplatSet,
    look: SplatLook,
    weights: Option<WeightMask>,
    light: Lighting,
    vp: glam::Mat4,
) -> Rgba8 {
    let mut r = headless(W, H);
    r.set_scene(&[]);
    r.set_lighting(light);
    r.set_terrain_splat_look(Some(look));
    r.set_terrain_splat_weights(weights);
    r.set_terrain_splat(Some(splat));
    r.set_terrain(map);
    r.set_view_proj(vp);
    r.render_to_image().expect("render")
}

fn flat_lighting(to_light: Vec3) -> Lighting {
    Lighting {
        // `Lighting::direction` points from the sun into the scene.
        direction: -to_light.normalize(),
        color: Vec3::splat(1.0),
        ambient: Vec3::splat(0.05),
        ambient_ground: Vec3::splat(0.05),
        team_saturation: 1.0,
        team_value: 1.0,
        ..Lighting::default()
    }
}

/// M1 + M2: R = +X, G = +Z (texel rows downward) encoded as `128 + 127 * n`.
#[test]
fn splat_normals_brighten_the_sun_side_in_both_x_and_z() {
    let side = 64u32;
    let map = flat_map(8, 8, vec![0; 64]); // 32x32 m grass
    let weights = WeightMask::from_raw(32, 32, vec![0; 32 * 32 * 4]);
    let mut look = base_look();
    look.specular = 0.0;
    look.ambient_specular = 0.0;

    let pos_x = encode_nr_component(0.75);
    let neg_x = encode_nr_component(-0.75);
    let pos_z = encode_nr_component(0.75);
    let neg_z = encode_nr_component(-0.75);

    // Sun from +X: left half (nx = +0.75) brighter than right half (nx = -0.75).
    let layers_x: [SplatLayer; SPLAT_LAYERS] = std::array::from_fn(|i| {
        if i == 0 {
            make_layer(
                LAYER_NAMES[0],
                side,
                |_, _| [160, 160, 160, 128],
                |x, _| {
                    let rx = if x < side / 2 { pos_x } else { neg_x };
                    [rx, 128, 240, 0]
                },
                [160, 160, 160],
                128,
            )
        } else {
            solid_layer(LAYER_NAMES[i], side, [160, 160, 160], 128, 240)
        }
    });
    let vp_x = top_down_persp(W, H, 16.0, 16.0, 16.0);
    let img_x = render_splat(
        &map,
        synth_set(side, 32.0, layers_x),
        look.clone(),
        Some(weights.clone()),
        flat_lighting(Vec3::new(1.0, 0.8, 0.0)),
        vp_x,
    );
    let left_x = luma(mean_rgb(&img_x, 20, 40, 60, 80));
    let right_x = luma(mean_rgb(&img_x, 100, 40, 140, 80));
    assert!(
        left_x > right_x + 30.0,
        "+X normal must brighten under +X sun: left={left_x:.1} right={right_x:.1}"
    );

    // Sun from +Z: bottom half (nz = +0.75, rows downward -> larger Z) brighter than top half (nz = -0.75).
    let layers_z: [SplatLayer; SPLAT_LAYERS] = std::array::from_fn(|i| {
        if i == 0 {
            make_layer(
                LAYER_NAMES[0],
                side,
                |_, _| [160, 160, 160, 128],
                |_, y| {
                    let gz = if y >= side / 2 { pos_z } else { neg_z };
                    [128, gz, 240, 0]
                },
                [160, 160, 160],
                128,
            )
        } else {
            solid_layer(LAYER_NAMES[i], side, [160, 160, 160], 128, 240)
        }
    });
    let img_z = render_splat(
        &map,
        synth_set(side, 32.0, layers_z),
        look,
        Some(weights),
        flat_lighting(Vec3::new(0.0, 0.8, 1.0)),
        vp_x,
    );
    // Camera up is -Z, so small Z (y < side/2, nz = -0.75) is screen-top and large Z (y >= side/2, nz = +0.75) is screen-bottom.
    let top_z = luma(mean_rgb(&img_z, 50, 20, 110, 45));
    let bot_z = luma(mean_rgb(&img_z, 50, 75, 110, 100));
    assert!(
        bot_z > top_z + 30.0,
        "+Z normal (rows downward) must brighten under +Z sun: bot={bot_z:.1} top={top_z:.1}"
    );
}

/// M3: non-grass terrain types are untouched by the splat: water always, and ore, road, rock and bridge when the set has no
/// tile for them (since WP11.11j4a, WP11.18c3 and WP11.18c4 the shipped set has: `ore_ground_gpu.rs`, `road_rock_gpu.rs`,
/// `deck_gpu.rs`).
#[test]
fn non_grass_terrain_types_are_untouched_by_the_splat() {
    let shipped = SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).unwrap();
    assert!(shipped.grounds().iter().all(Option::is_some));
    let without = SplatSet {
        ore: None,
        road: None,
        rock: None,
        deck: None,
        ..shipped.clone()
    };
    let every_type = vec![1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1];
    untouched_by_the_splat(every_type, without);
    assert!(shipped.deck.is_some());
    let bridges = vec![5, 2, 2, 5, 2, 2, 5, 5, 2, 5, 5, 2, 5, 2, 5, 2];
    let no_deck = SplatSet {
        deck: None,
        ..shipped.clone()
    };
    untouched_by_the_splat(bridges, no_deck);
    untouched_by_the_splat(vec![2; 16], shipped);
}

fn untouched_by_the_splat(ids: Vec<u8>, set: SplatSet) {
    let map = flat_map(4, 4, ids);
    let vp = top_down_persp(W, H, 8.0, 8.0, 12.0);

    let img_off = {
        let mut r_off = headless(W, H);
        r_off.set_scene(&[]);
        r_off.set_terrain(&map);
        r_off.set_view_proj(vp);
        r_off.render_to_image().unwrap()
    };
    let img_on = {
        let mut r_on = headless(W, H);
        r_on.set_scene(&[]);
        r_on.set_terrain_splat(Some(set));
        r_on.set_terrain(&map);
        r_on.set_view_proj(vp);
        r_on.render_to_image().unwrap()
    };

    assert_eq!(
        img_on.pixels, img_off.pixels,
        "non-grass terrain types must remain bit-identical with splat on"
    );
}

/// M4: at equal weight, the raised layer wins completely over the lower layer (Mishkinis height blend).
#[test]
fn raised_layer_wins_over_lower_layer_at_equal_weight() {
    let side = 32u32;
    let map = flat_map(4, 4, vec![0; 16]);
    // Equal weights: dry = 128 (~0.502), green = 127 (~0.498).
    let weights = WeightMask::from_raw(16, 16, [128, 0, 0, 0].repeat(16 * 16));
    let layers: [SplatLayer; SPLAT_LAYERS] = [
        solid_layer(LAYER_NAMES[0], side, [230, 30, 30], 40, 240), // low red
        solid_layer(LAYER_NAMES[1], side, [30, 30, 230], 245, 240), // raised blue
        solid_layer(LAYER_NAMES[2], side, [120, 120, 120], 128, 240),
        solid_layer(LAYER_NAMES[3], side, [60, 50, 37], 110, 120),
        solid_layer(LAYER_NAMES[4], side, [150, 150, 150], 140, 200),
    ];
    let img = render_splat(
        &map,
        synth_set(side, 4.0, layers),
        base_look(),
        Some(weights),
        flat_lighting(Vec3::new(0.2, 1.0, 0.2)),
        top_down_persp(W, H, 8.0, 8.0, 10.0),
    );
    let m = mean_rgb(&img, 40, 30, 120, 90);
    assert!(
        m[2] > m[0] + 100.0,
        "raised blue layer must win at equal weight: {m:?}"
    );
}

/// M5: sim-type border between grass and road shifts according to splat composite height.
#[test]
fn sim_type_border_follows_splat_height() {
    let side = 32u32;
    // Left half (cells x=0..2) grass (0), right half (cells x=2..4) road (1).
    let mut ids = Vec::new();
    for _z in 0..4 {
        ids.extend_from_slice(&[0, 0, 1, 1]);
    }
    let map = flat_map(4, 4, ids);
    let weights = WeightMask::from_raw(16, 16, vec![0; 16 * 16 * 4]);
    let mut look = base_look();
    look.specular = 0.0;
    look.ambient_specular = 0.0;
    let vp = top_down_persp(W, H, 8.0, 8.0, 6.0);

    let render_with_h = |h: u8| {
        let layers: [SplatLayer; SPLAT_LAYERS] = [
            solid_layer(LAYER_NAMES[0], side, [20, 180, 20], h, 240),
            solid_layer(LAYER_NAMES[1], side, [20, 180, 20], h, 240),
            solid_layer(LAYER_NAMES[2], side, [20, 180, 20], h, 240),
            solid_layer(LAYER_NAMES[3], side, [20, 180, 20], h, 240),
            solid_layer(LAYER_NAMES[4], side, [20, 180, 20], h, 240),
        ];
        let img = render_splat(
            &map,
            synth_set(side, 4.0, layers),
            look.clone(),
            Some(weights.clone()),
            flat_lighting(Vec3::new(0.0, 1.0, 0.0)),
            vp,
        );
        // Border strip centred on x = 8.0 m (screen center x = W/2).
        mean_rgb(&img, W / 2 - 4, H / 2 - 6, W / 2 + 4, H / 2 + 6)
    };
    let high_grass = render_with_h(250);
    let low_grass = render_with_h(5);
    // Road is warm tan (high R), grass is bright green (low R, high G).
    let diff = (high_grass[0] - low_grass[0]).abs() + (high_grass[1] - low_grass[1]).abs();
    assert!(
        diff > 40.0,
        "border must respond to grass splat height: high={high_grass:?} low={low_grass:?}"
    );
    assert!(
        high_grass[1] > low_grass[1] && high_grass[0] < low_grass[0],
        "high grass should push onto road: high={high_grass:?} low={low_grass:?}"
    );
}

/// Regression for grouped border height blending: at a 3-grass + 1-road corner with equal
/// heights (`0.5`), the summed grass weight (0.64) must beat the lone road corner (0.36)
/// rather than letting road outscore three split grass corners.
#[test]
fn three_grass_one_road_corner_groups_grass_weight() {
    let side = 32u32;
    let mut ids = vec![0u8; 16];
    ids[2 * 4 + 2] = 1; // Only cell (2, 2) is road; the other 15 cells are grass.
    let map = flat_map(4, 4, ids);
    let weights = WeightMask::from_raw(16, 16, vec![0; 16 * 16 * 4]);
    let mut look = base_look();
    look.specular = 0.0;
    look.ambient_specular = 0.0;
    let vp = top_down_persp(W, H, 8.0, 8.0, 6.0);
    // Equal height 128 (~0.502) matching road's 0.5 height.
    let layers: [SplatLayer; SPLAT_LAYERS] = [
        solid_layer(LAYER_NAMES[0], side, [20, 180, 20], 128, 240),
        solid_layer(LAYER_NAMES[1], side, [20, 180, 20], 128, 240),
        solid_layer(LAYER_NAMES[2], side, [20, 180, 20], 128, 240),
        solid_layer(LAYER_NAMES[3], side, [20, 180, 20], 128, 240),
        solid_layer(LAYER_NAMES[4], side, [20, 180, 20], 128, 240),
    ];
    let img = render_splat(
        &map,
        synth_set(side, 4.0, layers),
        look,
        Some(weights),
        flat_lighting(Vec3::new(0.0, 1.0, 0.0)),
        vp,
    );
    // Check the road-side corner around the shared vertex (8, 8):
    // at height 6m, fov 60deg, 1m = 17.32 px. Over x,z in [8.0..8.87] (where the road cell begins),
    // also sample the full ramp neighbourhood [6.85..9.15] so the assertion is robust to border wobble.
    let mut grass_px = 0u32;
    let mut total_px = 0u32;
    for y in (H / 2 - 20)..(H / 2 + 20) {
        for x in (W / 2 - 20)..(W / 2 + 20) {
            let p = img.pixel(x, y);
            if p[1] > p[0].saturating_add(40) {
                grass_px += 1;
            }
            total_px += 1;
        }
    }
    let grass_frac = f64::from(grass_px) / f64::from(total_px);
    let corner = mean_rgb(&img, W / 2 - 20, H / 2 - 20, W / 2 + 20, H / 2 + 20);
    // Also check pure road cell interior (10, 10) is actually road and not overridden by grass.
    let road_interior = mean_rgb(&img, 110, 90, 125, 105);
    assert!(
        road_interior[0] > road_interior[1] + 10.0,
        "road cell interior must stay road: {road_interior:?}"
    );
    // With grouped height-blend, grass wins whenever w_road < 0.5 (measured 0.685, G-R=99.5).
    // With the ungrouped per-corner bug, road eats further in (measured 0.665, G-R=95.2).
    assert!(
        grass_frac > 0.675 && corner[1] > corner[0] + 97.5,
        "grouped 3-grass vs 1-road corner at equal height must favour grass: frac={grass_frac:.3} corner={corner:?}"
    );
}

/// M6: the strongest wear any use may leave (0.8, the limit of `wear.mud.cap` and `wear.ditch.mud`) makes grass draw pure
/// mud; write_rect updates only the stamped patch. Above that lies what only a ditch writes: 1.0 is standing water
/// (WP12.9-8), dark over the mud.
#[test]
fn the_most_used_wear_is_mud_everywhere_and_full_wear_is_water() {
    let most_used = (0.8f32 * 255.0).round() as u8;
    let side = 32u32;
    let map = flat_map(4, 4, vec![0; 16]);
    let weights = WeightMask::from_raw(16, 16, vec![0; 16 * 16 * 4]);
    let layers: [SplatLayer; SPLAT_LAYERS] = [
        solid_layer(LAYER_NAMES[0], side, [20, 200, 20], 128, 240), // grass green
        solid_layer(LAYER_NAMES[1], side, [200, 200, 20], 128, 240),
        solid_layer(LAYER_NAMES[2], side, [180, 100, 40], 128, 220),
        solid_layer(LAYER_NAMES[3], side, [220, 20, 220], 128, 240), // distinctive magenta mud
        solid_layer(LAYER_NAMES[4], side, [150, 150, 150], 128, 220),
    ];
    let mut r = headless(W, H);
    r.set_scene(&[]);
    r.set_lighting(flat_lighting(Vec3::new(0.0, 1.0, 0.0)));
    r.set_terrain_splat_look(Some(base_look()));
    r.set_terrain_splat_weights(Some(weights));
    r.set_terrain_splat(Some(synth_set(side, 4.0, layers)));
    r.set_terrain(&map);
    r.set_view_proj(top_down_persp(W, H, 8.0, 8.0, 10.0));

    let clean = r.render_to_image().unwrap();
    let cm = mean_rgb(&clean, 40, 30, 120, 90);
    assert!(cm[1] > cm[0] + 60.0, "clean grass should be green: {cm:?}");

    // Stamp a non-square sub-rect (x=0..8, y=0..10 on the 16x16 m map) to verify row stride and bounds.
    let (rx, ry, rw, rh) = (0u32, 0u32, 8u32, 10u32);
    r.write_terrain_wear_rect(rx, ry, rw, rh, &vec![most_used; (rw * rh) as usize]);
    let patch = r.render_to_image().unwrap();
    let stamped = mean_rgb(&patch, 25, 25, 65, 60);
    let unstamped_right = mean_rgb(&patch, 95, 25, 135, 60);
    let unstamped_bottom = mean_rgb(&patch, 25, 100, 65, 116);
    assert!(
        stamped[0] > 120.0 && stamped[2] > 120.0 && stamped[1] < 50.0,
        "stamped non-square wear rect must render mud: {stamped:?}"
    );
    assert!(
        unstamped_right[1] > unstamped_right[0] + 60.0,
        "right of wear rect must remain green: {unstamped_right:?}"
    );
    assert!(
        unstamped_bottom[1] > unstamped_bottom[0] + 60.0,
        "below wear rect must remain green: {unstamped_bottom:?}"
    );

    r.fill_terrain_wear(most_used);
    let worn = r.render_to_image().unwrap();
    let wm = mean_rgb(&worn, 40, 30, 120, 90);
    assert!(
        wm[0] > 120.0 && wm[2] > 120.0 && wm[1] < 50.0,
        "wear=0.8 must be mud everywhere: {wm:?}"
    );

    r.fill_terrain_wear(255);
    let flooded = r.render_to_image().unwrap();
    let water = mean_rgb(&flooded, 40, 30, 120, 90);
    println!("mud {wm:?}, water {water:?}");
    assert!(
        water[0] < wm[0] * 0.8 && water[2] < wm[2] * 0.8,
        "wear=1.0 must be water, darker than the mud: {water:?} against {wm:?}"
    );
}

/// M7: past `detail_until_m`, the rendered ground is the smooth linear `far_mean`.
#[test]
fn past_detail_until_m_the_picture_is_the_far_mean() {
    let side = 32u32;
    let map = flat_map(8, 8, vec![0; 64]);
    let weights = WeightMask::from_raw(32, 32, vec![0; 32 * 32 * 4]);
    let far_srgb = [30, 180, 40];
    let layers: [SplatLayer; SPLAT_LAYERS] = std::array::from_fn(|i| {
        make_layer(
            LAYER_NAMES[i],
            side,
            // Stark black/white checker (far from green) to catch any leaked detail!
            |x, y| {
                let c = if (x / 8 + y / 8) % 2 == 0 { 255 } else { 0 };
                [c, c, c, 128]
            },
            |_, _| [128, 128, 240, 0],
            far_srgb,
            128,
        )
    });
    let mut look = base_look();
    look.detail_from_m = 4.0;
    look.detail_until_m = 8.0;
    let img = render_splat(
        &map,
        synth_set(side, 4.0, layers),
        look,
        Some(weights),
        flat_lighting(Vec3::new(0.0, 1.0, 0.0)),
        top_down_persp(W, H, 16.0, 16.0, 30.0),
    );
    let m = mean_rgb(&img, 40, 30, 120, 90);
    assert!(
        m[1] > m[0] + 60.0 && m[1] > m[2] + 60.0,
        "past detail_until_m must render far_mean green instead of B/W checker: {m:?}"
    );
}

/// M8: wet mud (low roughness) catches a brighter sun highlight than matte grass (high roughness).
#[test]
fn wet_mud_catches_a_brighter_sun_highlight_than_matte_grass() {
    let side = 32u32;
    let map = flat_map(8, 8, vec![0; 64]);
    let weights = WeightMask::from_raw(32, 32, vec![0; 32 * 32 * 4]);
    let mut look = base_look();
    look.specular = 1.0;
    look.ambient_specular = 0.0;
    look.min_roughness = 0.25;

    // Camera on south (+Z), sun on north (-Z) at matching elevation so the specular lobe hits the centre.
    let eye = Vec3::new(16.0, 10.0, 26.0);
    let target = Vec3::new(16.0, 0.0, 16.0);
    let view = glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(
        std::f32::consts::FRAC_PI_4,
        W as f32 / H as f32,
        0.5,
        200.0,
    );
    let vp = proj * view;
    let light = flat_lighting((eye - target).normalize() * Vec3::new(1.0, 1.0, -1.0));

    let render_rough = |rough: u8| {
        let layers: [SplatLayer; SPLAT_LAYERS] =
            std::array::from_fn(|i| solid_layer(LAYER_NAMES[i], side, [60, 50, 37], 128, rough));
        let img = render_splat(
            &map,
            synth_set(side, 4.0, layers),
            look.clone(),
            Some(weights.clone()),
            light,
            vp,
        );
        luma(mean_rgb(
            &img,
            W / 2 - 12,
            H / 2 - 12,
            W / 2 + 12,
            H / 2 + 12,
        ))
    };
    let mud = render_rough(70); // ~0.27 roughness
    let grass = render_rough(245); // ~0.96 roughness
    assert!(
        mud > grass + 15.0,
        "wet mud must catch a brighter sun highlight than matte grass: mud={mud:.1} grass={grass:.1}"
    );
}

/// M10: default `Renderer` has splat off (16 B dummies), and 256 m map matches exact VRAM budget.
#[test]
fn splat_off_uses_dummy_vram_and_on_matches_budget() {
    let map = flat_map(64, 64, vec![0; 64 * 64]); // 256 x 256 m
    {
        let mut r_off = headless(64, 64);
        r_off.set_scene(&[]);
        r_off.set_terrain(&map);
        assert_eq!(r_off.terrain_splat_bytes(), 16);
    }
    let set = SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).unwrap();
    {
        let mut r_on = headless(64, 64);
        r_on.set_scene(&[]);
        r_on.set_terrain_splat(Some(set));
        r_on.set_terrain(&map);
        // 14,396,060 before the ore ground of WP11.11j4a: two more 512 px layers with mips (2 x 1,398,100 B); 17,192,260
        // before the road and the rock of WP11.18c3: four more; 22,850,196 before the deck of WP11.18c4: two more, and two
        // bytes a square metre for the ruts.
        assert_eq!(r_on.terrain_splat_bytes(), 25_777_468);
    }
}

/// M10 (bit-identity): disabling splat produces the exact same pixels as a fresh renderer and
/// matches the procedural grass colour (never sampling the 1x1 black dummy arrays).
/// Note: dummy splat textures are 16 B total (1x1 placeholders), not 0 B.
#[test]
fn splat_off_is_bit_identical_and_uses_zero_vram() {
    // Grass in the middle, where its colour is read, and every other type round it (WP11.18c3).
    let ids = vec![1, 2, 3, 4, 5, 0, 0, 1, 3, 0, 0, 4, 1, 3, 5, 2];
    let map = flat_map(4, 4, ids);
    let vp = top_down_persp(W, H, 8.0, 8.0, 12.0);
    let set = SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).unwrap();

    let base = {
        let mut r_base = headless(W, H);
        r_base.set_scene(&[]);
        r_base.set_terrain(&map);
        r_base.set_view_proj(vp);
        let img = r_base.render_to_image().unwrap();
        assert_eq!(r_base.terrain_splat_bytes(), 16);
        img
    };
    let gm = mean_rgb(&base, 72, 52, 88, 68);
    assert!(
        gm[1] > 50.0 && gm[0] > 40.0,
        "splat_off must draw procedural grass, not dummy black: {gm:?}"
    );
    let off = {
        let mut r_toggle = headless(W, H);
        r_toggle.set_scene(&[]);
        r_toggle.set_terrain_splat(Some(set));
        r_toggle.set_terrain_splat(None);
        r_toggle.set_terrain(&map);
        r_toggle.set_view_proj(vp);
        let img = r_toggle.render_to_image().unwrap();
        assert_eq!(r_toggle.terrain_splat_bytes(), 16);
        img
    };
    assert_eq!(off.pixels, base.pixels);
}

/// M13: when both photo tiles and splat tiles are supplied, photo mode wins and disables splat.
#[test]
fn photo_mode_disables_splat() {
    let map = flat_map(4, 4, vec![0; 16]);
    let vp = top_down_persp(W, H, 8.0, 8.0, 10.0);
    let photo = PhotoSet::load(&assets()).unwrap();
    let splat = SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).unwrap();

    let img_photo = {
        let mut r_photo = headless(W, H);
        r_photo.set_scene(&[]);
        r_photo.set_terrain_photo(Some(photo.clone()));
        r_photo.set_terrain(&map);
        r_photo.set_view_proj(vp);
        r_photo.render_to_image().unwrap()
    };
    let img_both = {
        let mut r_both = headless(W, H);
        r_both.set_scene(&[]);
        r_both.set_terrain_photo(Some(photo));
        r_both.set_terrain_splat(Some(splat));
        r_both.set_terrain(&map);
        r_both.set_view_proj(vp);
        let img = r_both.render_to_image().unwrap();
        assert_eq!(r_both.terrain_splat_bytes(), 16);
        img
    };

    assert_eq!(img_both.pixels, img_photo.pixels);
}

fn check_golden(name: &str, got: &Rgba8) {
    let path = golden_dir().join(name);
    if std::env::var_os("SF_UPDATE_GOLDEN").is_some() {
        write_png(&path, got).expect("save golden");
        return;
    }
    let want = read_png(&path).unwrap_or_else(|e| panic!("missing golden {}: {e}", path.display()));
    let diff = compare(got, &want, TOLERANCE.channel).expect("size match");
    assert!(
        diff.within(TOLERANCE),
        "{name}: differed by max_channel={}, ratio={:.4}",
        diff.max_channel,
        diff.ratio()
    );
}

#[test]
fn splat_goldens_match_on_software_adapter() {
    let map = sf_data::map::Map::load(&assets().join("maps/m1")).unwrap();
    let set = SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).unwrap();
    let mut r = headless_software_only(GW, GH);
    r.set_scene(&[]);
    r.set_terrain_splat(Some(set));
    r.set_terrain(&map);

    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..CameraConfig::default()
    };
    let mut cam = Camera::new(cfg, GW, GH);
    // Close-up on grass/mud/ore near the north-west edge of the central lake.
    cam.set_focus(DVec2::new(
        f64::from(map.width()) * 0.42,
        f64::from(map.height()) * 0.34,
    ));
    cam.set_zoom(0.18);
    r.set_view_proj(cam.view_proj());
    let close = r.render_to_image().expect("close render");
    check_golden("terrain_splat_close_320.png", &close);

    // Whole-map view showing the grass-family weight patches and far fade.
    cam.set_focus(DVec2::new(
        f64::from(map.width()) * 0.5,
        f64::from(map.height()) * 0.5,
    ));
    cam.set_zoom(0.62);
    r.set_view_proj(cam.view_proj());
    let far = r.render_to_image().expect("far render");
    check_golden("terrain_splat_far_320.png", &far);
}
