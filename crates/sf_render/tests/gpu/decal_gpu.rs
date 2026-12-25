//! WP11.11e: the ground decals on the GPU.
//!
//! * Without an atlas, or with an atlas and no decals, the picture is the one of before, bit for bit
//!   (the older goldens do not move).
//! * Decals are drawn in one instanced call after the terrain, are lit like it (a dimmer sun gives a
//!   darker decal), and a unit drawn after them covers them.
//! * Every pipeline agrees with the scene pass on the sample count: a full frame with decals is accepted
//!   at 4 samples, after switching on and off, after a new terrain and after a resize; 4 then 1 gives
//!   the picture of before bit for bit.
//! * A decal in the sun shadow of a block is darkened like the ground round it (sweep fix).
//! * A golden of a scene with an apron, a crater, a scorch mark and a track (`tests/golden/decals_256.png`).
//!
//! Regenerate the golden with `SF_UPDATE_GOLDEN=1 cargo test -p sf_render --test decal_gpu`.

use std::path::PathBuf;

use glam::{Mat4, Vec3};
use sf_data::decal_look::DecalLook;
use sf_data::map::Map;
use sf_render::camera::DVec2;
use sf_render::decal::{DecalAtlas, DecalBook, DecalInstance, sample_lattice};
use sf_render::image::{self, Rgba8, Tolerance, compare};
use sf_render::scene::{Instance, Lighting, MeshKind};
use sf_render::sun_shadow::SunShadow;
use sf_render::{Camera, CameraConfig, FlatGround, GpuOptions, Ground, Renderer, TerrainGround};

const SIZE: u32 = 256;

const TOLERANCE: Tolerance = Tolerance {
    channel: 12,
    max_ratio: 0.02,
};

fn renderer_of(w: u32, h: u32) -> Renderer {
    Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"))
}

fn renderer() -> Renderer {
    renderer_of(SIZE, SIZE)
}

fn render_checked(r: &mut Renderer) -> Rgba8 {
    let scope = r
        .gpu()
        .device
        .push_error_scope(sf_render::wgpu::ErrorFilter::Validation);
    let img = r.render_to_image().expect("render");
    if let Some(e) = pollster::block_on(scope.pop()) {
        panic!("wgpu validation error: {e}");
    }
    img
}

fn test_map() -> Map {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64");
    Map::load(&dir).expect("committed test map loads")
}

fn map_camera(map: &Map, w: u32, h: u32) -> Camera {
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        far_margin: 0.25,
        ..CameraConfig::default()
    };
    let mut c = Camera::new(cfg, w, h);
    c.set_zoom(0.35);
    c.set_focus(DVec2::new(32.0, 32.0));
    c
}

fn look() -> DecalLook {
    DecalLook::embedded()
}

fn atlas() -> DecalAtlas {
    DecalAtlas::placeholder(&look().placeholder)
}

/// A terrain, the camera over its middle, and the decal atlas.
fn scene(r: &mut Renderer, map: &Map) {
    r.set_terrain(map);
    r.set_view_proj(map_camera(map, r.size().0, r.size().1).view_proj());
    r.set_decal_atlas(&atlas()).expect("the atlas is taken");
}

/// The decals of the golden, made by the game's own book: a pad, a crater, a scorch mark, a track.
fn decals(map: &Map) -> Vec<DecalInstance> {
    let ground = TerrainGround::new(map);
    let mut book = DecalBook::new(&look(), &atlas());
    book.begin_aprons();
    book.apron(1, [28.0, 28.0], [7.0, 7.0], &ground);
    book.end_aprons();
    book.add_crater([37.0, 30.0], 5.0, 0.0, &ground);
    book.add_scorch([30.0, 38.0], 4.5, 0.0, &ground);
    book.follow(1, [22.0, 40.0], 0.0, &ground);
    for k in 1..=24 {
        book.follow(
            1,
            [22.0 + k as f32 * 1.1, 40.0 - k as f32 * 0.25],
            0.0,
            &ground,
        );
    }
    book.build(0.0, None).to_vec()
}

fn differing(a: &Rgba8, b: &Rgba8) -> usize {
    a.pixels
        .chunks_exact(4)
        .zip(b.pixels.chunks_exact(4))
        .filter(|(p, q)| p != q)
        .count()
}

fn luma(img: &Rgba8, x: u32, y: u32) -> f32 {
    let p = img.pixel(x, y);
    (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / 3.0
}

#[test]
fn nothing_changes_without_decals() {
    let map = test_map();
    let mut r = renderer();
    r.set_terrain(&map);
    r.set_view_proj(map_camera(&map, SIZE, SIZE).view_proj());
    let before = render_checked(&mut r);
    // Decals handed over without an atlas are not drawn.
    r.set_decals(&decals(&map));
    let no_atlas = render_checked(&mut r);
    assert_eq!(r.draw_stats().decal_draw_calls, 0);
    assert!(before.pixels == no_atlas.pixels);
    // An atlas and no decals: nothing drawn, nothing changed.
    r.set_decal_atlas(&atlas()).unwrap();
    r.set_decals(&[]);
    let empty = render_checked(&mut r);
    assert_eq!(r.draw_stats().decal_draw_calls, 0);
    assert!(
        before.pixels == empty.pixels,
        "an atlas alone changes no pixel"
    );
}

#[test]
fn the_decals_are_one_call_and_change_only_their_part_of_the_picture() {
    let map = test_map();
    let mut r = renderer();
    scene(&mut r, &map);
    let before = render_checked(&mut r);
    let d = decals(&map);
    assert!(d.len() > 20, "{} decals", d.len());
    r.set_decals(&d);
    let after = render_checked(&mut r);
    let s = r.draw_stats();
    assert_eq!((s.decal_draw_calls, s.decal_instances), (1, d.len() as u32));
    assert!(s.total_draw_calls() > s.terrain_draw_calls, "{s:?}");
    let n = differing(&before, &after);
    assert!(n > 400, "the decals are seen: {n} pixels changed");
    // Ground the decals do not cover (north of the crater, in view) is as before.
    for (x, z) in [(38.0, 23.0), (40.0, 24.0), (41.0, 25.0), (39.0, 25.0)] {
        let (px, py) = pixel_of(&map, x, z);
        assert_eq!(
            before.pixel(px, py),
            after.pixel(px, py),
            "map point ({x}, {z})"
        );
    }
    // Back to none: the picture of before.
    r.set_decals(&[]);
    let again = render_checked(&mut r);
    assert!(before.pixels == again.pixels);
    assert_eq!(r.draw_stats().decal_draw_calls, 0);
}

/// The pixel a map point lands on.
fn pixel_of(map: &Map, x: f32, z: f32) -> (u32, u32) {
    pixel_of_at(map, x, z, 0.0)
}

/// The pixel the point `up` metres over the ground at `(x, z)` lands on.
fn pixel_of_at(map: &Map, x: f32, z: f32, up: f32) -> (u32, u32) {
    let c = map_camera(map, SIZE, SIZE).view_proj()
        * Vec3::new(x, map.height_at(x, z) + up, z).extend(1.0);
    let n = c.truncate() / c.w;
    (
        ((n.x * 0.5 + 0.5) * SIZE as f32) as u32,
        ((0.5 - n.y * 0.5) * SIZE as f32) as u32,
    )
}

#[test]
fn a_scorch_mark_is_darker_than_the_ground_and_lit_like_it() {
    let map = test_map();
    let ground = TerrainGround::new(&map);
    let mut book = DecalBook::new(&look(), &atlas());
    book.add_scorch([32.0, 32.0], 7.0, 0.0, &ground);
    let d = book.build(0.0, None).to_vec();
    let mut r = renderer();
    scene(&mut r, &map);
    let (px, py) = pixel_of(&map, 32.0, 32.0);
    let bare = render_checked(&mut r);
    r.set_decals(&d);
    let marked = render_checked(&mut r);
    let (g, m) = (luma(&bare, px, py), luma(&marked, px, py));
    assert!(m < g * 0.7, "the mark darkens the ground: {g:.1} -> {m:.1}");
    // The decal is lit with the terrain's light: a sun at a quarter of the strength darkens both, and
    // the mark's pixel keeps its relation to the ground within a little.
    let day = Lighting::default();
    let dim = Lighting {
        color: day.color * 0.25,
        ambient: day.ambient * 0.25,
        ambient_ground: day.ambient_ground * 0.25,
        ..day
    };
    r.set_lighting(dim);
    r.set_decals(&[]);
    let bare_dim = render_checked(&mut r);
    r.set_decals(&d);
    let marked_dim = render_checked(&mut r);
    let (gd, md) = (luma(&bare_dim, px, py), luma(&marked_dim, px, py));
    assert!(
        gd < g * 0.6 && md < m * 0.6,
        "both are darker: ground {g:.1}->{gd:.1}, mark {m:.1}->{md:.1}"
    );
    let (k_day, k_dim) = (m / g, md / gd);
    assert!(
        (k_day - k_dim).abs() < 0.12,
        "the mark follows the ground's light: ratio {k_day:.2} in day, {k_dim:.2} dim"
    );
}

#[test]
fn a_unit_in_front_covers_the_decal() {
    let map = test_map();
    let ground = TerrainGround::new(&map);
    let mut book = DecalBook::new(&look(), &atlas());
    book.add_scorch([32.0, 32.0], 7.0, 0.0, &ground);
    let d = book.build(0.0, None).to_vec();
    let mut r = renderer();
    scene(&mut r, &map);
    r.set_decals(&d);
    let (px, py) = pixel_of_at(&map, 32.0, 32.0, 2.0);
    let open = render_checked(&mut r);
    let cube = Instance {
        model: (Mat4::from_translation(Vec3::new(32.0, map.height_at(32.0, 32.0) + 1.0, 32.0))
            * Mat4::from_scale(Vec3::splat(2.0)))
        .to_cols_array_2d(),
        color: [0.9, 0.9, 0.2, 1.0],
    };
    r.set_instances(MeshKind::Cube, &[cube]);
    let covered = render_checked(&mut r);
    let (a, b) = (open.pixel(px, py), covered.pixel(px, py));
    assert_ne!(a, b);
    let (lo, lc) = (luma(&open, px, py), luma(&covered, px, py));
    assert!(
        lc > lo + 40.0 && b[0] > b[2] + 30,
        "the yellow cube is on top of the dark mark: {a:?} -> {b:?}"
    );
}

#[test]
fn the_order_of_setting_up_does_not_matter() {
    let map = test_map();
    let d = decals(&map);
    // Atlas first, terrain after. (One renderer at a time: a second device waits for the first.)
    let first = {
        let mut a = renderer();
        a.set_decal_atlas(&atlas()).unwrap();
        a.set_terrain(&map);
        a.set_view_proj(map_camera(&map, SIZE, SIZE).view_proj());
        a.set_decals(&d);
        let img = render_checked(&mut a);
        assert_eq!(a.draw_stats().decal_draw_calls, 1);
        img
    };
    // Terrain first, atlas after.
    let mut b = renderer();
    scene(&mut b, &map);
    b.set_decals(&d);
    let second = render_checked(&mut b);
    assert!(first.pixels == second.pixels);
}

#[test]
fn decals_are_accepted_at_four_samples_and_four_then_one_is_the_old_picture() {
    let map = test_map();
    let d = decals(&map);
    let mut r = renderer();
    scene(&mut r, &map);
    r.set_decals(&d);
    let one = render_checked(&mut r);
    assert_eq!(r.draw_stats().decal_draw_calls, 1);

    // Switching on makes the decal pipeline again for the count (wgpu refuses a draw whose pipeline and
    // attachments differ).
    r.set_msaa(4);
    let s = r.scene_sample_counts();
    assert_eq!((s.requested, s.depth, s.colour, s.hdr), (4, 4, 4, 1));
    let four = render_checked(&mut r);
    assert_eq!(r.draw_stats().decal_draw_calls, 1, "drawn at 4 samples");
    let diff = compare(&one, &four, 40).unwrap();
    assert!(
        diff.ratio() < 0.10,
        "same picture, softer edges: {} of {}",
        diff.differing,
        diff.total
    );
    assert!(one.pixels != four.pixels);

    // A terrain made while on, and the atlas given again, use the count too.
    r.set_terrain(&map);
    r.set_decal_atlas(&atlas()).unwrap();
    r.set_view_proj(map_camera(&map, SIZE, SIZE).view_proj());
    r.set_decals(&d);
    render_checked(&mut r);
    assert_eq!(r.draw_stats().decal_draw_calls, 1);

    // A resize.
    r.resize(200, 120);
    r.set_view_proj(map_camera(&map, 200, 120).view_proj());
    let img = render_checked(&mut r);
    assert_eq!((img.width, img.height), (200, 120));
    assert_eq!(r.draw_stats().decal_draw_calls, 1);

    // Off again: the picture of 1x, bit for bit.
    r.resize(SIZE, SIZE);
    r.set_view_proj(map_camera(&map, SIZE, SIZE).view_proj());
    r.set_msaa(1);
    let back = render_checked(&mut r);
    assert!(one.pixels == back.pixels);
}

#[test]
fn the_scene_with_decals_matches_the_golden() {
    let map = test_map();
    let mut r = renderer();
    scene(&mut r, &map);
    r.set_decals(&decals(&map));
    let actual = render_checked(&mut r);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/decals_256.png");
    if std::env::var_os("SF_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        image::write_png(&path, &actual).expect("write golden");
        return;
    }
    let golden = image::read_png(&path).expect("golden (SF_UPDATE_GOLDEN=1 makes it)");
    let diff = compare(&actual, &golden, TOLERANCE.channel).expect("same size");
    println!(
        "golden diff: {} of {} pixels, max channel {}",
        diff.differing, diff.total, diff.max_channel
    );
    assert!(diff.within(TOLERANCE));
}

/// A decal is a receiver of the sun shadow (`decal.wgsl`, `sun_visibility`, WP11.11c): a scorch mark in
/// the shadow of a block is darkened like the ground under it, so the mark keeps its relation to the
/// ground. Sweep fix of WP11.11e.
#[test]
fn a_decal_in_the_sun_shadow_is_darkened_like_the_ground() {
    let map = test_map();
    let ground = TerrainGround::new(&map);
    let mut book = DecalBook::new(&look(), &atlas());
    book.add_scorch([32.0, 32.0], 7.0, 0.0, &ground);
    let d = book.build(0.0, None).to_vec();
    let mut r = renderer();
    scene(&mut r, &map);
    // The sun travels (0.5, -0.8, 0.4): a point 8 m up throws its shadow (5, 0, 4) further on, so a
    // 20 m block at (27, 28) shadows the mark at (32, 32).
    let block = Instance {
        model: (Mat4::from_translation(Vec3::new(27.0, map.height_at(27.0, 28.0) - 2.0, 28.0))
            * Mat4::from_scale(Vec3::new(2.5, 22.0, 2.5)))
        .to_cols_array_2d(),
        color: [0.5, 0.5, 0.5, 1.0],
    };
    r.set_instances(MeshKind::Cube, &[block]);
    let (px, py) = pixel_of(&map, 32.0, 32.0);
    let shot = |r: &mut Renderer, marks: &[DecalInstance], sun: Option<SunShadow>| {
        r.set_decals(marks);
        r.set_sun_shadow(sun);
        luma(&render_checked(r), px, py)
    };
    let (g, m) = (shot(&mut r, &[], None), shot(&mut r, &d, None));
    let (gs, ms) = (
        shot(&mut r, &[], Some(day())),
        shot(&mut r, &d, Some(day())),
    );
    println!("ground {g:.1} -> {gs:.1} in shadow, mark {m:.1} -> {ms:.1}");
    assert!(gs < g * 0.8, "the block shadows the ground there");
    assert!(m < g * 0.7, "the mark is darker than the ground");
    // Measured 0.57 in sun and 0.55 in shadow; a decal that ignores the shadow gives 0.63.
    let (k_sun, k_shadow) = (m / g, ms / gs);
    assert!(
        (k_sun - k_shadow).abs() < 0.04,
        "the mark follows the ground into the shadow: ratio {k_sun:.2} in sun, {k_shadow:.2} in shadow"
    );
}

/// The `day` shadow of the shipped light look.
fn day() -> SunShadow {
    let look = sf_data::light_look::LightLook::embedded();
    SunShadow::from_params(&look.preset("day").unwrap().shadow, &look.shadow_map)
}

/// One relief crater (WP11.20c) and the picture's atlas of it.
fn relief_crater(at: [f32; 2], map: &Map) -> (DecalAtlas, Vec<DecalInstance>) {
    relief_crater_of(&look(), at, map)
}

fn relief_crater_of(look: &DecalLook, at: [f32; 2], map: &Map) -> (DecalAtlas, Vec<DecalInstance>) {
    relief_crater_on(look, at, &TerrainGround::new(map))
}

fn relief_crater_on(
    look: &DecalLook,
    at: [f32; 2],
    ground: &dyn Ground,
) -> (DecalAtlas, Vec<DecalInstance>) {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let (atlas, why) = DecalAtlas::load(look, &assets);
    assert_eq!(why, None);
    let mut book = DecalBook::new(look, &atlas);
    book.add_crater(at, 9.0, 0.0, ground);
    let d = book.build(0.0, None).to_vec();
    (atlas, d)
}

#[test]
fn a_relief_crater_is_lit_from_the_side_of_the_sun_and_dark_in_its_bowl() {
    let map = test_map();
    let (atlas, d) = relief_crater([32.0, 32.0], &map);
    let mut r = renderer();
    scene(&mut r, &map);
    r.set_decal_atlas(&atlas).unwrap();
    // The mean light over a patch of the ground, metres.
    let patch = |img: &Rgba8, x0: f32, x1: f32| {
        let mut v = Vec::new();
        for i in 0..12 {
            for j in 0..12 {
                let x = x0 + (x1 - x0) * i as f32 / 11.0;
                let (px, py) = pixel_of(&map, x, 31.3 + 1.4 * j as f32 / 11.0);
                v.push(luma(img, px, py));
            }
        }
        v.iter().sum::<f32>() / v.len() as f32
    };
    let mut from = |x: f32| {
        r.set_lighting(Lighting {
            direction: Vec3::new(x, -0.45, 0.0).normalize(),
            ..Lighting::default()
        });
        r.set_decals(&[]);
        let bare = render_checked(&mut r);
        r.set_decals(&d);
        let img = render_checked(&mut r);
        [
            patch(&img, 30.2, 31.4),
            patch(&img, 32.6, 33.8),
            patch(&img, 30.2, 33.8),
            patch(&bare, 30.2, 33.8),
        ]
    };
    // Light that travels east falls on the east wall of the bowl; the west wall lies in its own shade.
    let east = from(1.0);
    let west = from(-1.0);
    println!("{east:?} {west:?}");
    assert!(east[1] > east[0] * 1.15, "{east:?}");
    assert!(west[0] > west[1] * 1.15, "{west:?}");
    for m in [east, west] {
        assert!(
            m[2] < m[3] * 0.9,
            "the bowl is darker than the ground: {m:?}"
        );
    }
}

#[test]
fn no_relief_crater_on_water_or_on_a_bridge() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let map = Map::load(&assets.join("maps/m2")).unwrap();
    let mut r = renderer();
    let set = sf_render::terrain_splat::SplatSet::load(
        &assets,
        sf_render::terrain_splat::SPLAT_MANIFEST_PATH,
    );
    r.set_terrain_splat(Some(set.unwrap()));
    r.set_terrain(&map);
    let types = sf_data::terrain::TerrainTypes::embedded();
    let t = map.terrain().unwrap();
    for (kind, dug) in [("water", false), ("bridge", false), ("grass", true)] {
        let id = types.id_of(kind).unwrap();
        // A cell with its own kind all round it, the last of them.
        let w = t.width() as usize;
        let i = (0..t.ids().len())
            .rev()
            .find(|i| {
                let (x, z) = (i % w, i / w);
                x > 8
                    && z > 8
                    && x < w - 8
                    && z + 8 < t.height() as usize
                    && [i - w - 1, i - w + 1, *i, i + w - 1, i + w + 1]
                        .iter()
                        .all(|j| t.ids()[*j] == id)
            })
            .unwrap_or_else(|| panic!("no {kind}"));
        let at = [(i % w) as f32 * 4.0 + 2.0, (i / w) as f32 * 4.0 + 2.0];
        // On a ground that knows no water, for the book would leave it out: here the shader has to.
        let (atlas, d) = relief_crater_on(&look(), at, &FlatGround::default());
        assert_eq!(d.len(), 1);
        r.set_decal_atlas(&atlas).unwrap();
        let mut c = map_camera(&map, SIZE, SIZE);
        c.set_zoom(0.1);
        c.set_focus(DVec2::new(f64::from(at[0]), f64::from(at[1])));
        r.set_view_proj(c.view_proj());
        r.set_decals(&[]);
        let bare = render_checked(&mut r);
        r.set_decals(&d);
        let n = differing(&bare, &render_checked(&mut r));
        assert_eq!(n > 200, dug, "{kind}: {n} pixels");
        assert!(dug || n == 0, "{kind}: {n} pixels");
    }
}

#[test]
fn soil_is_greyer_under_a_red_sun_and_the_same_under_a_white_one() {
    let map = test_map();
    let mut r = renderer();
    scene(&mut r, &map);
    // The mean of red over blue in the picture of the crater, with the greying and without.
    let mut redness = |grey: f32, sun: Vec3| {
        let mut l = look();
        l.relief.warm_grey = grey;
        let (atlas, d) = relief_crater_of(&l, [32.0, 32.0], &map);
        r.set_decal_atlas(&atlas).unwrap();
        r.set_lighting(Lighting {
            color: sun,
            ..Lighting::default()
        });
        r.set_decals(&d);
        let img = render_checked(&mut r);
        let mut sum = [0.0f32; 2];
        for i in 0..40 {
            let turn = i as f32 / 40.0 * std::f32::consts::TAU;
            let (x, z) = (32.0 + 2.8 * turn.cos(), 32.0 + 2.8 * turn.sin());
            let (px, py) = pixel_of(&map, x, z);
            let p = img.pixel(px, py);
            sum = [sum[0] + f32::from(p[0]), sum[1] + f32::from(p[2])];
        }
        sum[0] / sum[1]
    };
    let red = Vec3::new(1.2, 0.8, 0.5);
    let white = Vec3::new(1.0, 0.95, 0.87);
    let (plain, grey) = (redness(0.0, red), redness(1.0, red));
    println!("red over blue: {plain:.2}, greyed {grey:.2}");
    assert!(grey < plain * 0.9, "{plain} {grey}");
    assert_eq!(redness(0.0, white), redness(1.0, white));
}

#[test]
fn a_crater_ends_at_its_fringe() {
    let map = test_map();
    let mut r = renderer();
    scene(&mut r, &map);
    r.set_decals(&[]);
    let bare = render_checked(&mut r);
    let (atlas, d) = relief_crater([32.0, 32.0], &map);
    r.set_decal_atlas(&atlas).unwrap();
    r.set_decals(&d);
    let img = render_checked(&mut r);
    let half = d[0].shape[0];
    // How many of 64 places on a ring of `far` half sides are changed.
    let changed = |far: f32| {
        (0..64)
            .filter(|i| {
                let turn = *i as f32 / 64.0 * std::f32::consts::TAU;
                let (x, z) = (
                    32.0 + far * half * turn.cos(),
                    32.0 + far * half * turn.sin(),
                );
                let (px, py) = pixel_of(&map, x, z);
                bare.pixel(px, py) != img.pixel(px, py)
            })
            .count()
    };
    println!("{} {} {}", changed(0.45), changed(0.85), changed(1.12));
    assert!(changed(0.45) >= 55, "nearly whole at the rim");
    assert!(changed(0.85) < 40, "only lumps are left further out");
    assert_eq!(changed(1.12), 0, "nothing past the end");
}

#[test]
fn the_fringe_and_the_dark_of_the_bowl_are_the_ones_of_the_file() {
    let map = test_map();
    let mut r = renderer();
    scene(&mut r, &map);
    r.set_decals(&[]);
    let bare = render_checked(&mut r);
    let mut picture = |change: &dyn Fn(&mut DecalLook)| {
        let mut l = look();
        change(&mut l);
        let (atlas, d) = relief_crater_of(&l, [32.0, 32.0], &map);
        r.set_decal_atlas(&atlas).unwrap();
        r.set_decals(&d);
        (render_checked(&mut r), d[0].shape[0])
    };
    let (shipped, half) = picture(&|_| ());
    let (thick, _) = picture(&|l| l.relief.fringe.0 = 1.95);
    let (light, _) = picture(&|l| l.relief.bowl = 1.0);
    // How far a ring at three quarters of the way out differs from the bare ground.
    let earth = |img: &Rgba8| {
        (0..64)
            .map(|i| {
                let turn = i as f32 / 64.0 * std::f32::consts::TAU;
                let (x, z) = (
                    32.0 + 0.75 * half * turn.cos(),
                    32.0 + 0.75 * half * turn.sin(),
                );
                let (px, py) = pixel_of(&map, x, z);
                let (a, b) = (bare.pixel(px, py), img.pixel(px, py));
                (0..3).map(|c| u32::from(a[c].abs_diff(b[c]))).sum::<u32>()
            })
            .sum::<u32>()
    };
    println!(
        "thrown earth: {} against {}",
        earth(&shipped),
        earth(&thick)
    );
    assert!(earth(&shipped) * 10 < earth(&thick) * 7, "it does not thin");
    let (px, py) = pixel_of(&map, 32.0, 32.0);
    let (dark, plain) = (shipped.pixel(px, py), light.pixel(px, py));
    println!("bowl: {dark:?} against {plain:?}");
    assert!(u32::from(dark[0]) * 10 < u32::from(plain[0]) * 9);
}

/// 64 x 64 m rising `rise` metres for every metre along x, its cells of the type `kind` says.
fn made_map(rise: f32, kind: &dyn Fn(u32, u32) -> &'static str) -> Map {
    let types = sf_data::terrain::TerrainTypes::embedded();
    let ids = (0..256).map(|i| types.id_of(kind(i % 16, i / 16)).unwrap());
    let layer = sf_data::terrain::TerrainLayer::new(16, 16, ids.collect()).unwrap();
    let heights = (0..65 * 65).map(|i| (i % 65) as u16 * 1023).collect();
    let scale = rise * 65535.0 / 1023.0;
    Map::from_parts(64, 64, scale, vec!["grass".into()], heights, vec![0; 4096])
        .unwrap()
        .with_terrain(layer, &types)
        .unwrap()
}

/// A renderer with the ground tiles of the game.
fn renderer_with_tiles() -> Renderer {
    use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut r = renderer();
    r.set_terrain_splat(Some(SplatSet::load(&assets, SPLAT_MANIFEST_PATH).unwrap()));
    r
}

/// Close over the middle of a [`made_map`].
fn close_camera(map: &Map) -> Camera {
    let mut c = map_camera(map, SIZE, SIZE);
    c.set_ground(std::sync::Arc::new(TerrainGround::new(map)));
    c.set_zoom(0.1);
    c.set_focus(DVec2::new(32.0, 32.0));
    c
}

/// The pixel of a point on the ground, if it is in the picture.
fn seen_at(c: &Camera, map: &Map, x: f32, z: f32) -> Option<(u32, u32)> {
    let p = c.view_proj() * Vec3::new(x, map.height_at(x, z), z).extend(1.0);
    let (x, y) = (p.x / p.w * 0.5 + 0.5, 0.5 - p.y / p.w * 0.5);
    let inside = (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y);
    inside.then_some(((x * SIZE as f32) as u32, (y * SIZE as f32) as u32))
}

/// WP11.20c: a crater on the bank stops before the water and before a bridge, on whichever side they lie, and a shell in the
/// water or on the bridge leaves nothing on the bank.
#[test]
fn a_crater_beside_water_or_a_bridge_stays_on_the_land() {
    let mut r = renderer_with_tiles();
    // The edge runs through the middle of the map; `out` points from the land over it.
    for out in [[1.0f32, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
        // The middle of a cell along the edge, `m` metres past it.
        let place = |m: f32, side: f32| {
            [0, 1].map(|k| 32.0 + out[k] * m + if out[k] == 0.0 { 2.0 + side } else { 0.0 })
        };
        let over = |x: u32, z: u32| {
            let at = [x, z].map(|v| v as f32 * 4.0 + 2.0 - 32.0);
            at[0] * out[0] + at[1] * out[1] > 0.0
        };
        // What a crater 1.2 m from the edge changes on the other side of it, and in the whole picture; the same for a shell
        // 1.2 m past the edge.
        let mut run = |kind: &'static str| {
            let map = made_map(0.0, &|x, z| if over(x, z) { kind } else { "grass" });
            let c = close_camera(&map);
            r.set_terrain(&map);
            r.set_view_proj(c.view_proj());
            r.set_decals(&[]);
            let bare = render_checked(&mut r);
            [-1.2, 1.2].map(|m| {
                let (atlas, d) = relief_crater_on(&look(), place(m, 0.0), &FlatGround::default());
                r.set_decal_atlas(&atlas).unwrap();
                r.set_decals(&d);
                let img = render_checked(&mut r);
                let past = (0..20 * 41)
                    .filter_map(|i| {
                        let at = place(0.1 + 0.25 * (i / 41) as f32, 0.25 * (i % 41) as f32 - 5.0);
                        seen_at(&c, &map, at[0], at[1])
                    })
                    .filter(|&(x, y)| bare.pixel(x, y) != img.pixel(x, y))
                    .count();
                (past, differing(&bare, &img))
            })
        };
        let grass = run("grass");
        println!("{out:?} grass {grass:?}");
        assert!(grass[0].0 > 30, "it would reach over the edge: {grass:?}");
        for kind in ["water", "bridge"] {
            let [land, wet] = run(kind);
            println!("{out:?} {kind} {land:?} {wet:?}");
            assert_eq!(land.0, 0, "{kind} {out:?}: the crater reaches onto it");
            assert!(land.1 > 200, "{kind} {out:?}: no crater on the land");
            assert_eq!(wet.1, 0, "{kind} {out:?}: a shell in it leaves a mark");
        }
    }
}

/// WP11.20c: the earth of a crater is that of the ground it is dug in: with a marker colour for each, every ground shows its own.
#[test]
fn the_earth_of_a_crater_is_that_of_its_own_ground() {
    let mut l = look();
    l.crater.opacity = 1.0;
    // The bare earth between the grass keeps its own colour: black here.
    l.relief.own = 0.0;
    l.relief.soil = (0, 0, 230);
    l.relief.road = (0, 230, 0);
    l.relief.rock = (230, 0, 0);
    l.relief.ore = (230, 0, 230);
    let mut r = renderer_with_tiles();
    for (kind, want) in [
        ("grass", [false, false, true]),
        ("road", [false, true, false]),
        ("rock", [true, false, false]),
        ("ore", [true, false, true]),
    ] {
        let map = made_map(0.0, &|_, _| kind);
        let c = close_camera(&map);
        r.set_terrain(&map);
        r.set_view_proj(c.view_proj());
        let (atlas, d) = relief_crater_of(&l, [32.0, 32.0], &map);
        r.set_decal_atlas(&atlas).unwrap();
        r.set_decals(&d);
        let img = render_checked(&mut r);
        // The mean over the bowl, where the crater covers the ground wholly.
        let mut sum = [0u32; 3];
        for i in 0..81 {
            let at = [i % 9, i / 9].map(|v| 32.0 + (v as f32 - 4.0) * 0.25);
            let (x, y) = seen_at(&c, &map, at[0], at[1]).unwrap();
            let p = img.pixel(x, y);
            (0..3).for_each(|k| sum[k] += u32::from(p[k]));
        }
        println!("{kind}: {:?}", sum.map(|s| s / 81));
        let least = (0..3).filter(|k| want[*k]).map(|k| sum[k]).min().unwrap();
        let most = (0..3).filter(|k| !want[*k]).map(|k| sum[k]).max().unwrap();
        assert!(least > 81 * 10 && least > 3 * most, "{kind}: {sum:?}");
    }
}

/// WP11.20c: on a slope the eight-sided quad of a crater lies in the slope, and is lit as the slope.
#[test]
fn a_crater_on_a_slope_lies_in_it_and_is_lit_as_it() {
    const RISE: f32 = 0.75;
    let mut l = look();
    (l.lift, l.lift_per_m, l.crater.opacity) = (0.03, 0.0, 1.0);
    // One colour all over, whole as far as the picture goes.
    l.relief.fringe.0 = 1.95;
    (l.relief.bowl, l.relief.rim, l.relief.normal) = (1.0, 1.0, 0.0);
    (l.relief.shadow, l.relief.occlusion) = (0.0, 0.0);
    let mut r = renderer();
    let mut run = |rise: f32, sun: f32| {
        let map = made_map(rise, &|_, _| "grass");
        let ground = TerrainGround::new(&map);
        let c = close_camera(&map);
        r.set_terrain(&map);
        r.set_view_proj(c.view_proj());
        let (atlas, mut d) = relief_crater_of(&l, [32.0, 32.0], &map);
        r.set_decal_atlas(&atlas).unwrap();
        // Turned so that two of its corners point straight up and down the slope.
        let (half, angle) = (d[0].shape[0], -std::f32::consts::FRAC_PI_4);
        let (_, rel) = sample_lattice(&ground, [32.0, 32.0], [half; 2], angle);
        d[0].shape[2] = angle;
        d[0].ground = [
            [rel[0], rel[1], rel[2], rel[3]],
            [rel[4], rel[5], rel[6], rel[7]],
            [rel[8], 0.0, 0.0, 0.0],
        ];
        // How much of the corner down the slope is drawn, not sunk into the ground.
        r.set_lighting(Lighting::default());
        r.set_decals(&[]);
        let bare = render_checked(&mut r);
        r.set_decals(&d);
        let img = render_checked(&mut r);
        let mut drawn = 0;
        for i in 0..45 {
            let far = half * (0.4 + 0.05 * (i / 9) as f32);
            let turn = std::f32::consts::PI + ((i % 9) as f32 - 4.0) * 0.1;
            let at = [32.0 + far * turn.cos(), 32.0 + far * turn.sin()];
            let (x, y) = seen_at(&c, &map, at[0], at[1]).unwrap();
            drawn += u32::from(bare.pixel(x, y) != img.pixel(x, y));
        }
        // Its light, with nothing but a sun `sun` radians from straight up, towards +x.
        r.set_lighting(Lighting {
            direction: Vec3::new(-sun.sin(), -sun.cos(), 0.0),
            color: Vec3::splat(6.0),
            ambient: Vec3::ZERO,
            ambient_ground: Vec3::ZERO,
            ..Lighting::default()
        });
        let img = render_checked(&mut r);
        let mut light = 0.0;
        for i in 0..81 {
            let at = [i % 9, i / 9].map(|v| 32.0 + (v as f32 - 4.0) * 0.25);
            let (x, y) = seen_at(&c, &map, at[0], at[1]).unwrap();
            light += f32::from(img.pixel(x, y)[0]) / 81.0;
        }
        (drawn, light)
    };
    // The slope leans away from +x: a sun 70 degrees from its normal gives it the light flat ground has from 70 degrees.
    let off = 70f32.to_radians();
    let flat = run(0.0, off);
    let slope = run(RISE, off - RISE.atan());
    println!("drawn and light: flat {flat:?}, on the slope {slope:?}");
    assert!(flat.0 >= 36, "{flat:?}");
    assert!(slope.0 + 4 >= flat.0, "sunk: {slope:?} against {flat:?}");
    // A slope taken 8 % too steep gives about 7 less.
    assert!((60.0..250.0).contains(&flat.1), "{flat:?}");
    assert!((slope.1 - flat.1).abs() < 2.0, "{slope:?} against {flat:?}");
}
