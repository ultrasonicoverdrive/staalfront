//! WP11.12l-2: the five states of a Meridian structure share one 2048 image, and the engine uploads it once (first the
//! construction center; since WP11.12l-5 every structure of set v6, seven). WP11.12l-3: the image is one PNG file
//! beside the five glb files, which name it by URI. The shipped files are loaded by the engine's own loader and drawn
//! through the renderer's own texture cache
//! (`Renderer::set_model_meshes`), the same path the game takes for a structure and its states.

use sf_render::glb::{AxisConvention, LoadedModel, load_glb_file};
use sf_render::texture;
use sf_render::{GpuOptions, Renderer};

/// Every v6 structure (WP11.12l-4: the factory, barracks and refinery too, sweep #252 D8; WP11.12l-5: the power plant,
/// radar and ore silo).
const STEMS: [&str; 7] = [
    "meridian_construction_center",
    "meridian_vehicle_factory",
    "meridian_barracks",
    "meridian_refinery",
    "meridian_power_plant",
    "meridian_radar",
    "meridian_ore_silo",
];
const STATES: [&str; 5] = [
    "",
    "_foundation",
    "_scaffolding",
    "_damaged",
    "_heavily_damaged",
];

fn load(name: &str) -> LoadedModel {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/set_v6")
        .join(name);
    // By path, as the game loads it: the five files name one sibling PNG (WP11.12l-3).
    load_glb_file(&path, &AxisConvention::ENGINE).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

fn meshes(m: &LoadedModel) -> Vec<std::sync::Arc<sf_render::mesh::MeshData>> {
    m.levels
        .iter()
        .flat_map(|l| l.parts.iter().map(|p| p.mesh.clone()))
        .collect()
}

fn renderer() -> Renderer {
    let mut r = Renderer::headless(64, 64, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(64, 64, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r
}

/// One file, then all five, for every structure: the byte count and the number of uploads are those of one image,
/// 2048 x 2048 with its mips (4 x 2048^2 x 4/3, 22,369,620 bytes of VRAM a structure).
#[test]
fn the_five_states_of_every_structure_upload_one_image() {
    let image = (0..=11).map(|l| (2048u64 >> l).max(1).pow(2)).sum::<u64>() * 4;
    assert_eq!(image, 22_369_620);
    for stem in STEMS {
        let models: Vec<LoadedModel> = STATES
            .iter()
            .map(|s| load(&format!("{stem}{s}.glb")))
            .collect();
        let one = texture::texture_bytes(&meshes(&models[0]));
        let all: Vec<_> = models.iter().flat_map(meshes).collect();
        assert_eq!(one, image, "{stem}: one file: the 2048 image and its mips");
        assert_eq!(
            texture::texture_bytes(&all),
            image,
            "{stem}: five files: the same image once"
        );

        let mut r = renderer();
        let white = r.texture_stats();
        r.set_model_meshes(&all);
        let s = r.texture_stats();
        assert_eq!(
            s.uploads,
            white.uploads + 1,
            "{stem}: five states, one upload: {s:?}"
        );
        assert_eq!(s.bytes, white.bytes + image, "{stem}: {s:?}");
        assert!(s.cache_hits >= 1, "{stem}: {s:?}");
    }
}

/// WP11.12t: the start of a match brings the model set up over several frames. With no budget each frame takes one mesh;
/// the set is complete only after the last, and it is then the one an upload at once makes.
#[test]
fn a_model_set_comes_up_over_frames_and_ends_as_one_upload_would() {
    let loaded: Vec<LoadedModel> = STATES
        .iter()
        .map(|s| load(&format!("{}{s}.glb", STEMS[0])))
        .collect();
    let set = sf_render::glb::model_set(&loaded, &sf_render::glb::DEFAULT_SWITCH_PX).unwrap();
    let meshes = set.extra_meshes().len();
    assert!(meshes > 1);
    // One renderer at a time: a second software device waits until the first is gone.
    let at_once = {
        let mut r = renderer();
        r.set_model_meshes(set.extra_meshes());
        r.texture_stats()
    };
    let mut instancer =
        sf_render::Instancer::new(sf_render::style::Style::embedded(), (64.0, 64.0));
    instancer.set_models(set);
    let mut r = renderer();
    for frame in 1..meshes {
        assert!(
            !r.upload_models_step(&instancer, std::time::Duration::ZERO),
            "{frame}"
        );
    }
    assert!(r.upload_models_step(&instancer, std::time::Duration::ZERO));
    assert_eq!(r.texture_stats(), at_once);
    // The set is finished: who casts whose sun shadow, and an instance list for its last mesh.
    let level = sf_data::foliage_look::FoliageLook::embedded()
        .cost
        .shadow_level;
    assert_eq!(
        r.cutout_casters(),
        instancer.models().shadow_casters(level).as_slice()
    );
    let last = sf_render::MeshId((sf_render::model::BUILTIN_MESHES + meshes - 1) as u16);
    r.set_mesh_instances(
        last,
        &[sf_render::scene::Instance {
            model: glam::Mat4::IDENTITY.to_cols_array_2d(),
            color: [1.0; 4],
        }],
    );
    r.render_to_image().expect("render");
    assert_eq!(r.draw_stats().dynamic_draw_calls, 1);
    // And it is not made again.
    assert!(r.upload_models_step(&instancer, std::time::Duration::ZERO));
    assert_eq!(r.texture_stats(), at_once);
}
