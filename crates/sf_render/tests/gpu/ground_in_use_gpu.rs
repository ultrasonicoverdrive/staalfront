//! The ground in use (WP11.18c2) in the picture: puddles lie only on trodden ground and in few places, and the apron of a
//! structure has no straight edge.
//!
//! Same adapter rules as `terrain_types_screenshot.rs`.

use std::path::PathBuf;

use glam::Vec3;
use glam::camera::rh;
use sf_data::decal_look::DecalLook;
use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_data::terrain_weights::WeightMask;
use sf_render::decal::{DecalAtlas, DecalBook};
use sf_render::image::Rgba8;
use sf_render::terrain_look::{SplatLook, TerrainLooks};
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
use sf_render::{FlatGround, GpuOptions, Renderer};

/// Pixels a side; the pictures of the puddles show 128 m, those of the apron 32 m.
const SIDE: u32 = 512;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// 128 m of ground, a type for every cell.
fn map_of(id: impl Fn(u32, u32) -> u8) -> Map {
    Map::from_parts(
        128,
        128,
        64.0,
        vec!["grass".into()],
        vec![0; 129 * 129],
        vec![0; 128 * 128],
    )
    .unwrap()
    .with_terrain(
        TerrainLayer::new(32, 32, (0..32 * 32).map(|i| id(i % 32, i / 32)).collect()).unwrap(),
        &TerrainTypes::embedded(),
    )
    .unwrap()
}

/// 128 m of green grass without fields, drawn with `look`.
fn renderer(look: SplatLook) -> Renderer {
    renderer_on(&map_of(|_, _| 0), look)
}

fn renderer_on(map: &Map, look: SplatLook) -> Renderer {
    renderer_with(map, look, None)
}

fn renderer_with(map: &Map, look: SplatLook, looks: Option<TerrainLooks>) -> Renderer {
    let gpu = std::env::var("SF_TEST_GPU").as_deref() == Ok("hardware");
    let mut r = if gpu {
        Renderer::headless(SIDE, SIDE, &GpuOptions::test_hardware())
    } else {
        Renderer::headless(SIDE, SIDE, &GpuOptions::software()).or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(SIDE, SIDE, &GpuOptions::test_hardware())
        })
    }
    .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_terrain_looks(looks);
    r.set_terrain_splat_look(Some(look));
    r.set_terrain_splat_weights(Some(WeightMask::from_raw(128, 128, vec![0; 128 * 128 * 4])));
    r.set_terrain_splat(Some(
        SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).expect("the splat tiles"),
    ));
    r.set_terrain(map);
    r
}

fn look(change: impl Fn(&mut SplatLook)) -> SplatLook {
    let mut look = TerrainLooks::embedded().splat().unwrap().clone();
    look.repeat.vary_amount = 0.0;
    change(&mut look);
    look
}

/// From straight above round (64, 64), `half` metres each way.
fn from_above(r: &mut Renderer, half: f32) -> Rgba8 {
    let view = rh::view::look_at_mat4(
        Vec3::new(64.0, 50.0, 64.0),
        Vec3::new(64.0, 0.0, 64.0),
        Vec3::NEG_Z,
    );
    let proj = rh::proj::directx::orthographic(-half, half, -half, half, 1.0, 100.0);
    r.set_view_proj(proj * view);
    r.render_to_image().expect("render")
}

fn luma(p: [u8; 4]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

/// Where `a` is darker than `b` by a tenth.
fn darker(a: &Rgba8, b: &Rgba8) -> Vec<bool> {
    (0..SIDE * SIDE)
        .map(|i| luma(a.pixel(i % SIDE, i / SIDE)) < 0.9 * luma(b.pixel(i % SIDE, i / SIDE)))
        .collect()
}

/// The share of all pixels and the largest share of a window of 16 m, at 4 pixels a metre and tried every 4 m.
fn shares(wet: &[bool]) -> (f32, f32) {
    let mut worst = 0.0f32;
    for y0 in (0..=SIDE - 64).step_by(16) {
        for x0 in (0..=SIDE - 64).step_by(16) {
            let n = (0..64 * 64)
                .filter(|i| wet[((y0 + i / 64) * SIDE + x0 + i % 64) as usize])
                .count();
            worst = worst.max(n as f32 / 4096.0);
        }
    }
    let all = wet.iter().filter(|w| **w).count() as f32 / wet.len() as f32;
    (all, worst)
}

/// The roads the wet places and the junctions are judged by, in cells of 4 m.
type Roads = [(&'static str, fn(u32, u32) -> bool); 5];
const ROADS: Roads = [
    ("cross", |x, z| two(x) || two(z)),
    ("tee", |x, z| two(z) || two(x) && z > 15),
    ("bend", |x, z| three(z) && x < 18 || three(x) && z > 14),
    ("yard", |x, z| {
        (11..20).contains(&x) && (13..18).contains(&z) || two(z) && x < 12
    }),
    ("wide", |x, z| (13..18).contains(&z) || two(x) && z > 17),
];

fn two(v: u32) -> bool {
    (15..17).contains(&v)
}

fn three(v: u32) -> bool {
    (15..18).contains(&v)
}

/// On roads of 8, 12 and 20 m, their junctions and a yard, standing water takes at most 4 % of any window of 16 m, and there
/// is some. The damp ruts are no water.
#[test]
fn standing_water_on_roads_stays_few() {
    let mut most = 0.0f32;
    for (name, on) in ROADS {
        let picture = |dry: bool| {
            let ron = include_str!("../../../../assets/config/terrain_look.ron");
            let wet = "wet_tint: (0.58, 0.57, 0.58)";
            assert!(ron.contains(wet));
            let to = if dry {
                "wet_tint: (1.0, 1.0, 1.0)"
            } else {
                wet
            };
            let looks = TerrainLooks::from_ron(&ron.replace(wet, to)).unwrap();
            let map = map_of(|x, z| u8::from(on(x, z)));
            from_above(&mut renderer_with(&map, look(|_| ()), Some(looks)), 64.0)
        };
        let (all, worst) = shares(&darker(&picture(false), &picture(true)));
        println!(
            "{name}: water on {:.2} % of all, at most {:.2} % of 16 m",
            all * 100.0,
            worst * 100.0
        );
        assert!(worst <= 0.04, "{name}: {worst}");
        most = most.max(all);
    }
    assert!(most >= 0.001, "no water on any road: {most}");
}

/// On ground worn as far as use can wear it there are puddles, and in no window of 16 m do they take more than 4 %. The rim
/// is damp, not water, so it is left out here. On ground that is not worn there are none.
#[test]
fn the_wet_places_stay_few() {
    let cap = DecalLook::embedded().wear.cap;
    let picture = |share: f32, wear: f32| {
        let mut r = renderer(look(|l| {
            l.puddles.share = share;
            l.puddles.rim = 0.0;
        }));
        r.fill_terrain_wear((wear * 255.0).round() as u8);
        from_above(&mut r, 64.0)
    };
    let share = TerrainLooks::embedded().splat().unwrap().puddles.share;
    let wet = darker(&picture(share, cap), &picture(0.0, cap));
    let (all, worst) = shares(&wet);
    println!(
        "puddles: {:.2} % of all, at most {:.2} % of 16 m",
        all * 100.0,
        worst * 100.0
    );
    assert!(all >= 0.004, "no puddles: {all}");
    assert!(worst <= 0.04, "{worst}");
    assert!(
        picture(share, 0.0) == picture(0.0, 0.0),
        "water on ground nobody trod"
    );
}

/// The edge of an apron is no line: over every stretch of 2 m of its sides it moves, and its corners are gone.
#[test]
fn an_apron_has_no_straight_edge() {
    let shipped = DecalLook::embedded();
    let mut r = renderer(look(|_| ()));
    let (atlas, why) = DecalAtlas::load(&shipped, &assets());
    assert!(why.is_none(), "{why:?}");
    r.set_decal_atlas(&atlas).unwrap();
    let bare = from_above(&mut r, 16.0);
    let mut spread_of = |fray_m: f32| {
        let mut l = shipped.clone();
        l.apron.fray_m = fray_m;
        let mut book = DecalBook::new(&l, &atlas);
        book.begin_aprons();
        book.apron(1, [64.0, 64.0], [8.0, 8.0], &FlatGround::default());
        book.end_aprons();
        r.set_decals(book.build(0.0, None));
        let img = from_above(&mut r, 16.0);
        if let Ok(dir) = std::env::var("SF_PICTURES") {
            let to = PathBuf::from(dir).join(format!("apron_{fray_m}.png"));
            sf_render::image::write_png(&to, &img).unwrap();
        }
        let touched = |x: u32, y: u32| (luma(img.pixel(x, y)) - luma(bare.pixel(x, y))).abs() > 4.0;
        // 16 pixels a metre; the left side, clear of the corners, row by row.
        let edge: Vec<f32> = (SIDE / 2 - 80..SIDE / 2 + 80)
            .map(|y| (0..SIDE / 2).find(|&x| touched(x, y)).unwrap_or(SIDE / 2) as f32 / 16.0)
            .collect();
        let least = edge
            .chunks_exact(32)
            .map(|v| {
                let m = v.iter().sum::<f32>() / 32.0;
                (v.iter().map(|e| (e - m).powi(2)).sum::<f32>() / 32.0).sqrt()
            })
            .fold(f32::MAX, f32::min);
        (least, touched(SIDE / 2 - 124, SIDE / 2 - 124))
    };
    let (straight, _) = spread_of(0.0);
    let (frayed, corner) = spread_of(shipped.apron.fray_m);
    println!("least spread of the edge over 2 m: {frayed:.3} m, not frayed {straight:.3} m");
    assert!(
        frayed >= 0.05 && frayed >= 2.0 * straight,
        "{frayed} {straight}"
    );
    assert!(!corner, "the corner is still there");
}

/// Not a test: the pictures the junctions are judged by, a cross, a tee, a bend in a road of 12 m and an oblong yard, into the
/// folder `SF_PICTURES`.
#[test]
#[ignore = "pictures, run by hand"]
fn junction_pictures() {
    let dir = PathBuf::from(std::env::var("SF_PICTURES").expect("SF_PICTURES names a folder"));
    for (name, on) in ROADS {
        let mut r = renderer_on(&map_of(|x, z| u8::from(on(x, z))), look(|_| ()));
        let img = from_above(&mut r, 32.0);
        sf_render::image::write_png(&dir.join(format!("{name}.png")), &img).unwrap();
    }
}
