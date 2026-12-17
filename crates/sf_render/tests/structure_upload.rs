//! WP11.12l-2: the five states of the Meridian construction center share one 2048 image, and the engine uploads it
//! once. WP11.12l-3: the image is one PNG file beside the five glb files, which name it by URI. The shipped files are loaded by the engine's own loader and drawn through the renderer's own texture cache
//! (`Renderer::set_model_meshes`), the same path the game takes for a structure and its states.

use sf_render::glb::{AxisConvention, LoadedModel, load_glb_file};
use sf_render::texture;
use sf_render::{GpuOptions, Renderer};

const FILES: [&str; 5] = [
    "meridian_construction_center.glb",
    "meridian_construction_center_foundation.glb",
    "meridian_construction_center_scaffolding.glb",
    "meridian_construction_center_damaged.glb",
    "meridian_construction_center_heavily_damaged.glb",
];

fn load(name: &str) -> LoadedModel {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/set_v6")
        .join(name);
    // By path, as the game loads it: the five files name one sibling PNG (WP11.12l-3).
    load_glb_file(&path, &AxisConvention::ENGINE).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

fn meshes(m: &LoadedModel) -> Vec<sf_render::mesh::MeshData> {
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

/// One file, then all five: the byte count and the number of uploads are those of one image, 2048 x 2048 with its mips.
#[test]
fn five_states_of_the_construction_center_upload_one_image() {
    let models: Vec<LoadedModel> = FILES.iter().map(|f| load(f)).collect();
    let image = (0..=11).map(|l| (2048u64 >> l).max(1).pow(2)).sum::<u64>() * 4;
    let one = texture::texture_bytes(&meshes(&models[0]));
    let all: Vec<_> = models.iter().flat_map(meshes).collect();
    assert_eq!(one, image, "one file: the 2048 image and its mips");
    assert_eq!(
        texture::texture_bytes(&all),
        image,
        "five files: the same image once"
    );

    let mut r = renderer();
    let white = r.texture_stats();
    r.set_model_meshes(&all);
    let s = r.texture_stats();
    assert_eq!(
        s.uploads,
        white.uploads + 1,
        "five states, one upload: {s:?}"
    );
    assert_eq!(s.bytes, white.bytes + image, "{s:?}");
    assert!(s.cache_hits >= 1, "{s:?}");
}
