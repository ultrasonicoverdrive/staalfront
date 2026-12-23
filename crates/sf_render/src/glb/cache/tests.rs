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

/// A PNG whose first texel is `rgb`. The others all differ, so a wider image is a longer file whatever the encoder
/// makes of it: the tests tell a rewritten file by its length, not by the clock.
fn png(width: u32, rgb: [u8; 3]) -> Vec<u8> {
    let rgba: Vec<u8> = (0..width as u8 * 2)
        .flat_map(|i| {
            let v = i.wrapping_mul(37);
            [
                rgb[0] ^ v,
                rgb[1] ^ v.rotate_left(3),
                rgb[2] ^ v.rotate_left(5),
                255,
            ]
        })
        .collect();
    crate::texture::encode_png(width, 2, &rgba)
}

fn decodes_since(before: DecodeStats) -> u64 {
    decode_stats().files - before.files
}

#[test]
fn the_two_test_images_differ_in_length_by_more_than_a_few_bytes() {
    let (narrow, wide) = (png(4, [200, 10, 10]).len(), png(8, [10, 10, 200]).len());
    assert!(wide >= narrow + 8, "{narrow} and {wide} bytes");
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
        let _ = get_or_decode(models(), model_key(&path, &axes), &path, |_| {
            panic!("decode went wrong")
        });
    });
    assert!(caught.is_err());
    // The slot of the panicked file and the map both still work.
    assert_eq!(load_glb_file_cached(&path, &axes).unwrap().name, "tank");
    let other = d.join("n.glb");
    write_model(&other, "other");
    assert_eq!(load_glb_file_cached(&other, &axes).unwrap().name, "other");
}

/// `names` as models in `d`, each naming the one sibling image `skin.png`.
fn write_states(d: &Path, names: &[&str]) -> Vec<PathBuf> {
    names
        .iter()
        .map(|name| {
            let path = d.join(format!("{name}.glb"));
            std::fs::write(&path, writer::write(&scene(name, Some("skin.png")))).unwrap();
            path
        })
        .collect()
}

fn texture_of(m: &LoadedModel) -> Arc<BaseTexture> {
    m.levels[0].parts[0].mesh.texture.clone().unwrap()
}

const STATES: [&str; 5] = ["yard", "yard_d1", "yard_d2", "yard_b1", "yard_b2"];

#[test]
fn a_png_rewritten_while_it_is_read_shows_at_the_next_ask() {
    let d = dir("png_race");
    let path = write_states(&d, &["tank"]).remove(0);
    let skin = d.join("skin.png");
    std::fs::write(&skin, png(4, [200, 10, 10])).unwrap();
    // The reader of the game, and the file changes right after its bytes were taken: the worst moment.
    let old = cached_model(&path, &AxisConvention::ENGINE, |p| {
        let image = read_sibling_image(p);
        std::fs::write(p, png(8, [10, 10, 200])).unwrap();
        image
    })
    .unwrap();
    assert_eq!(texture_of(&old).width(), 4, "the bytes that were read");
    let new = load_glb_file_cached(&path, &AxisConvention::ENGINE).unwrap();
    assert_eq!(texture_of(&new).width(), 8, "old pixels under a new stamp");
    assert_eq!(*new, load_glb_file(&path, &AxisConvention::ENGINE).unwrap());
}

#[test]
fn a_glb_rewritten_while_it_is_read_shows_at_the_next_ask() {
    let d = dir("glb_race");
    let path = d.join("m.glb");
    write_model(&path, "tank");
    let axes = AxisConvention::ENGINE;
    let old = get_or_decode(models(), model_key(&path, &axes), &path, |_| {
        let model = load_glb_file(&path, &axes);
        write_model(&path, "a_much_longer_name");
        model
    })
    .unwrap();
    assert_eq!(old.value.name, "tank");
    assert_eq!(
        load_glb_file_cached(&path, &axes).unwrap().name,
        "a_much_longer_name"
    );
}

#[test]
fn models_that_name_one_png_decode_it_once_and_share_it() {
    let d = dir("states");
    let paths = write_states(&d, &STATES);
    std::fs::write(d.join("skin.png"), png(4, [200, 10, 10])).unwrap();
    let load = |p: &PathBuf| load_glb_file_cached(p, &AxisConvention::ENGINE).unwrap();
    let before = decode_stats();
    let first: Vec<_> = paths.iter().map(load).collect();
    let after = decode_stats();
    assert_eq!(after.files - before.files, 5);
    assert_eq!(after.images - before.images, 1, "one PNG, one decode");
    for (model, path) in first.iter().zip(&paths) {
        assert!(Arc::ptr_eq(&texture_of(model), &texture_of(&first[0])));
        let plain = load_glb_file(path, &AxisConvention::ENGINE).unwrap();
        assert_eq!(**model, plain, "shared or not, the model is the same");
    }
    // The PNG changes: every model that names it loads the new one, again decoded once.
    std::fs::write(d.join("skin.png"), png(8, [10, 10, 200])).unwrap();
    let before = decode_stats();
    let second: Vec<_> = paths.iter().map(load).collect();
    assert_eq!(decode_stats().images - before.images, 1);
    for model in &second {
        assert_eq!(texture_of(model).width(), 8);
        assert!(Arc::ptr_eq(&texture_of(model), &texture_of(&second[0])));
    }
}

#[test]
fn threads_loading_models_that_share_a_png_do_not_lock_each_other_out() {
    let d = dir("shared_threads");
    let paths = write_states(&d, &STATES);
    std::fs::write(d.join("skin.png"), png(4, [200, 10, 10])).unwrap();
    let barrier = Arc::new(Barrier::new(10));
    let (send, receive) = std::sync::mpsc::channel();
    for i in 0..10 {
        let (paths, barrier, send) = (paths.clone(), barrier.clone(), send.clone());
        std::thread::spawn(move || {
            let before = decode_stats();
            barrier.wait();
            // Each thread from another file on, and the stats beside it: every lock is asked for in turn.
            let models: Vec<_> = (0..5)
                .map(|k| {
                    cache_stats();
                    load_glb_file_cached(&paths[(i + k) % 5], &AxisConvention::ENGINE).unwrap()
                })
                .collect();
            let after = decode_stats();
            let work = (after.files - before.files, after.images - before.images);
            send.send((texture_of(&models[0]), work)).unwrap();
        });
    }
    // A deadlock is a failed test, not a hanging one.
    let results: Vec<_> = (0..10)
        .map(|_| {
            receive
                .recv_timeout(std::time::Duration::from_secs(60))
                .expect("a thread never came back: a deadlock")
        })
        .collect();
    assert_eq!(results.iter().map(|r| r.1.0).sum::<u64>(), 5, "five models");
    assert_eq!(results.iter().map(|r| r.1.1).sum::<u64>(), 1, "one PNG");
    assert!(results.iter().all(|r| Arc::ptr_eq(&r.0, &results[0].0)));
}

#[test]
fn a_png_that_fails_or_panics_is_tried_again() {
    let d = dir("png_errors");
    let path = write_states(&d, &["tank"]).remove(0);
    let axes = AxisConvention::ENGINE;
    // Missing, then rubbish: the error of an uncached load, word for word.
    let same_error = || {
        let cached = load_glb_file_cached(&path, &axes).unwrap_err();
        let plain = load_glb_file(&path, &axes).unwrap_err();
        assert_eq!(cached.to_string(), plain.to_string());
        cached
    };
    assert!(matches!(same_error(), GlbError::Io(_)));
    std::fs::write(d.join("skin.png"), b"not a png").unwrap();
    assert!(matches!(same_error(), GlbError::Unsupported(_)));
    // A panic in the PNG's decode happens under both locks, the model's and the PNG's.
    let caught = std::panic::catch_unwind(|| {
        let _ = cached_model(&path, &axes, |_| panic!("decode went wrong"));
    });
    assert!(caught.is_err());
    std::fs::write(d.join("skin.png"), png(4, [1, 2, 3])).unwrap();
    let model = load_glb_file_cached(&path, &axes).unwrap();
    assert_eq!(texture_of(&model).width(), 4);
}

#[test]
fn the_stats_count_models_meshes_and_textures() {
    let d = dir("stats");
    let path = d.join("m.glb");
    std::fs::write(&path, writer::write(&scene("tank", Some("skin.png")))).unwrap();
    std::fs::write(d.join("skin.png"), png(4, [1, 2, 3])).unwrap();
    let model = load_glb_file_cached(&path, &AxisConvention::ENGINE).unwrap();
    let stats = cache_stats();
    assert!(stats.models >= 1 && stats.images >= 1, "{stats:?}");
    // The process-wide stats include other tests' files, so only a floor is stated: this model's
    // 4 vertices, 6 indices and its 4 x 2 texel image.
    assert!(stats.texture_bytes >= 4 * 2 * 4, "{stats:?}");
    assert!(
        stats.mesh_bytes >= 4 * std::mem::size_of::<crate::mesh::Vertex>() + 6 * 4,
        "{stats:?}"
    );
    drop(model);
}
