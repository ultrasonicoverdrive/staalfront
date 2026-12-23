//! The model cache (WP0.114e): shared, fresh, errors not kept, one decode at a time, no poison.

use std::path::PathBuf;
use std::sync::{Arc, Barrier};

use super::*;
use crate::glb::writer::{self, Image, Node, Prim, Scene};
use crate::glb::{DecodeStats, decode_stats, load_glb_file};

/// A temp directory of this test, empty.
fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sf_glb_cache_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn quad(uvs: bool) -> Prim {
    let positions = vec![
        [-0.5, 0.0, -1.5],
        [-0.5, 0.0, 0.5],
        [0.5, 0.0, 0.5],
        [0.5, 0.0, -1.5],
    ];
    let uv = positions.iter().map(|p| [p[0] + 0.5, p[2] + 0.5]).collect();
    Prim {
        normals: vec![[0.0, 1.0, 0.0]; 4],
        positions,
        indices: vec![0, 1, 2, 0, 2, 3],
        material: 0,
        uvs: uvs.then_some(uv),
        ..Prim::default()
    }
}

/// A one-level model called `name` (its file is longer with a longer name), its quad textured by
/// the sibling image `image` when given.
fn scene(name: &str, image: Option<&str>) -> Scene {
    let mut s = Scene {
        materials: vec![("steel".into(), writer::STEEL)],
        nodes: vec![
            Node {
                name: format!("{name}_LOD0"),
                children: vec![1],
                ..Node::default()
            },
            Node {
                name: "hull".into(),
                prim: Some(quad(image.is_some())),
                ..Node::default()
            },
        ],
        roots: vec![0],
        version: "2.0".into(),
        ..Scene::default()
    };
    if let Some(uri) = image {
        s.images = vec![Image::Uri(uri.into())];
        s.base_textures = vec![(0, 0)];
    }
    s
}

fn write_model(path: &Path, name: &str) {
    std::fs::write(path, writer::write(&scene(name, None))).unwrap();
}

fn png(width: u32, rgb: [u8; 3]) -> Vec<u8> {
    let rgba: Vec<u8> = (0..width * 2)
        .flat_map(|_| [rgb[0], rgb[1], rgb[2], 255])
        .collect();
    crate::texture::encode_png(width, 2, &rgba)
}

fn decodes_since(before: DecodeStats) -> u64 {
    decode_stats().files - before.files
}

#[test]
fn a_cached_load_equals_an_uncached_one_for_each_axis_convention() {
    let d = dir("equal");
    let path = d.join("m.glb");
    write_model(&path, "tank");
    let (engine, gltf) = (AxisConvention::ENGINE, AxisConvention::GLTF);
    let plain_engine = load_glb_file(&path, &engine).unwrap();
    let plain_gltf = load_glb_file(&path, &gltf).unwrap();
    assert_ne!(
        plain_engine, plain_gltf,
        "the two conventions read the file differently"
    );
    // Cached engine first, then gltf: a key without the convention would hand out the first twice.
    assert_eq!(*load_glb_file_cached(&path, &engine).unwrap(), plain_engine);
    assert_eq!(*load_glb_file_cached(&path, &gltf).unwrap(), plain_gltf);
    assert_eq!(*load_glb_file_cached(&path, &engine).unwrap(), plain_engine);
    // The scale of the convention is part of it too.
    let big = AxisConvention {
        metres_per_unit: 2.0,
        ..engine
    };
    assert_eq!(
        *load_glb_file_cached(&path, &big).unwrap(),
        load_glb_file(&path, &big).unwrap()
    );
}

#[test]
fn an_unchanged_file_is_decoded_once_and_shared() {
    let d = dir("shared");
    let path = d.join("m.glb");
    write_model(&path, "tank");
    let before = decode_stats();
    let first = load_glb_file_cached(&path, &AxisConvention::ENGINE).unwrap();
    assert_eq!(decodes_since(before), 1);
    let second = load_glb_file_cached(&path, &AxisConvention::ENGINE).unwrap();
    assert_eq!(decodes_since(before), 1, "the second ask decodes nothing");
    assert!(Arc::ptr_eq(&first, &second));
    // Two files with equal bytes under different paths are two entries.
    let other = d.join("n.glb");
    write_model(&other, "tank");
    let third = load_glb_file_cached(&other, &AxisConvention::ENGINE).unwrap();
    assert!(!Arc::ptr_eq(&first, &third));
    assert_eq!(*first, *third);
}

#[test]
fn a_file_that_is_overwritten_loads_as_the_new_model() {
    let d = dir("overwritten");
    let path = d.join("m.glb");
    write_model(&path, "tank");
    let old = load_glb_file_cached(&path, &AxisConvention::ENGINE).unwrap();
    assert_eq!(old.name, "tank");
    // A different length, so the check holds even where the clock of the file system is coarse.
    write_model(&path, "a_much_longer_name");
    let new = load_glb_file_cached(&path, &AxisConvention::ENGINE).unwrap();
    assert_eq!(new.name, "a_much_longer_name");
    assert!(!Arc::ptr_eq(&old, &new));
    assert_eq!(*new, load_glb_file(&path, &AxisConvention::ENGINE).unwrap());
    // A file taken away is an error again, not the old model.
    std::fs::remove_file(&path).unwrap();
    let gone = load_glb_file_cached(&path, &AxisConvention::ENGINE).unwrap_err();
    assert!(matches!(gone, GlbError::Io(_)), "{gone}");
}

#[test]
fn a_sibling_image_that_changes_loads_the_model_again() {
    let d = dir("sibling");
    let path = d.join("m.glb");
    std::fs::write(&path, writer::write(&scene("tank", Some("skin.png")))).unwrap();
    std::fs::write(d.join("skin.png"), png(4, [200, 10, 10])).unwrap();
    let texel = |m: &LoadedModel| {
        let t = m.levels[0].parts[0].mesh.texture.clone().unwrap();
        (t.width(), t.rgba()[..3].to_vec())
    };
    let old = load_glb_file_cached(&path, &AxisConvention::ENGINE).unwrap();
    assert_eq!(texel(&old), (4, vec![200, 10, 10]));
    // The glb itself is untouched; only the image beside it changes (another width, so another length).
    std::fs::write(d.join("skin.png"), png(8, [10, 10, 200])).unwrap();
    let new = load_glb_file_cached(&path, &AxisConvention::ENGINE).unwrap();
    assert_eq!(texel(&new), (8, vec![10, 10, 200]));
}

#[test]
fn an_error_is_not_remembered() {
    let d = dir("errors");
    let path = d.join("m.glb");
    let e = load_glb_file_cached(&path, &AxisConvention::ENGINE).unwrap_err();
    assert!(matches!(e, GlbError::Io(_)), "a missing file: {e}");
    // It appears: loads.
    write_model(&path, "tank");
    assert_eq!(
        load_glb_file_cached(&path, &AxisConvention::ENGINE)
            .unwrap()
            .name,
        "tank"
    );
    // It is replaced by rubbish: an error, and the next good file loads.
    std::fs::write(&path, b"not a glb at all, but longer than before").unwrap();
    assert!(load_glb_file_cached(&path, &AxisConvention::ENGINE).is_err());
    write_model(&path, "tank2");
    assert_eq!(
        load_glb_file_cached(&path, &AxisConvention::ENGINE)
            .unwrap()
            .name,
        "tank2"
    );
}

#[test]
fn threads_asking_for_one_file_decode_it_once_and_get_the_same_model() {
    let d = dir("threads");
    let path = d.join("m.glb");
    write_model(&path, "tank");
    let barrier = Arc::new(Barrier::new(8));
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let (path, barrier) = (path.clone(), barrier.clone());
            std::thread::spawn(move || {
                let before = decode_stats();
                barrier.wait();
                let model = load_glb_file_cached(&path, &AxisConvention::ENGINE).unwrap();
                (model, decodes_since(before))
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(
        results.iter().map(|r| r.1).sum::<u64>(),
        1,
        "one decode in all"
    );
    assert!(results.iter().all(|r| Arc::ptr_eq(&r.0, &results[0].0)));
}

#[test]
fn a_panic_while_decoding_poisons_nothing() {
    let d = dir("panic");
    let path = d.join("m.glb");
    write_model(&path, "tank");
    let axes = AxisConvention::ENGINE;
    let caught = std::panic::catch_unwind(|| {
        let _ = get_or_decode(&path, &axes, |_| panic!("decode went wrong"));
    });
    assert!(caught.is_err());
    // The slot of the panicked file and the map both still work.
    assert_eq!(load_glb_file_cached(&path, &axes).unwrap().name, "tank");
    let other = d.join("n.glb");
    write_model(&other, "other");
    assert_eq!(load_glb_file_cached(&other, &axes).unwrap().name, "other");
}

#[test]
fn the_stats_count_models_meshes_and_textures() {
    let d = dir("stats");
    let path = d.join("m.glb");
    std::fs::write(&path, writer::write(&scene("tank", Some("skin.png")))).unwrap();
    std::fs::write(d.join("skin.png"), png(4, [1, 2, 3])).unwrap();
    let model = load_glb_file_cached(&path, &AxisConvention::ENGINE).unwrap();
    let stats = cache_stats();
    assert!(stats.models >= 1);
    // The process-wide stats include other tests' files, so only a floor is stated: this model's
    // 4 vertices, 6 indices and its 4 x 2 texel image.
    assert!(stats.texture_bytes >= 4 * 2 * 4, "{stats:?}");
    assert!(
        stats.mesh_bytes >= 4 * std::mem::size_of::<crate::mesh::Vertex>() + 6 * 4,
        "{stats:?}"
    );
    drop(model);
}
