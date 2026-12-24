//! WP11.20w-1, where a plant changes its level of detail (`lod_px` of a model in `models.ron`), on the shipped
//! camera and a map of 112 cells: every plant is on its second level at the zoom a match starts at and on its finest
//! close up, and nothing but the plants left the sizes of its pack.

use std::path::PathBuf;

use sf_render::glb::{self, PackFile};
use sf_render::icons::IconShape;
use sf_render::model::{EyeView, ModelSet};
use sf_render::{Camera, CameraConfig, Style, glam::DVec2, zoom::CameraSettings};

const STATES: [&str; 4] = ["", "_damaged", "_heavily_damaged", "_fallen"];

/// The first switch size of every kind, in the order of [`STATES`].
const FIRST_SWITCH: [(&str, [f32; 4]); 4] = [
    ("pine", [635.0, 635.0, 565.0, 485.0]),
    ("broadleaf", [760.0, 745.0, 730.0, 565.0]),
    ("sapling", [270.0, 265.0, 265.0, 205.0]),
    ("hedge", [220.0, 220.0, 210.0, 210.0]),
];

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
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

/// The camera of a match on a map of 448 m, 1080 pixels high.
fn camera(zoom: f64) -> Camera {
    let cfg: CameraConfig = CameraSettings::embedded().camera_config(DVec2::new(448.0, 448.0));
    let mut camera = Camera::new(cfg, 1920, 1080);
    camera.set_zoom(zoom);
    camera
}

/// The projected size of a model of `diameter` metres whose middle is `middle` metres up, `size` times its size, where
/// the ray `down` radians under the centre of the picture meets that height.
fn px(camera: &Camera, diameter: f32, middle: f32, size: f32, down: f64) -> f32 {
    let height = camera.eye().y - f64::from(middle * size);
    let distance = height / (camera.pitch() + down).sin();
    let view = EyeView::new(camera.eye().as_vec3(), 1080.0, camera.config().fov_y as f32);
    view.projected_px(diameter * size, distance as f32)
}

#[test]
fn a_plant_is_on_its_second_level_at_the_start_zoom_and_on_its_finest_close_up() {
    let file = pack_file();
    let hysteresis = Style::embedded().lod_settings().hysteresis;
    let (play, close) = (camera(0.30), camera(0.12));
    assert_eq!(play.config().start_zoom, 0.30, "the zoom a match starts at");
    let half_fov = 0.5 * play.config().fov_y;
    for (kind, _) in FIRST_SWITCH {
        for state in STATES {
            let name = format!("{kind}{state}");
            let set = plant(&file, &name);
            let chain = &set.models()[0];
            let b = chain.bounds().copied().unwrap();
            let (diameter, middle) = ((b.max - b.min).length(), 0.5 * (b.max.y + b.min.y));
            // The largest one a map places (1.15 times), at the bottom edge of the picture, coming from close up.
            let largest = px(&play, diameter, middle, 1.15, half_fov);
            assert_eq!(
                chain.select(largest, Some(0), hysteresis),
                1,
                "{name}: {largest} px at zoom 0.30"
            );
            // And the one in the middle of the picture never falls to the coarsest level there.
            let mid = px(&play, diameter, middle, 1.0, 0.0);
            assert_eq!(chain.select(mid, Some(2), hysteresis), 1, "{name}: {mid}");
            // Close up the plant in the middle is the finest again, coming from far.
            let near = px(&close, diameter, middle, 1.0, 0.0);
            assert_eq!(
                chain.select(near, Some(1), hysteresis),
                0,
                "{name}: {near} px at zoom 0.12"
            );
        }
    }
}

#[test]
fn the_switch_sizes_are_pinned_and_only_the_plants_have_their_own() {
    let mut file = pack_file();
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
    assert_eq!(own, 16, "four kinds in four states");
    assert_eq!(
        plant(&file, "rock_large").models()[0].switch_px(),
        [60.0, 30.0]
    );
    // Without them (`--woods`) a plant switches where everything else does.
    file.drop_model_lod_px();
    assert_eq!(plant(&file, "pine").models()[0].switch_px(), [60.0, 30.0]);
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
    // In a set of many models the ids move along.
    let both = rock.concat(&plant(&file, "pine")).unwrap();
    let pine = &both.models()[1];
    let casters = both.shadow_casters(1);
    assert_eq!(casters[pine.level(0).mesh.index()], pine.level(1).mesh);
    assert_eq!(&casters[..own.len()], &own[..]);
}
