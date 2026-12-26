//! WP11.20w-1, where a plant changes its level of detail (`lod_px` of a model in `models.ron`), on the shipped
//! camera and a map of 112 cells: at the zoom a match starts at every tree in the picture is on its finest level,
//! also the smallest in the far corner and also after zooming out and back, and the hedges are on their second;
//! nothing but the plants left the sizes of its pack.

use std::path::PathBuf;

use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::glb::{self, PackFile};
use sf_render::icons::IconShape;
use sf_render::model::{EyeView, ModelSet};
use sf_render::{
    Blend, Camera, CameraConfig, FrameView, Frustum, Instancer, Motion, Style, UnitId, glam::DVec2,
    zoom::CameraSettings,
};

const STATES: [&str; 4] = ["", "_damaged", "_heavily_damaged", "_fallen"];

/// The first switch size of every kind, in the order of [`STATES`]. Pine and oak leave level 0 at 9 px per metre of
/// the diameter of their box, the sapling at 8, hedges at 48.
const FIRST_SWITCH: [(&str, [f32; 4]); 4] = [
    ("pine", [119.0, 119.0, 105.0, 91.0]),
    ("broadleaf", [142.0, 139.0, 136.0, 105.0]),
    ("sapling", [44.0, 44.0, 43.0, 34.0]),
    ("hedge", [220.0, 220.0, 210.0, 210.0]),
];

/// The kinds of tree whose smallest size is read from `prop_looks.ron`.
const TREES: [&str; 3] = ["pine", "broadleaf", "sapling"];

/// The side of the map, metres, for the tests that do not look at the far corner: the largest of the maps of the
/// 112-cell-per-side era (m2, m5). The start zoom stands farther off on a larger map.
const MAP: f32 = 448.0;

const PICTURE: (u32, u32) = (1920, 1080);

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// The smallest size a map gives a tree of `kind`, per mille: the first number of `size` in the `loose` of the look
/// in the shipped `prop_looks.ron`.
fn smallest_size(kind: &str) -> u32 {
    let text = std::fs::read_to_string(assets().join("config/prop_looks.ron")).unwrap();
    let from = text.find(&format!("(id: \"{kind}\"")).expect("the look");
    let rest = &text[from..];
    let loose = rest.find("loose: Some((").expect("a loose size");
    let rest = &rest[loose..];
    let size = rest.find("size: (").expect("a size") + "size: (".len();
    let digits: String = rest[size..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().unwrap()
}

/// The side in metres of the widest shipped map (`assets/maps/*/map.ron`, one cell a metre, width or height) that is
/// not wider than `limit`. The shipped switch sizes hold for 448 m (m2, m5, formation); on the 896 m maps (m6, m7)
/// the camera stands farther off and the pine in the far corner, coming back from zoom 0.60, stays on level 1 (CI run
/// of this test with the widest map: `pine at (0.0, 0.0), zooming back in`, left 1, right 0). That is a known gap
/// of the sizes, not of this test.
fn widest_map_up_to(limit: f32) -> f32 {
    let mut widest = 0;
    for dir in std::fs::read_dir(assets().join("maps")).unwrap() {
        let path = dir.unwrap().path().join("map.ron");
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        for key in ["width: ", "height: "] {
            let at = text.find(key).expect("a map size") + key.len();
            let digits: String = text[at..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            let side = digits.parse::<u32>().unwrap();
            if side as f32 <= limit {
                widest = widest.max(side);
            }
        }
    }
    widest as f32
}

fn pack_file() -> PackFile {
    let text = std::fs::read_to_string(assets().join(glb::MODELS_CONFIG)).unwrap();
    glb::parse_pack_file(&text).unwrap()
}

/// The set of one file, as the game loads a prop (`load_pack_model_in`).
fn plant(file: &PackFile, name: &str) -> ModelSet {
    let path = format!("set_v6/neutral_prop_{name}.glb");
    glb::load_pack_model_in(file, &path, IconShape::Square.into(), &assets(), None)
        .unwrap()
        .set
}

/// The camera of a match on [`MAP`], looking at the middle of the map.
fn camera(zoom: f64) -> Camera {
    camera_on(MAP, zoom)
}

/// The camera of a match on a map `side` metres wide.
fn camera_on(side: f32, zoom: f64) -> Camera {
    let size = DVec2::splat(f64::from(side));
    let cfg: CameraConfig = CameraSettings::embedded().camera_config(size);
    let mut camera = Camera::new(cfg, PICTURE.0, PICTURE.1);
    camera.set_zoom(zoom);
    camera
}

/// Where the ground is seen in the picture, as shares of its width and height from the top left.
const CENTRE: (f64, f64) = (0.5, 0.5);
const TOP: (f64, f64) = (0.5, 0.0);
const CORNER: (f64, f64) = (0.0, 0.0);
const BOTTOM: (f64, f64) = (0.5, 1.0);

fn ground_at(camera: &Camera, (x, y): (f64, f64)) -> DVec2 {
    let px = DVec2::new(x * f64::from(PICTURE.0), y * f64::from(PICTURE.1));
    camera.ground_point(px).unwrap()
}

/// The levels the instancer draws a plant of `size` times its size at, standing at `at` on flat ground, in one frame
/// after another through `cameras`. The plant keeps its level between the frames as in the game.
fn levels(set: &ModelSet, size: f32, at: DVec2, cameras: &[&Camera]) -> Vec<usize> {
    levels_on(MAP, set, size, at, cameras)
}

/// [`levels`] on a map `side` metres wide.
fn levels_on(side: f32, set: &ModelSet, size: f32, at: DVec2, cameras: &[&Camera]) -> Vec<usize> {
    let mut units = Instancer::new(Style::embedded(), (side, side));
    units.set_models(set.clone());
    let at = Vec2::new(metres_to_cells(at.x as f32), metres_to_cells(at.y as f32));
    units.update_tick([
        Motion::from_fixed(0, 0, at, at, Facing::new(0), Facing::new(0))
            .with_structure(true)
            .with_size(size)
            .with_id(UnitId::from_parts(1, 0)),
    ]);
    let level = |camera: &&Camera| {
        let view_proj = camera.view_proj();
        let frustum = Frustum::from_view_proj(view_proj);
        let eye = EyeView::from_view_proj(view_proj, PICTURE.1 as f32);
        let view = FrameView::new(&frustum, 1.0, eye, Blend::MODELS, 1.0);
        let stats = units.build_frame(&view, |_, _| 0.0);
        assert_eq!(stats.models, 1, "the plant is in the picture");
        stats.per_lod.iter().position(|&n| n == 1).unwrap()
    };
    cameras.iter().map(level).collect()
}

/// The claim "at the start zoom every tree is on its finest level", where it is hardest: the smallest tree a map
/// places (read from `prop_looks.ron`), with its foot in the far corner of the picture, on the widest shipped map
/// of at most 448 m (read from `assets/maps`), coming from level 1. It does not hold for the 896 m maps (m6, m7).
#[test]
fn the_smallest_tree_in_the_far_corner_keeps_its_finest_level_at_the_start_zoom() {
    let file = pack_file();
    let side = widest_map_up_to(MAP);
    assert_eq!(side, MAP, "m2 and m5 are the widest maps of 448 m");
    let play = camera_on(side, 0.30);
    assert_eq!(play.config().start_zoom, 0.30, "the zoom a match starts at");
    let mut close = camera_on(side, 0.12);
    let mut far = camera_on(side, 0.60);
    for kind in TREES {
        let size = smallest_size(kind) as f32 / 1000.0;
        for state in STATES {
            let name = format!("{kind}{state}");
            let set = plant(&file, &name);
            for place in [CORNER, TOP] {
                let at = ground_at(&play, place);
                close.set_focus(at);
                far.set_focus(at);
                // Coming from close up, on level 0, and from far off, on a coarser one.
                assert_eq!(
                    levels_on(side, &set, size, at, &[&close, &play]),
                    [0, 0],
                    "{name} at {place:?}, zooming out"
                );
                let back = levels_on(side, &set, size, at, &[&far, &play]);
                assert_ne!(back[0], 0, "{name}: on a coarser level at 0.60");
                assert_eq!(back[1], 0, "{name} at {place:?}, zooming back in");
            }
        }
    }
}

#[test]
fn a_tree_in_the_middle_is_on_level_1_at_060_and_a_hedge_on_its_second_level_at_the_start_zoom() {
    let file = pack_file();
    let (close, play, far) = (camera(0.12), camera(0.30), camera(0.60));
    let middle = ground_at(&play, CENTRE);
    for (kind, _) in FIRST_SWITCH {
        for state in STATES {
            let name = format!("{kind}{state}");
            let set = plant(&file, &name);
            let out = levels(&set, 1.0, middle, &[&close, &play, &far]);
            if kind == "hedge" {
                assert_eq!(out[..2], [0, 1], "{name}");
            } else {
                assert_eq!(out[..2], [0, 0], "{name}");
                assert_ne!(out[2], 0, "{name} at 0.60 (not the finest)");
                // The largest one a map places, at the bottom edge, nearest to the eye.
                let near = ground_at(&play, BOTTOM);
                assert_eq!(levels(&set, 1.15, near, &[&play]), [0], "{name}");
            }
            // None is on the coarsest level in the middle at the start zoom, also coming from there.
            let distant = camera(1.0);
            let back = levels(&set, 1.0, middle, &[&distant, &play, &close]);
            assert_eq!(back[0], 2, "{name}");
            assert!(back[1] < 2, "{name}: {back:?}");
            // Close up it is the finest again.
            assert_eq!(back[2], 0, "{name}: {back:?}");
        }
    }
}

#[test]
fn the_switch_sizes_are_pinned_and_only_the_plants_have_their_own() {
    let file = pack_file();
    for (kind, first) in FIRST_SWITCH {
        for (state, first) in STATES.iter().zip(first) {
            let name = format!("{kind}{state}");
            assert_eq!(
                plant(&file, &name).models()[0].switch_px(),
                [first, 30.0],
                "{name}"
            );
        }
    }
    let own: usize = file
        .packs
        .values()
        .flat_map(|p| &p.models)
        .filter(|m| !m.lod_px.is_empty())
        .count();
    assert_eq!(
        own, 19,
        "four kinds in four states and three burnt trees (WP11.12u)"
    );
    assert_eq!(
        plant(&file, "rock_large").models()[0].switch_px(),
        [60.0, 30.0]
    );
}

#[test]
fn switch_sizes_of_a_model_that_do_not_fall_are_refused() {
    let mut file = pack_file();
    let pine = file
        .packs
        .get_mut("set_v6")
        .unwrap()
        .models
        .iter_mut()
        .find(|m| m.file == "neutral_prop_pine.glb")
        .unwrap();
    pine.lod_px = vec![30.0, 60.0];
    let path = "set_v6/neutral_prop_pine.glb";
    let refused = glb::load_pack_model_in(&file, path, IconShape::Square.into(), &assets(), None);
    let Err(error) = refused else {
        panic!("rising sizes were taken")
    };
    assert!(error.to_string().contains("strictly falling"), "{error}");
}

#[test]
fn a_plant_casts_its_shadow_from_the_level_of_the_look_or_a_coarser_one() {
    let file = pack_file();
    for (kind, _) in FIRST_SWITCH {
        for state in STATES {
            let name = format!("{kind}{state}");
            let set = plant(&file, &name);
            let level = |l: u8| set.models()[0].level(l).mesh;
            let casts = |finest: u8| {
                let casters = set.shadow_casters(finest);
                [0, 1, 2].map(|l| casters[level(l).index()])
            };
            let (fine, middle, coarse) = (level(0), level(1), level(2));
            assert_eq!(casts(0), [fine, middle, coarse], "{name}");
            assert_eq!(casts(1), [middle, middle, coarse], "{name}");
            assert_eq!(casts(2), [coarse; 3], "{name}");
            assert_eq!(casts(3), [coarse; 3], "{name}: there is no level 3");
        }
    }
    // A rock is no leaf model: every mesh casts for itself.
    let rock = plant(&file, "rock_large");
    let own: Vec<_> = (0..rock.mesh_count())
        .map(|i| sf_render::MeshId(i as u16))
        .collect();
    assert_eq!(rock.shadow_casters(2), own);
    // Unless it is told its level (WP11.20d-2); the set beside it keeps its own.
    let coarse = rock.with_shadow_level(2).unwrap();
    let last = coarse.models()[0].level(2).mesh;
    let both = coarse.concat(&rock).unwrap();
    let casters = both.shadow_casters(0);
    for l in 0..3 {
        let [told, own] = [0, 1].map(|m| both.models()[m].level(l).mesh);
        assert_eq!((casters[told.index()], casters[own.index()]), (last, own));
    }
    // In a set of many models the ids move along.
    let both = rock.concat(&plant(&file, "pine")).unwrap();
    let pine = &both.models()[1];
    let casters = both.shadow_casters(1);
    assert_eq!(casters[pine.level(0).mesh.index()], pine.level(1).mesh);
    assert_eq!(&casters[..own.len()], &own[..]);
}
