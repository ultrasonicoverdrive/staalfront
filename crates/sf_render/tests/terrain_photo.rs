//! WP11.10-0: the photo terrain tiles (grass, road) of `assets/terrain/`, their config
//! `assets/config/terrain_photo.ron` and the way the terrain draws them.
//!
//! The tiles are made by `tools/terrain/build_tiles.py` and pinned here by SHA-256, so a changed
//! script, a changed input or a different Python/zlib shows up as a failed hash (and the findings
//! page, `docs/pipeline/terrain.md`, is then out of date). Same adapter rules as
//! `terrain_types_screenshot.rs` for the GPU tests.

use std::path::PathBuf;

use glam::{DVec4, Vec3};
use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_render::camera::DVec2;
use sf_render::image::Rgba8;
use sf_render::terrain_look::TerrainLooks;
use sf_render::terrain_photo::{PhotoConfig, PhotoSet};
use sf_render::{Camera, CameraConfig, GpuOptions, Renderer};

/// SHA-256 of the shipped tiles (`tools/terrain/README.md` says how they are made).
const GRASS_SHA256: &str = "6b58c9a90326894f2108b337692fab91134b6c0ee76c9d86b995fd0a2a0172f1";
const ROAD_SHA256: &str = "3d245e8021a5a33739c0ab22f0e95ed2e4a49447dfd39c27f9b11f43c3067b87";

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

// ---- SHA-256 (FIPS 180-4), so the pin is the same number the findings and the README give. ----

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0_u32; 64];
        for (i, c) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[test]
fn the_sha256_helper_matches_the_known_vectors() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn the_shipped_tiles_are_the_ones_the_script_makes() {
    for (name, sha) in [("grass", GRASS_SHA256), ("road", ROAD_SHA256)] {
        let bytes = std::fs::read(assets().join(format!("terrain/{name}.png"))).unwrap();
        assert_eq!(
            sha256_hex(&bytes),
            sha,
            "{name}.png changed: rebuild it with tools/terrain"
        );
    }
}

// ---- The config ----

#[test]
fn the_shipped_config_is_pinned() {
    let text = std::fs::read_to_string(assets().join("config/terrain_photo.ron")).unwrap();
    let c = PhotoConfig::from_ron(&text).unwrap();
    let tiles: Vec<(&str, &str, f32)> = c
        .tiles
        .iter()
        .map(|t| (t.terrain.as_str(), t.file.as_str(), t.tile_m))
        .collect();
    assert_eq!(
        tiles,
        [
            ("grass", "terrain/grass.png", 8.0),
            ("road", "terrain/road.png", 8.0)
        ]
    );
    assert_eq!(
        (
            c.repeat.far_scale,
            c.repeat.far_amount,
            c.repeat.vary_cell_m,
            c.repeat.vary_amount,
            c.repeat.patch_cell_m
        ),
        (0.137, 0.8, 24.0, 0.10, 12.0)
    );
}

#[test]
fn a_bad_config_is_refused() {
    let ok = |tiles: &str, rep: &str| {
        PhotoConfig::from_ron(&format!("(repeat: ({rep}), tiles: [{tiles}])"))
    };
    let rep =
        "far_scale: 0.2, far_amount: 0.5, vary_cell_m: 10.0, vary_amount: 0.1, patch_cell_m: 0.0";
    let tile = "(terrain: \"grass\", file: \"terrain/grass.png\", tile_m: 8.0)";
    assert!(ok(tile, rep).is_ok());
    assert!(ok("", rep).is_err(), "no tiles");
    assert!(ok(&format!("{tile},{tile}"), rep).is_err(), "twice");
    assert!(
        ok("(terrain: \"grass\", file: \"../x.png\", tile_m: 8.0)", rep).is_err(),
        "path leaves the asset root"
    );
    assert!(
        ok("(terrain: \"grass\", file: \"a.png\", tile_m: 0.0)", rep).is_err(),
        "tile size"
    );
    assert!(
        ok(tile, &rep.replace("0.5", "1.5")).is_err(),
        "amount above 1"
    );
    assert!(
        ok(tile, &rep.replace("0.2", "2.0")).is_err(),
        "far_scale above 1"
    );
}

// ---- The tiles against the look ----

#[test]
fn each_tiles_mean_is_within_40_of_its_types_minimap_colour_and_the_minimap_is_unchanged() {
    let set = PhotoSet::load(&assets()).unwrap();
    assert_eq!(set.side, 1024);
    let looks = TerrainLooks::embedded();
    // The minimap colours are the look's, as before WP11.10-0.
    assert_eq!(looks.look_for("grass").minimap_color(), [81, 84, 27]);
    assert_eq!(looks.look_for("road").minimap_color(), [180, 146, 92]);
    for name in ["grass", "road"] {
        let mean = set.mean_of(set.tile_of(name).unwrap());
        let mini = looks.look_for(name).minimap_color().map(f32::from);
        let d = ((0..3).map(|k| (mean[k] - mini[k]).powi(2)).sum::<f32>()).sqrt();
        println!("{name}: tile mean {mean:?}, minimap {mini:?}, distance {d:.2}");
        assert!(
            d <= 40.0,
            "{name}: the tile mean is {d:.1} from its minimap colour"
        );
        // The rule allows 40; the shipped tiles are graded onto the colour (measured 0.00), so a
        // grading that drifts shows here first.
        assert!(d <= 0.5, "{name}: the grading drifted to {d:.2}");
    }
}

#[test]
fn the_tiles_tile() {
    // The seam between the last and the first column (and row) is no rougher than two neighbouring ones.
    let set = PhotoSet::load(&assets()).unwrap();
    for t in &set.tiles {
        let (n, px) = (t.texture.width() as usize, t.texture.rgba());
        let at = |x: usize, y: usize, k: usize| f64::from(px[(y * n + x) * 4 + k]);
        let diff = |a: (usize, usize), b: (usize, usize)| -> f64 {
            (0..3)
                .map(|k| (at(a.0, a.1, k) - at(b.0, b.1, k)).abs())
                .sum::<f64>()
                / 3.0
        };
        let (mut sx, mut ax, mut sy, mut ay) = (0.0, 0.0, 0.0, 0.0);
        for i in 0..n {
            sx += diff((n - 1, i), (0, i));
            ax += diff((0, i), (1, i));
            sy += diff((i, n - 1), (i, 0));
            ay += diff((i, 0), (i, 1));
        }
        println!(
            "{}: seam/neighbour x {:.2}/{:.2} y {:.2}/{:.2}",
            t.terrain,
            sx / n as f64,
            ax / n as f64,
            sy / n as f64,
            ay / n as f64
        );
        assert!(
            sx <= 1.5 * ax && sy <= 1.5 * ay,
            "{}: the edges do not tile",
            t.terrain
        );
    }
}

#[test]
fn a_tile_with_the_wrong_size_is_refused() {
    let cfg = PhotoConfig::from_ron(
        "(repeat: (far_scale: 0.2, far_amount: 0.5, vary_cell_m: 10.0, vary_amount: 0.1, patch_cell_m: 0.0), \
         tiles: [(terrain: \"grass\", file: \"a\", tile_m: 8.0), (terrain: \"road\", file: \"b\", tile_m: 8.0)])",
    )
    .unwrap();
    let a = std::fs::read(assets().join("terrain/grass.png")).unwrap();
    let small = sf_render::texture::encode_png(64, 64, &vec![128; 64 * 64 * 4]);
    let r = PhotoSet::from_config(&cfg, |f| {
        Ok(if f == "a" { a.clone() } else { small.clone() })
    });
    assert!(r.unwrap_err().contains("same side"));
}

// ---- On the GPU ----

const W: u32 = 320;
const H: u32 = 180;

fn map() -> Map {
    // grass, road, water, rock in a row, three rows.
    let ids: Vec<u8> = (0..3).flat_map(|_| [0, 1, 2, 3]).collect();
    let (cw, ch) = (4, 3);
    let (w, h) = (cw * 4, ch * 4);
    let m = Map::from_parts(
        w,
        h,
        64.0,
        vec!["grass".into(), "sand".into()],
        vec![0; ((w + 1) * (h + 1)) as usize],
        vec![1; (w * h) as usize],
    )
    .unwrap();
    m.with_terrain(
        TerrainLayer::new(cw, ch, ids).unwrap(),
        &TerrainTypes::embedded(),
    )
    .unwrap()
}

/// The software adapter like the other screenshot tests; `SF_HW_GPU=1` takes the machine's GPU instead
/// (the Windows software adapter does not finish on the reference laptop, for any terrain test).
fn headless(w: u32, h: u32) -> Renderer {
    let hardware = GpuOptions {
        backends: sf_render::wgpu::Backends::DX12,
        ..GpuOptions::default()
    };
    if std::env::var_os("SF_HW_GPU").is_some() {
        return Renderer::headless(w, h, &hardware).expect("a GPU adapter");
    }
    Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &hardware)
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"))
}

fn renderer(map: &Map, photo: Option<PhotoSet>) -> Renderer {
    let mut r = headless(W, H);
    r.set_scene(&[]);
    r.set_terrain_photo(photo);
    r.set_terrain(map);
    r
}

fn camera(map: &Map) -> Camera {
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..CameraConfig::default()
    };
    let mut c = Camera::new(cfg, W, H);
    c.set_zoom(0.3);
    c.set_focus(DVec2::new(8.0, 6.0));
    c
}

fn shot(map: &Map, photo: Option<PhotoSet>) -> (Camera, Rgba8) {
    let c = camera(map);
    let mut r = renderer(map, photo);
    r.set_view_proj(c.view_proj());
    let img = r.render_to_image().expect("render");
    (c, img)
}

fn pixel_of(c: &Camera, cell: u32, row: u32) -> (u32, u32) {
    let p = Vec3::new((cell as f32 + 0.5) * 4.0, 0.0, (row as f32 + 0.5) * 4.0);
    let clip = c.view_proj_f64() * DVec4::new(f64::from(p.x), 0.0, f64::from(p.z), 1.0);
    (
        ((clip.x / clip.w * 0.5 + 0.5) * f64::from(W)).round() as u32,
        ((0.5 - clip.y / clip.w * 0.5) * f64::from(H)).round() as u32,
    )
}

fn patch(img: &Rgba8, (x, y): (u32, u32)) -> Vec<[u8; 3]> {
    let mut v = Vec::new();
    for yy in y - 4..=y + 4 {
        for xx in x - 4..=x + 4 {
            let p = img.pixel(xx, yy);
            v.push([p[0], p[1], p[2]]);
        }
    }
    v
}

#[test]
fn the_photo_tiles_change_grass_and_road_and_nothing_else() {
    let m = map();
    let (c, plain) = shot(&m, None);
    let (_, photo) = shot(&m, Some(PhotoSet::load(&assets()).unwrap()));
    println!(
        "pixels that differ: {} of {}",
        plain
            .pixels
            .chunks(4)
            .zip(photo.pixels.chunks(4))
            .filter(|(a, b)| a != b)
            .count(),
        W * H
    );
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS").map(PathBuf::from) {
        sf_render::image::write_png(&dir.join("cells_plain.png"), &plain).unwrap();
        sf_render::image::write_png(&dir.join("cells_photo.png"), &photo).unwrap();
    }
    let (_, none_again) = shot(&m, None);
    assert_eq!(
        plain.pixels, none_again.pixels,
        "no photo set is the generated terrain"
    );
    for (cell, name, changes) in [
        (0, "grass", true),
        (1, "road", true),
        (2, "water", false),
        (3, "rock", false),
    ] {
        let at = pixel_of(&c, cell, 1);
        let (a, b) = (patch(&plain, at), patch(&photo, at));
        let same = a == b;
        println!("{name}: patch identical = {same}");
        assert_eq!(!same, changes, "{name}");
    }
    // Each type shows its own tile: the patch is nearer to the mean of its own tile than to the other's
    // (the lighting scales both alike, and the baked relief averages out).
    let set = PhotoSet::load(&assets()).unwrap();
    let mean_of = |p: &[[u8; 3]]| -> [f32; 3] {
        std::array::from_fn(|k| p.iter().map(|v| f32::from(v[k])).sum::<f32>() / p.len() as f32)
    };
    let near = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>();
    let grass_tile = set.mean_of(set.tile_of("grass").unwrap());
    let road_tile = set.mean_of(set.tile_of("road").unwrap());
    let grass_px = mean_of(&patch(&photo, pixel_of(&c, 0, 1)));
    let road_px = mean_of(&patch(&photo, pixel_of(&c, 1, 1)));
    assert!(
        near(grass_px, grass_tile) < near(grass_px, road_tile),
        "grass shows the grass tile"
    );
    assert!(
        near(road_px, road_tile) < near(road_px, grass_tile),
        "road shows the road tile"
    );
    // The photo ground is textured: its patch varies more than the generated one's does not have to,
    // but it must not be flat.
    let g = patch(&photo, pixel_of(&c, 0, 1));
    assert!(g.iter().any(|p| *p != g[0]), "the photo grass is not flat");
}

// ---- The repeat of the tile ----
//
// A top-down orthographic view of open grass, 16 px per metre, so one repeat of the 8 m tile is 128
// px. The picture is high-passed and its autocorrelation read at a shift of one repeat (right, down,
// diagonal) and at shifts that are not a repeat; the difference is how much of a grid there is. This
// measures the repeat of the texture itself, whatever the camera does.

const RW: u32 = 1024;
const RH: u32 = 576;
const PX_PER_M: f32 = 16.0;

fn grass_field() -> Map {
    let (cw, ch) = (24, 14);
    let (w, h) = (cw * 4, ch * 4);
    let m = Map::from_parts(
        w,
        h,
        64.0,
        vec!["grass".into(), "sand".into()],
        vec![0; ((w + 1) * (h + 1)) as usize],
        vec![1; (w * h) as usize],
    )
    .unwrap();
    m.with_terrain(
        TerrainLayer::new(cw, ch, vec![0; (cw * ch) as usize]).unwrap(),
        &TerrainTypes::embedded(),
    )
    .unwrap()
}

fn top_down(photo: Option<PhotoSet>) -> Rgba8 {
    let m = grass_field();
    let mut r = headless(RW, RH);
    r.set_scene(&[]);
    r.set_terrain_photo(photo);
    r.set_terrain(&m);
    let (hw, hh) = (RW as f32 / PX_PER_M / 2.0, RH as f32 / PX_PER_M / 2.0);
    let centre = Vec3::new(48.0, 0.0, 28.0);
    let proj = glam::camera::rh::proj::directx::orthographic(-hw, hw, -hh, hh, 0.1, 400.0);
    let view = glam::camera::rh::view::look_at_mat4(
        centre + Vec3::new(0.0, 100.0, 0.0),
        centre,
        Vec3::new(0.0, 0.0, -1.0),
    );
    r.set_view_proj(proj * view);
    r.render_to_image().expect("render")
}

/// Luminance minus its box blur of radius `rad`, row-major.
fn band_pass(img: &Rgba8, small: usize, rad: usize) -> Vec<f32> {
    let (w, h) = (img.width as usize, img.height as usize);
    let lum: Vec<f32> = (0..w * h)
        .map(|i| {
            let p = img.pixel((i % w) as u32, (i / w) as u32);
            0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
        })
        .collect();
    let blur = |src: &[f32], horizontal: bool, rad: usize| -> Vec<f32> {
        let mut out = vec![0.0; w * h];
        for y in 0..h {
            for x in 0..w {
                let (mut s, mut n) = (0.0, 0.0);
                for d in 0..=2 * rad {
                    let (xx, yy) = if horizontal {
                        ((x + d).wrapping_sub(rad), y)
                    } else {
                        (x, (y + d).wrapping_sub(rad))
                    };
                    if xx < w && yy < h {
                        s += src[yy * w + xx];
                        n += 1.0;
                    }
                }
                out[y * w + x] = s / n;
            }
        }
        out
    };
    let low = blur(&blur(&lum, true, rad), false, rad);
    let mid = blur(&blur(&lum, true, small), false, small);
    mid.iter().zip(&low).map(|(a, b)| a - b).collect()
}

/// Normalised correlation of the picture with itself shifted by `(dx, dy)` over the overlap.
fn corr(a: &[f32], w: usize, h: usize, dx: usize, dy: usize) -> f32 {
    let (mut ab, mut aa, mut bb) = (0.0_f64, 0.0_f64, 0.0_f64);
    for y in 0..h - dy {
        for x in 0..w - dx {
            let (p, q) = (f64::from(a[y * w + x]), f64::from(a[(y + dy) * w + x + dx]));
            ab += p * q;
            aa += p * p;
            bb += q * q;
        }
    }
    (ab / (aa * bb).sqrt()) as f32
}

/// How strongly the picture repeats at the tile period: the largest correlation at a shift of one repeat
/// (right, down, diagonal) minus the mean of the correlations at shifts that are no repeat.
fn grid_strength(img: &Rgba8) -> f32 {
    let (w, h) = (img.width as usize, img.height as usize);
    let hp = band_pass(img, 6, 24);
    let period = (8.0 * PX_PER_M) as usize;
    let tile = [(period, 0), (0, period), (period, period)];
    let control = [(101, 0), (0, 83), (77, 59), (149, 37), (53, 131)];
    let peak = tile
        .iter()
        .map(|&(x, y)| corr(&hp, w, h, x, y))
        .fold(f32::MIN, f32::max);
    let base = control
        .iter()
        .map(|&(x, y)| corr(&hp, w, h, x, y).abs())
        .sum::<f32>()
        / control.len() as f32;
    println!("  tile-shift correlation {peak:.3}, other shifts {base:.3}");
    peak - base
}

fn with_repeat(far: f32, vary: f32, patch: f32) -> PhotoSet {
    let mut set = PhotoSet::load(&assets()).unwrap();
    set.repeat.far_amount = far;
    set.repeat.vary_amount = vary;
    set.repeat.patch_cell_m = patch;
    set
}

#[test]
fn the_repeat_fix_takes_the_grid_out_of_the_grass() {
    let shipped = PhotoSet::load(&assets()).unwrap().repeat;
    let save = std::env::var_os("SF_SAVE_SHOTS").map(PathBuf::from);
    let mut results = Vec::new();
    for (name, set) in [
        ("none", with_repeat(0.0, 0.0, 0.0)),
        ("step1", with_repeat(shipped.far_amount, 0.0, 0.0)),
        (
            "step1_2",
            with_repeat(shipped.far_amount, shipped.vary_amount, 0.0),
        ),
        (
            "step1_2_3",
            with_repeat(
                shipped.far_amount,
                shipped.vary_amount,
                shipped.patch_cell_m,
            ),
        ),
    ] {
        println!("{name}:");
        let img = top_down(Some(set));
        if let Some(dir) = &save {
            sf_render::image::write_png(&dir.join(format!("topdown_{name}.png")), &img).unwrap();
        }
        results.push((name, grid_strength(&img)));
    }
    let generated = grid_strength(&top_down(None));
    println!("generated look: {generated:.3}");
    for (n, g) in &results {
        println!("grid strength {n}: {g:.3}");
    }
    // A bare repeating tile shows a clear grid; the shipped fix takes it below the bar.
    assert!(
        results[0].1 > 0.15,
        "the bare tile should repeat visibly: {}",
        results[0].1
    );
    assert!(
        results[3].1 < 0.10,
        "the shipped repeat fix leaves a grid (the bar of 0.10 is chosen after the measurement of WP11.10-0, not fitted to a viewer study; the picture is in docs/pipeline/terrain.md): {}",
        results[3].1
    );
}
