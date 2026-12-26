//! The ground in use (WP11.18c2) on the first map: a base with a refinery whose harvesters have driven for 150 seconds, through the
//! production path (`SimSnapshot::capture`, `WearFeed::frame`, `Renderer::write_terrain_use_rect`).
//!
//! What use does to the picture stays among what open ground looks like anyway, no vehicle stands wholly on mud, and ground nobody
//! used is the same picture bit for bit.
//!
//! Adapter rules as in `build_screenshot.rs`.

use std::path::PathBuf;

use sf_data::decal_look::DecalLook;
use sf_data::map::Map;
use sf_data::mission::MissionDef;
use sf_data::terrain::TerrainTypes;
use sf_data::units::UnitDefs;
use sf_game::matchplay;
use sf_game::sim_snapshot::SimSnapshot;
use sf_game::wear_feed::WearFeed;
use sf_render::glam::Vec3;
use sf_render::glam::camera::rh;
use sf_render::image::Rgba8;
use sf_render::terrain_look::TerrainLooks;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet, srgb_to_linear};
use sf_render::{GpuOptions, Renderer};
use sf_sim::WorldConfig;

/// The square of the map that is looked at, metres: its corner and its side. One pixel a metre is too coarse for the tiles, so 4.
const AT: [u32; 2] = [240, 48];
const SIDE: u32 = 128;
const PX: u32 = 4;
const TICKS: u64 = 3000;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn from_above(r: &mut Renderer) -> Rgba8 {
    let half = SIDE as f32 / 2.0;
    let (x, z) = (AT[0] as f32 + half, AT[1] as f32 + half);
    let view = rh::view::look_at_mat4(Vec3::new(x, 200.0, z), Vec3::new(x, 0.0, z), Vec3::NEG_Z);
    let proj = rh::proj::directx::orthographic(-half, half, -half, half, 1.0, 400.0);
    r.set_view_proj(proj * view);
    r.render_to_image().expect("render")
}

/// CIELAB of the mean (in linear light) of the metres `(x, z)`.
fn lab(img: &Rgba8, metres: &[(u32, u32)]) -> [f32; 3] {
    let mut l = [0.0f32; 3];
    let n = metres.len() as f32 * (PX * PX) as f32;
    for (x, z) in metres {
        for i in 0..PX * PX {
            let p = img.pixel(x * PX + i % PX, z * PX + i / PX);
            for (s, c) in l.iter_mut().zip(p) {
                *s += srgb_to_linear(c) / n;
            }
        }
    }
    let f = |t: f32| {
        if t > 216.0 / 24389.0 {
            t.cbrt()
        } else {
            (24389.0 / 27.0 * t + 16.0) / 116.0
        }
    };
    let x = f((0.4124 * l[0] + 0.3576 * l[1] + 0.1805 * l[2]) / 0.95047);
    let y = f(0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]);
    let z = f((0.0193 * l[0] + 0.1192 * l[1] + 0.9505 * l[2]) / 1.08883);
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

fn de(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

#[test]
fn use_keeps_the_ground_what_it_is() {
    let def = MissionDef::from_ron(include_str!(
        "../../../../docs/screenshots/wp11.18c2/base.ron"
    ))
    .unwrap();
    let defs = UnitDefs::embedded();
    let map = Map::load(&matchplay::map_dir(&def, &assets())).unwrap();
    let cells = map.size_in_cells();
    let world = sf_game::playfield::make_world(
        WorldConfig::new(def.seed).with_map_size(cells.0, cells.1),
        &map,
    )
    .unwrap();
    let mut world = matchplay::configure(world, &def, &defs).unwrap();
    matchplay::schedule(&mut world, &def, &defs).unwrap();

    let px = SIDE * PX;
    let mut r = Renderer::headless(px, px, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(px, px, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    let looks = TerrainLooks::embedded();
    r.set_scene(&[]);
    r.set_terrain_splat_look(Some(looks.splat().unwrap().clone()));
    r.set_terrain_splat(Some(
        SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).unwrap(),
    ));
    r.set_terrain(&map);
    let fresh = from_above(&mut r);

    let look = DecalLook::embedded().wear;
    let mut feed = WearFeed::new(&look, &defs);
    feed.start(&map, &Default::default());
    let (w, h) = (map.width(), map.height());
    let mut worn = vec![0u8; (w * h) as usize];
    let mut snap = SimSnapshot::capture(&world);
    for tick in 0..TICKS + 60 {
        if tick < TICKS {
            world.step();
        }
        snap = SimSnapshot::capture(&world);
        feed.frame(&snap, &mut |rect, wear, ruts| {
            r.write_terrain_use_rect(rect, wear, ruts);
            let [x, z, tw, _] = rect;
            for (row, line) in wear.chunks_exact(tw as usize).enumerate() {
                let at = ((z + row as u32) * w + x) as usize;
                worn[at..at + tw as usize].copy_from_slice(line);
            }
        });
    }
    let used = from_above(&mut r);

    // Ground nobody used, two metres clear of what was: the same bits. (Ruts end 2.4 m from a track, its wear at 1.2 m, so a
    // metre and a half more.)
    let wear = |x: u32, z: u32| worn[((AT[1] + z) * w + AT[0] + x) as usize];
    let mut clear = 0;
    for z in 4..SIDE - 4 {
        for x in 4..SIDE - 4 {
            if (0..81).all(|i| wear(x + i % 9 - 4, z + i / 9 - 4) == 0) {
                clear += 1;
                for i in 0..PX * PX {
                    let p = (x * PX + i % PX, z * PX + i / PX);
                    assert_eq!(fresh.pixel(p.0, p.1), used.pixel(p.0, p.1), "{x} {z}");
                }
            }
        }
    }
    assert!(clear > SIDE * SIDE / 5, "{clear} m2 without use");

    // What the player sees of the grass: not what lies under a structure.
    let terrain = map.terrain().unwrap();
    let grass = TerrainTypes::embedded().id_of("grass");
    let open = |x: u32, z: u32| {
        let (cx, cz) = ((AT[0] + x) / 4, (AT[1] + z) / 4);
        terrain.get(cx, cz) == grass
            && !snap.plinths().iter().any(|&(_, at, w, h)| {
                let (dx, dz) = (cx as i32 - at.x as i32, cz as i32 - at.y as i32);
                (0..i32::from(w)).contains(&dx) && (0..i32::from(h)).contains(&dz)
            })
    };
    // Windows of 16 m, every 4 m, that show at least half of their ground.
    let windows: Vec<Vec<(u32, u32)>> = (0..29 * 29)
        .map(|i| (i % 29 * 4, i / 29 * 4))
        .map(|(x, z)| {
            (0..256)
                .map(|k| (x + k % 16, z + k / 16))
                .filter(|p| open(p.0, p.1))
                .collect()
        })
        .filter(|w: &Vec<_>| w.len() >= 128)
        .collect();
    let all: Vec<(u32, u32)> = (0..SIDE * SIDE)
        .map(|i| (i % SIDE, i / SIDE))
        .filter(|p| open(p.0, p.1))
        .collect();
    let (mean, mean_used) = (lab(&fresh, &all), lab(&used, &all));
    let labs = |img: &Rgba8| -> Vec<[f32; 3]> { windows.iter().map(|w| lab(img, w)).collect() };
    let (before, after) = (labs(&fresh), labs(&used));
    let mut moved: Vec<f32> = before.iter().zip(&after).map(|(a, b)| de(*a, *b)).collect();
    moved.sort_by(f32::total_cmp);
    let far = |v: &[[f32; 3]]| v.iter().map(|c| de(*c, mean)).fold(0.0, f32::max);
    // Mud under a vehicle.
    let start = looks.splat().unwrap().wear_mud_start;
    let muddy = |x: u32, z: u32| f32::from(worn[(z * w + x) as usize]) / 255.0 > start;
    let most = (0..(w - 6) * (h - 6))
        .map(|i| (i % (w - 6), i / (w - 6)))
        .map(|(x, z)| (0..36).filter(|i| muddy(x + i % 6, z + i / 6)).count())
        .max()
        .unwrap();
    let mud = (0..w * h).filter(|i| muddy(i % w, i / w)).count();
    println!(
        "use moves the mean of the grass by {:.1} dE, a window of 16 m by {:.1} (median), {} of {} windows by more than 6, at most {:.1}; farthest from open ground {:.1}, before {:.1}; \
         {mud} m2 of mud, at most {most} of 36 under a vehicle",
        de(mean, mean_used),
        moved[moved.len() / 2],
        moved.iter().filter(|d| **d > 6.0).count(),
        moved.len(),
        moved[moved.len() - 1],
        far(&after),
        far(&before)
    );
    // The grass as a whole hardly moves. A window at the walls and the dock goes from green to earth and mud: that is more than the 6 dE a
    // type moves by itself, and at most what the patches of open ground do (18, `the_terrain_types_tell_each_other_apart`).
    assert!(de(mean, mean_used) <= 6.0);
    assert!(moved[moved.len() - 1] <= 18.0);
    assert!(
        far(&after) <= 18.0,
        "a window lies {:.1} from open ground",
        far(&after)
    );
    assert!(mud > 0 && most <= 32);
}
