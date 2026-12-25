use std::path::PathBuf;
use std::sync::LazyLock;

use glam::{Mat4, Vec3};
use sf_data::terrain::TerrainLayer;
use sf_data::terrain_weights::{TerrainWeights, generate};

use super::*;
use crate::terrain_look::TerrainLooks;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

static SET: LazyLock<TuftSet> = LazyLock::new(|| {
    TuftSet::load(&assets(), "terrain/tufts/tufts_manifest.ron").expect("the shipped atlas")
});

/// The shipped numbers at one tuft per square metre.
fn look() -> TuftLook {
    let mut l = TerrainLooks::embedded().tufts().unwrap().clone();
    l.per_m2 = 1.0;
    l
}

/// A flat map of `cells` x `cells` grass cells.
fn grass(cells: u32) -> Map {
    let side = cells * 4;
    let ids = vec![0; (cells * cells) as usize];
    Map::from_parts(
        side,
        side,
        1.0,
        vec!["grass".into()],
        vec![0; ((side + 1) * (side + 1)) as usize],
        vec![0; (side * side) as usize],
    )
    .unwrap()
    .with_terrain(
        TerrainLayer::new(cells, cells, ids).unwrap(),
        &TerrainTypes::embedded(),
    )
    .unwrap()
}

/// A mask that is `[dry, earth, mud, stone]` everywhere.
fn uniform(map: &Map, texel: [u8; 4]) -> WeightMask {
    let n = (map.width() * map.height()) as usize;
    WeightMask::from_raw(map.width(), map.height(), texel.repeat(n))
}

fn scatter(map: &Map, mask: &WeightMask, look: &TuftLook) -> TuftField {
    let family = ["grass".to_owned()];
    TuftField::scatter(map, &TerrainTypes::embedded(), &family, mask, look, &SET)
}

fn own_mask(map: &Map) -> WeightMask {
    generate(map, &TerrainTypes::embedded(), &TerrainWeights::embedded())
}

#[test]
fn the_manifest_has_eight_cells_in_the_documented_order() {
    use TuftKind::{Dry, Grass, Stones};
    let text = std::fs::read_to_string(assets().join("terrain/tufts/tufts_manifest.ron")).unwrap();
    let m = TuftManifest::from_ron(&text).unwrap();
    let want = [
        ("green_a", Grass, (500, 400), 251, 100),
        ("green_b", Grass, (600, 450), 251, 100),
        ("green_c", Grass, (450, 300), 251, 100),
        ("dry_a", Dry, (550, 450), 251, 100),
        ("dry_b", Dry, (700, 500), 507, 100),
        ("mixed", Grass, (600, 400), 507, 100),
        ("stones_a", Stones, (300, 120), 507, 0),
        ("stones_b", Stones, (250, 100), 507, 0),
    ];
    let got: Vec<_> = m
        .cells
        .iter()
        .map(|c| (&c.name[..], c.kind, c.world_mm, c.root_v, c.sway_top_pct))
        .collect();
    assert_eq!(got, want);
    // The pictures the scatter picks from are the ones their names say.
    let names = |cells: &[u32]| {
        cells
            .iter()
            .map(|&i| CELL_NAMES[i as usize])
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&GREEN), ["green_a", "green_b", "green_c"]);
    assert_eq!(names(&DRY), ["dry_a", "dry_b"]);
    assert_eq!(names(&MIXED), ["mixed"]);
    assert_eq!(names(&STONES), ["stones_a", "stones_b"]);
    // The card's lower edge is the lower edge of the ground line's row.
    let (lo, hi) = (4.0 / 256.0, 252.0 / 256.0);
    assert_eq!(SET.cells[4].uv, [lo, lo, hi, hi]);
    // Another order is refused.
    assert!(TuftManifest::from_ron(&text.replace("green_a", "green_x")).is_err());
}

#[test]
fn the_layers_are_the_atlas_cells() {
    let bytes = std::fs::read(assets().join("terrain/tufts/tufts.png")).unwrap();
    let atlas = BaseTexture::decode(&bytes, Some("image/png")).unwrap();
    let texel = |t: &BaseTexture, x: u32, y: u32| {
        let at = ((y * t.width() + x) * 4) as usize;
        t.rgba()[at..at + 4].to_vec()
    };
    assert_eq!(SET.cells.len(), 8);
    for (i, c) in SET.cells.iter().enumerate() {
        let (x0, y0) = (i as u32 % 4 * 256, i as u32 / 4 * 256);
        assert_eq!((c.picture.width(), c.picture.height()), (256, 256));
        for (x, y) in [(0, 0), (255, 255), (128, 240), (90, 200)] {
            assert_eq!(
                texel(&c.picture, x, y),
                texel(&atlas, x0 + x, y0 + y),
                "{} at {x},{y}",
                c.name
            );
        }
    }
    assert_eq!(SET.gpu_bytes(), 8 * 349_524);
}

#[test]
fn every_mip_keeps_the_cells_coverage() {
    for c in &SET.cells {
        let levels = guarded_mips(&c.picture, c.coverage);
        assert_eq!(levels.len(), 9);
        for l in levels.iter().filter(|l| l.width >= 8) {
            let got = coverage_of(l);
            assert!(got >= c.coverage, "{} at {}: {got}", c.name, l.width);
        }
    }
    // Blades one texel wide, every eighth column: plain mips lose them at once.
    let rgba = (0..256 * 256)
        .flat_map(|i| [60, 90, 20, if i % 8 == 0 { 255 } else { 0 }])
        .collect();
    let thin = BaseTexture::from_rgba(256, 256, rgba).unwrap();
    let plain = coverage_of(&thin.mip_chain()[2]);
    assert_eq!(plain, 0.0, "the fixture needs the guard");
    for l in guarded_mips(&thin, 0.125).iter().filter(|l| l.width >= 8) {
        assert!(coverage_of(l) >= 0.125, "thin blades at {}", l.width);
    }
}

fn fnv(field: &TuftField) -> u64 {
    let mut h = Fnv1a64::new();
    for i in field.instances() {
        i.root.iter().for_each(|v| h.write_u32(v.to_bits()));
        h.write_u32(i.packed);
    }
    h.finish()
}

#[test]
fn the_same_map_gives_the_same_tufts() {
    let map = sf_data::map::generate::generate_cells(64, 64, 1);
    let mask = own_mask(&map);
    let shipped = TerrainLooks::embedded().tufts().unwrap().clone();
    let a = scatter(&map, &mask, &shipped);
    let b = scatter(&map, &mask, &shipped);
    assert_eq!(a.instances(), b.instances());
    let mut other = shipped.clone();
    other.seed += 1;
    assert_ne!(a.instances(), scatter(&map, &mask, &other).instances());
    // Re-pinned in WP11.11j4a: the ore band of `terrain_weights.ron` went from 180 to 255, so more ground beside the
    // map's ore field is earth and 157 tufts are gone (it was (102_504, 0x1300_1073_7a8c_ee28), which 180 gives back).
    // Re-pinned in WP11.18c1: the broken ground of the weights leaves 14 percent fewer (it was (102_347, 0xcb08_7d79_fe11_0cb7)).
    // Re-pinned in WP11.18c3: the noises of the weights are turned (it was (87_898, 0x82d3_9593_bff1_5a1d)).
    let got = (a.instances().len(), fnv(&a));
    assert_eq!(
        got,
        (88_391, 0xc6c4_c6a9_81db_0b08),
        "got ({}, {:#x})",
        got.0,
        got.1
    );
}

#[test]
fn no_tuft_stands_off_the_grass_family() {
    let generated = sf_data::map::generate::generate_cells(64, 64, 1);
    let m2 = Map::load(&assets().join("maps/m2")).unwrap();
    for (name, map) in [("generated", generated), ("m2", m2)] {
        let field = scatter(&map, &own_mask(&map), &look());
        assert!(field.instances().len() > 1000, "{name}: hardly any tufts");
        let terrain = map.terrain().unwrap();
        for i in field.instances() {
            let (x, z) = (i.root[0], i.root[2]);
            let (cx, cz) = ((x / 4.0) as u32, (z / 4.0) as u32);
            assert_eq!(terrain.get(cx, cz), Some(0), "{name}: a tuft off the grass");
            for nz in cz.saturating_sub(1)..=cz + 1 {
                for nx in cx.saturating_sub(1)..=cx + 1 {
                    if terrain.get(nx, nz).unwrap_or(0) == 0 {
                        continue;
                    }
                    let (x0, z0) = (nx as f32 * 4.0, nz as f32 * 4.0);
                    let (dx, dz) = (x - x.clamp(x0, x0 + 4.0), z - z.clamp(z0, z0 + 4.0));
                    let d = dx.hypot(dz);
                    assert!(d >= 1.999, "{name}: a tuft {d} m from another type");
                }
            }
        }
        // Without the clear border the rule that a cell is grass must hold alone.
        let mut close = look();
        close.border_clear_m = 0.0;
        for i in scatter(&map, &own_mask(&map), &close).instances() {
            let cell = ((i.root[0] / 4.0) as u32, (i.root[2] / 4.0) as u32);
            assert_eq!(
                terrain.get(cell.0, cell.1),
                Some(0),
                "{name}: off the grass"
            );
        }
    }
}

#[test]
fn the_leading_layer_picks_the_kind() {
    let map = grass(8);
    let kinds = |texel: [u8; 4]| {
        let field = scatter(&map, &uniform(&map, texel), &look());
        let distinct = |of: fn(&TuftInstance) -> u32| {
            let all: std::collections::BTreeSet<u32> = field.instances().iter().map(of).collect();
            all.into_iter().collect::<Vec<u32>>()
        };
        (distinct(TuftInstance::cell), distinct(TuftInstance::layer))
    };
    assert_eq!(kinds([0, 0, 0, 0]), (vec![0, 1, 2], vec![0]), "green");
    assert_eq!(kinds([47, 0, 0, 0]), (vec![0, 1, 2], vec![0]), "a bit dry");
    assert_eq!(kinds([60, 0, 0, 0]), (vec![5], vec![0]), "green and dry");
    assert_eq!(kinds([200, 0, 0, 0]), (vec![3, 4], vec![1]), "dry");
    assert_eq!(kinds([0, 200, 0, 0]), (vec![6, 7], vec![2]), "earth");
    assert_eq!(kinds([0, 0, 200, 0]), (vec![], vec![]), "mud");
    assert_eq!(kinds([0, 0, 0, 200]), (vec![6, 7], vec![4]), "stone");
}

#[test]
fn the_density_is_per_square_metre() {
    let map = grass(16);
    let green = uniform(&map, [0; 4]);
    let count = |per_m2: f32, mask: &WeightMask| {
        let mut l = look();
        l.per_m2 = per_m2;
        scatter(&map, mask, &l).instances().len() as f32
    };
    let near = |got: f32, want: f32| assert!((got - want).abs() <= want * 0.05, "{got} for {want}");
    near(count(1.0, &green), 4096.0);
    near(count(1.2, &green), 4915.0);
    near(
        count(1.0, &uniform(&map, [200, 0, 0, 0])),
        4096.0 * look().density.dry,
    );
    assert_eq!(count(0.0, &green), 0.0);
}

#[test]
fn the_map_total_holds_the_cap() {
    let map = grass(16);
    let mut l = look();
    l.max_total = 500;
    let field = scatter(&map, &uniform(&map, [0; 4]), &l);
    let n = field.instances().len();
    assert!((495..=500).contains(&n), "{n}");
    assert_eq!(field.chunks().len(), 4);
    for c in field.chunks() {
        // An even share is 125, give or take what chance does (sigma about 10).
        assert!((80..=170).contains(&c.range.len()), "{:?}", c.range);
    }
}

#[test]
fn a_blocker_hides_only_what_stands_in_it() {
    let map = grass(16);
    let mut field = scatter(&map, &uniform(&map, [0; 4]), &look());
    let before = field.instances().to_vec();
    let b = TuftBlocker {
        min: [6.0, 8.0],
        max: [14.0, 20.0],
        round: false,
    };
    assert_eq!(field.set_blockers(&[b]), [0], "only the chunk it stands in");
    let hidden = field.instances().iter().filter(|i| i.hidden()).count();
    assert!((85..=107).contains(&hidden), "8 x 12 m: {hidden}");
    for i in field.instances() {
        let inside = (6.0..=14.0).contains(&i.root[0]) && (8.0..=20.0).contains(&i.root[2]);
        assert_eq!(i.hidden(), inside, "{:?}", i.root);
    }
    assert!(field.set_blockers(&[b]).is_empty(), "the same list again");
    assert_eq!(field.set_blockers(&[]), [0]);
    assert_eq!(field.instances(), before);
}

#[test]
fn a_disc_hides_the_tufts_in_it_and_not_those_in_its_corners() {
    let map = grass(16);
    let mut field = scatter(&map, &uniform(&map, [0; 4]), &look());
    assert_eq!(
        field.set_blockers(&[TuftBlocker::disc([12.0, 14.0], 6.0)]),
        [0]
    );
    let hidden = field.instances().iter().filter(|i| i.hidden()).count();
    assert!(hidden > 60, "{hidden}");
    for i in field.instances() {
        let inside = (i.root[0] - 12.0).hypot(i.root[2] - 14.0) <= 6.0;
        assert_eq!(i.hidden(), inside, "{:?}", i.root);
    }
}

fn camera(eye: Vec3, target: Vec3) -> Frustum {
    let view = glam::camera::rh::view::look_at_mat4(eye, target, Vec3::new(0.0, 0.0, -1.0));
    let proj: Mat4 = glam::camera::rh::proj::directx::perspective(0.8, 1.6, 0.5, 900.0);
    Frustum::from_view_proj(proj * view)
}

/// The chunks a selection draws; the ranges must come in order and joined.
fn selected(field: &mut TuftField, frustum: &Frustum, eye: Vec3) -> Vec<usize> {
    let mut draws = Vec::new();
    field.select(frustum, Some(eye), &mut draws);
    for w in draws.windows(2) {
        assert!(w[0].end < w[1].start, "ordered and joined: {draws:?}");
    }
    let drawn = |r: &Range<u32>| draws.iter().any(|d| d.start <= r.start && r.end <= d.end);
    (0..field.chunks().len())
        .filter(|&i| drawn(&field.chunks()[i].range))
        .collect()
}

#[test]
fn chunks_past_the_fade_are_not_selected() {
    let map = grass(48);
    let mut field = scatter(&map, &uniform(&map, [0; 4]), &look());
    assert_eq!(field.chunks().len(), 36);
    let far = Vec3::new(96.0, 200.0, 96.0);
    let down = camera(far, Vec3::new(96.0, 0.0, 96.0));
    assert!(selected(&mut field, &down, far).is_empty());
    // Low over one end, looking along the map: nothing past 110 m or behind the eye.
    let eye = Vec3::new(96.0, 12.0, 30.0);
    let along = camera(eye, Vec3::new(96.0, 0.0, 60.0));
    let got = selected(&mut field, &along, eye);
    let mut in_view = 0;
    for (i, c) in field.chunks().iter().enumerate() {
        let near = eye.distance(eye.clamp(c.bounds.min, c.bounds.max)) < 110.0;
        let seen = along.intersects(&c.bounds);
        in_view += usize::from(seen);
        assert_eq!(got.contains(&i), near && seen, "chunk {i} {:?}", c.bounds);
    }
    assert!(!got.is_empty() && got.len() < in_view && in_view < 36);
}

#[test]
fn the_drawn_cap_drops_the_farthest_chunks() {
    let map = grass(16);
    let mut l = look();
    l.max_drawn = 2100;
    let mut field = scatter(&map, &uniform(&map, [0; 4]), &l);
    // The eye is over chunk 0, nearer to chunk 1 (east) than to chunk 2 (south).
    let eye = Vec3::new(10.0, 60.0, 8.0);
    let f = camera(eye, Vec3::new(30.0, 0.0, 30.0));
    let got = selected(&mut field, &f, eye);
    let total: usize = got.iter().map(|&i| field.chunks()[i].range.len()).sum();
    assert!(total <= 2100, "{total}");
    assert_eq!(got, [0, 1]);
}

fn tuft(hash: u32) -> TuftInstance {
    TuftInstance {
        root: [0.0; 3],
        packed: hash << 19,
    }
}

#[test]
fn the_fade_thins_and_shrinks() {
    let l = look();
    let at = |d: f32| {
        (0..256)
            .map(|h| height_share(&l, &tuft(h), d, 0.0))
            .collect::<Vec<_>>()
    };
    assert!(at(l.fade_from_m).iter().all(|&h| h == 1.0));
    let half = at((l.fade_from_m + l.fade_until_m) * 0.5);
    let gone = half.iter().filter(|&&h| h == 0.0).count();
    assert!((115..=141).contains(&gone), "{gone} of 256 gone halfway");
    assert!(half.iter().all(|&h| h == 0.0 || (h - 0.5).abs() < 1e-3));
    assert!(at(l.fade_until_m).iter().all(|&h| h == 0.0));
}

#[test]
fn worn_ground_has_no_tufts() {
    let l = look();
    let at = |wear: f32| height_share(&l, &tuft(255), 0.0, wear);
    assert_eq!((at(0.0), at(l.wear_from)), (1.0, 1.0));
    assert!((0.45..0.55).contains(&at((l.wear_from + l.wear_cut) * 0.5)));
    assert_eq!((at(l.wear_cut), at(1.0)), (0.0, 0.0));
}

/// What the early cut of the scatter must not change: the tufts that `thin` keeps are the same with and
/// without it (the cut only drops candidates that `thin` would drop too).
#[test]
fn the_early_cut_keeps_the_tufts_of_the_full_thin() {
    let map = grass(16);
    let mask = uniform(&map, [0; 4]);
    let family = ["grass".to_owned()];
    let types = TerrainTypes::embedded();
    let mut l = look();
    l.max_total = 500;
    let run = |early_cut| {
        let how = How {
            early_cut,
            workers: 1,
        };
        TuftField::scatter_with(&map, &types, &family, &mask, &l, &SET, how)
    };
    let (cut, full) = (run(true), run(false));
    assert!((495..=500).contains(&full.instances().len()));
    assert_eq!(cut.instances(), full.instances());
}

/// The scatter does not depend on the cores of the machine: the same buffer and the same chunks for any number
/// of workers, with and without the map's cap, on a map of 8 x 8 chunks.
#[test]
fn the_scatter_is_the_same_for_any_number_of_workers() {
    let map = sf_data::map::generate::generate_cells(64, 64, 1);
    let mask = own_mask(&map);
    let family = ["grass".to_owned()];
    let types = TerrainTypes::embedded();
    let mut l = look();
    for max_total in [600_000, 5_000] {
        l.max_total = max_total;
        let run = |workers| {
            let how = How {
                early_cut: true,
                workers,
            };
            TuftField::scatter_with(&map, &types, &family, &mask, &l, &SET, how)
        };
        let one = run(1);
        assert!(one.instances().len() > 4_000 && one.chunks().len() > 30);
        for workers in [2, 3, 7, 64, 1000] {
            let many = run(workers);
            assert_eq!(one.instances(), many.instances(), "{workers} workers");
            assert_eq!(one.chunks(), many.chunks(), "{workers} workers");
        }
    }
}

/// On a slope the root of a tuft is on the drawn ground: the same height as the picking ground.
#[test]
fn a_tuft_on_a_slope_stands_on_the_ground() {
    let side = 32u32;
    // Down along x and up along z, with a kink in every cell so that its diagonal counts.
    let heights = (0..=side)
        .flat_map(|z| {
            (0..=side).map(move |x| (400 * z + 900 * (side - x) + (x * z) % 7 * 150) as u16)
        })
        .collect();
    let map = Map::from_parts(
        side,
        side,
        40.0,
        vec!["grass".into()],
        heights,
        vec![0; (side * side) as usize],
    )
    .unwrap()
    .with_terrain(
        TerrainLayer::new(8, 8, vec![0; 64]).unwrap(),
        &TerrainTypes::embedded(),
    )
    .unwrap();
    let field = scatter(&map, &uniform(&map, [0; 4]), &look());
    use crate::ground::Ground;
    let ground = crate::ground::TerrainGround::new(&map);
    assert!(field.instances().len() > 900);
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for i in field.instances() {
        let [x, y, z] = i.root;
        assert_eq!(y, ground.height(f64::from(x), f64::from(z)) as f32);
        (lo, hi) = (lo.min(y), hi.max(y));
    }
    assert!(hi - lo > 15.0, "the map must slope: {lo} to {hi}");
}

/// Where the clear border takes candidates away the early cut leaves too few for the cap: the count pass
/// does not know the border. On strips of grass two cells wide half of the ground is border, so the map ends
/// at about 1.1 x 0.5 = 55 % of `max_total`; it never passes the cap.
#[test]
fn a_map_of_borders_ends_under_the_cap() {
    let cells = 24u32;
    let ids = (0..cells * cells).map(|i| u8::from(i % cells % 3 == 2));
    let side = cells * 4;
    let map = Map::from_parts(
        side,
        side,
        1.0,
        vec!["grass".into()],
        vec![0; ((side + 1) * (side + 1)) as usize],
        vec![0; (side * side) as usize],
    )
    .unwrap()
    .with_terrain(
        TerrainLayer::new(cells, cells, ids.collect()).unwrap(),
        &TerrainTypes::embedded(),
    )
    .unwrap();
    let mut l = look();
    l.max_total = 2_000;
    let n = scatter(&map, &uniform(&map, [0; 4]), &l).instances().len() as f32;
    println!("{n} tufts of a cap of 2000");
    assert!((0.50..=0.62).contains(&(n / 2000.0)), "{n} of 2000");
}

#[test]
fn grass_tufts_thin_out_towards_bare_ground() {
    let map = grass(16);
    let l = look();
    let count = |texel: [u8; 4]| scatter(&map, &uniform(&map, texel), &l).instances().len() as f32;
    let all = 4096.0;
    // [dry, earth, mud, stone]; the bare share is (earth + mud + stone) / 255, from 0.08 to 0.30.
    assert!((count([0; 4]) - all).abs() <= all * 0.05, "no bare ground");
    assert_eq!(count([0, 77, 0, 0]), 0.0, "bare at bare_until: no grass");
    assert_eq!(count([0, 0, 90, 0]), 0.0, "mud counts as bare");
    assert_eq!(count([0, 0, 0, 90]), 0.0, "stone counts as bare");
    let near = count([0, 20, 0, 0]);
    assert!(
        (near - all).abs() <= all * 0.05,
        "bare under bare_from: {near}"
    );
    let half = count([0, 48, 0, 0]);
    assert!((all * 0.3..=all * 0.7).contains(&half), "halfway: {half}");
    let dry = count([180, 48, 0, 0]);
    assert!(
        (all * 0.8 * 0.3..=all * 0.8 * 0.7).contains(&dry),
        "dry grass thins too: {dry}"
    );
    // Stones keep their own rule where earth or pebbles lead.
    let earth = count([0, 200, 0, 0]);
    assert!(
        (earth - all * 0.1).abs() <= all * 0.1 * 0.2,
        "earth: {earth}"
    );
    let stone = count([0, 0, 0, 200]);
    assert!(
        (stone - all * 0.25).abs() <= all * 0.25 * 0.2,
        "stone: {stone}"
    );
}

/// A camera at `eye` that looks at `target`.
fn view(eye: Vec3, target: Vec3) -> Mat4 {
    let proj = glam::camera::rh::proj::directx::perspective(0.8, 1.6, 0.5, 900.0);
    proj * glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y)
}

/// The packed bits of a tuft with this yaw byte.
fn yawed(byte: u32) -> u32 {
    byte << 3
}

#[test]
fn the_card_stands_along_the_camera_and_leans_back() {
    let mut l = look();
    l.lean = 0.5;
    l.yaw_jitter_deg = 0.0;
    let near = |a: Vec3, b: Vec3| assert!((a - b).length() < 1e-4, "{a:?}, want {b:?}");
    let half = 0.5 * std::f32::consts::FRAC_PI_4;
    // 45 degrees down along -z, as the game looks.
    let game = view(Vec3::new(3.0, 11.0, 14.0), Vec3::new(3.0, 1.0, 4.0));
    let (right, up) = card_axes(game, &l, yawed(77));
    near(right, Vec3::X);
    near(up, Vec3::new(0.0, half.cos(), -half.sin()));
    // A camera that looks along -x.
    let (right, up) = card_axes(view(Vec3::new(10.0, 10.0, 0.0), Vec3::ZERO), &l, yawed(77));
    near(right, Vec3::NEG_Z);
    near(up, Vec3::new(-half.sin(), half.cos(), 0.0));
    // The yaw of the tuft: byte 0 is the whole jitter one way, 128 is none.
    l.yaw_jitter_deg = 15.0;
    let (sin, cos) = 15f32.to_radians().sin_cos();
    near(card_axes(game, &l, yawed(0)).0, Vec3::new(cos, 0.0, -sin));
    near(card_axes(game, &l, yawed(128)).0, Vec3::X);
    for byte in 0..256 {
        let (right, up) = card_axes(game, &l, yawed(byte));
        assert!(right.x >= cos - 1e-5 && right.dot(up).abs() < 1e-5);
    }
    // Without lean, and seen from below: upright.
    l.lean = 0.0;
    near(card_axes(game, &l, yawed(9)).1, Vec3::Y);
    l.lean = 0.5;
    let below = view(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 3.0, 0.0));
    near(card_axes(below, &l, yawed(9)).1, Vec3::Y);
    // Orthographic: the yaw, here a quarter turn.
    let flat = glam::camera::rh::proj::directx::orthographic(-9.0, 9.0, -9.0, 9.0, 0.1, 50.0)
        * glam::camera::rh::view::look_at_mat4(Vec3::Y * 9.0, Vec3::ZERO, Vec3::NEG_Z);
    let (right, up) = card_axes(flat, &l, yawed(64));
    near(right, Vec3::Z);
    near(up, Vec3::Y);
}

/// A pan turns no card: two eyes 10 m apart in x give the same axes.
#[test]
fn a_pan_turns_no_card() {
    let l = look();
    let at = |x: f32| view(Vec3::new(x, 20.0, 40.0), Vec3::new(x, 0.0, 24.0));
    for byte in [0, 31, 128, 255] {
        let (a, b) = (
            card_axes(at(20.0), &l, yawed(byte)),
            card_axes(at(30.0), &l, yawed(byte)),
        );
        assert!((a.0 - b.0).length() < 1e-5 && (a.1 - b.1).length() < 1e-5);
    }
}

#[test]
fn the_foot_takes_the_colour_of_the_ground() {
    let mut l = look();
    (l.ground_blend, l.foot_blend, l.foot_until) = (0.2, 0.9, 0.5);
    let at = |h| ground_pull(&l, h);
    assert!((at(0.0) - 0.9).abs() < 1e-6 && (at(0.25) - 0.55).abs() < 1e-6);
    assert!((at(0.5) - 0.2).abs() < 1e-6 && (at(1.0) - 0.2).abs() < 1e-6);
}

/// Cost of the scatter: `cargo test --release -p sf_render --lib what_the_scatter_costs -- --ignored
/// --nocapture`. Prints ms for the `m1` map (when present), the generated 256-cell map and a 1024 m map.
#[test]
#[ignore = "a measurement"]
fn what_the_scatter_costs() {
    let shipped = TerrainLooks::embedded().tufts().unwrap().clone();
    let maps = [
        ("m1", Map::load(&assets().join("maps/m1")).ok()),
        ("m2", Map::load(&assets().join("maps/m2")).ok()),
        (
            "generated 256 cells (1024 m)",
            Some(sf_data::map::generate::generate_cells(256, 256, 1)),
        ),
    ];
    for (name, map) in maps {
        let Some(map) = map else { continue };
        let mask = own_mask(&map);
        let types = TerrainTypes::embedded();
        let family = ["grass".to_owned()];
        for workers in [1, 4, cores()] {
            let how = How {
                early_cut: true,
                workers,
            };
            let mut best = f64::MAX;
            let mut n = 0;
            for _ in 0..5 {
                let t = std::time::Instant::now();
                let field =
                    TuftField::scatter_with(&map, &types, &family, &mask, &shipped, &SET, how);
                best = best.min(t.elapsed().as_secs_f64() * 1000.0);
                n = field.instances().len();
            }
            println!(
                "scatter {name}: {}x{} m, {n} tufts, {workers} workers, {best:.1} ms",
                map.width(),
                map.height()
            );
        }
    }
}

#[test]
fn the_parallel_map_keeps_the_order_of_its_jobs() {
    for n in [0, 1, 2, 7, 1000] {
        for workers in [0, 1, 2, 5] {
            assert_eq!(
                parallel_map(n, workers, |i| i * i),
                (0..n).map(|i| i * i).collect::<Vec<_>>()
            );
        }
    }
}

/// A system that refuses a thread makes the scatter slower, not a panic.
#[test]
fn a_refused_thread_leaves_the_work_to_the_others() {
    let refused = || std::thread::Builder::new().stack_size(1 << 62);
    std::thread::scope(|s| {
        assert!(
            refused().spawn_scoped(s, || ()).is_err(),
            "it must be refused"
        );
    });
    let got = parallel_map_on(100, 8, refused, |i| i * 3);
    assert_eq!(got, (0..100).map(|i| i * 3).collect::<Vec<_>>());
}

/// WP11.18c1: broken ground costs tufts, but the grass stays grass: the map m1 keeps at least 60 percent of the
/// 297,231 tufts it had with the even green ground.
#[test]
fn broken_ground_keeps_most_of_the_tufts_of_m1() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/m1");
    let map = Map::load(&dir).expect("m1");
    let shipped = TerrainLooks::embedded().tufts().unwrap().clone();
    let count = scatter(&map, &own_mask(&map), &shipped).instances().len();
    println!("m1: {count} tufts");
    assert!(count * 100 >= 297_231 * 60, "m1 has {count} tufts");
}

/// On the banks of low water the tufts stand on the ground that is drawn there, and their chunks still hold them.
#[test]
fn the_tufts_go_down_with_the_bank() {
    let map = crate::terrain::tests::shipped_map("m2");
    let looks = TerrainLooks::embedded();
    let bed =
        crate::water_bed::WaterBed::new(&map, &TerrainTypes::embedded(), looks.water().unwrap())
            .unwrap();
    // Grass up to the water: the mud of a real bank has hardly any.
    let mut field = scatter(&map, &uniform(&map, [0; 4]), &look());
    let before = field.instances.iter().map(|i| i.root).collect::<Vec<_>>();
    field.lay_on(&map, &bed);
    let ground = crate::ground::TerrainGround::with_water(&map, Some(&bed));
    let mut down = 0;
    for (i, was) in field.instances.iter().zip(&before) {
        let [x, y, z] = i.root;
        assert_eq!([x, z], [was[0], was[2]]);
        let want = crate::ground::Ground::height(&ground, f64::from(x), f64::from(z));
        assert!((f64::from(y) - want).abs() < 1e-5, "{x}, {z}: {y}, {want}");
        down += u32::from(y < was[1] - 0.1);
    }
    assert!(down > 50, "{down} tufts on a bank");
    for c in &field.chunks {
        for i in &field.instances[c.range.start as usize..c.range.end as usize] {
            let y = i.root[1];
            assert!(c.bounds.min.y <= y && y <= c.bounds.max.y);
        }
    }
}
