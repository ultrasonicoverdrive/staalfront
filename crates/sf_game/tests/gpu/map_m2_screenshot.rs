//! The map `m2` through the real renderer on a software adapter (WP15.1a, `docs/rules/match.md` "The map m2"):
//! one overview of the whole terrain. No unit is drawn; the map is the point. The check looks at the pixels:
//! the middle of one cell of each terrain type (grass, road, water, rock, ore, bridge), found on the map and
//! projected through the camera, has six different colours, so the picture shows what the map file says.
//! Set `SF_SAVE_SHOTS=<dir>` to write the image (`docs/screenshots/wp15.1a/`).

use std::path::{Path, PathBuf};

use sf_data::map::Map;
use sf_render::camera::DVec2;
use sf_render::glam::DVec4;
use sf_render::image::{Rgba8, write_png};
use sf_render::{Camera, CameraConfig, GpuOptions, Renderer};

const W: u32 = 960;
const H: u32 = 540;

fn map() -> Map {
    Map::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/m2")).expect("m2")
}

fn renderer(map: &Map) -> Renderer {
    let mut r = Renderer::headless(W, H, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(W, H, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_terrain(map);
    r
}

fn camera(map: &Map) -> Camera {
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..CameraConfig::default()
    };
    let mut c = Camera::new(cfg, W, H);
    c.set_zoom(0.82);
    c.set_focus(DVec2::new(56.0 * 4.0, 56.0 * 4.0));
    c
}

/// The screen pixel of the middle of cell `(x, y)` (flat map, ground height 0).
fn project(c: &Camera, x: u32, y: u32) -> (u32, u32) {
    let clip = c.view_proj_f64()
        * DVec4::new(f64::from(x) * 4.0 + 2.0, 0.0, f64::from(y) * 4.0 + 2.0, 1.0);
    let (nx, ny) = (clip.x / clip.w, clip.y / clip.w);
    (
        ((nx * 0.5 + 0.5) * f64::from(W)) as u32,
        ((0.5 - ny * 0.5) * f64::from(H)) as u32,
    )
}

#[test]
fn the_overview_shows_every_terrain_type_of_the_map() {
    let map = map();
    let layer = map.terrain().unwrap();
    let mut r = renderer(&map);
    let cam = camera(&map);
    r.set_view_proj(cam.view_proj());
    let img: Rgba8 = r.render_to_image().expect("render");
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        write_png(&dir.join("m2_overview_t00000.png"), &img).unwrap();
    }
    // One cell of each type, in the middle of a feature of the layout (see `gen_map_m2.rs`): grass between the
    // bases, road on the north bridge's west road, water in the river, rock in a ridge, ore in a neutral field,
    // a bridge cell.
    let cells = [(40, 40), (46, 29), (55, 10), (45, 22), (40, 56), (55, 29)];
    let types: Vec<u8> = cells
        .iter()
        .map(|&(x, y)| layer.get(x, y).unwrap())
        .collect();
    assert_eq!(
        types,
        [0, 1, 2, 3, 4, 5],
        "grass, road, water, rock, ore, bridge"
    );
    let colours: Vec<[u8; 4]> = cells
        .iter()
        .map(|&(x, y)| {
            let (px, py) = project(&cam, x, y);
            assert!(px < W && py < H, "cell ({x}, {y}) is on the screen");
            img.pixel(px, py)
        })
        .collect();
    for i in 0..6 {
        for j in i + 1..6 {
            let d: i32 = (0..3)
                .map(|k| (i32::from(colours[i][k]) - i32::from(colours[j][k])).abs())
                .sum();
            assert!(d > 24, "types {i} and {j} look alike: {colours:?}");
        }
    }
}
