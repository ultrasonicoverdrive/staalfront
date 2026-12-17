//! The detail image of the painter (WP11.11h): normal x y, roughness and metal per texel, written next to the
//! base-colour image and named by the material's `normalTexture`. Proven on one v6 heavy tank
//! (`meridian_heavy_tank`), as a test asset only: `assets/source/vehicles_rust/meridian_heavy_tank_v6_detail.glb`
//! is **not** a game model and no role names it; the shipped `assets/set_v6/*.glb` are not touched (a test below
//! compares the painter's base files with the shipped ones, byte for byte).
//!
//! Regenerate the test asset with `SF_UPDATE_DETAIL=1 cargo test -p sf_model_gen --test paint_detail`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use sf_model_gen::paint::detail::{DetailLayers, normal_bytes};
use sf_model_gen::paint::{Config, DetailPainted, paint_named_with_detail};
use sf_model_gen::units::Style;
use sf_model_gen::v6::heavy_tank;
use sf_render::glb::{self, AxisConvention};

const STEM: &str = "meridian_heavy_tank";
const TEST_ASSET: &str = "meridian_heavy_tank_v6_detail.glb";

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn config() -> Config {
    Config::shipped().for_model(STEM).with_vehicle_look(
        STEM,
        sf_model_gen::v6::kit::config::VehicleConfig::shipped().paint,
    )
}

/// The painted tank with its detail image, shared by the tests (a run takes seconds).
fn detail() -> &'static DetailPainted {
    static D: OnceLock<DetailPainted> = OnceLock::new();
    D.get_or_init(|| {
        let model = heavy_tank::model(Style::Round);
        paint_named_with_detail(&model, &config(), &DetailLayers::shipped(), STEM)
    })
}

fn texel(d: &DetailPainted, i: usize) -> [u8; 4] {
    [
        d.rgba[i * 4],
        d.rgba[i * 4 + 1],
        d.rgba[i * 4 + 2],
        d.rgba[i * 4 + 3],
    ]
}

#[test]
fn the_base_files_are_the_shipped_ones_byte_for_byte() {
    // The detail run changes no byte of the base-colour image or of the GLB without the detail image:
    // equal to a plain `paint_named` and to the committed set_v6 file.
    let d = detail();
    let plain = heavy_tank::vehicle(Style::Round).painted;
    assert!(d.base.png == plain.png && d.base.glb == plain.glb);
    let shipped = std::fs::read(root().join("assets/set_v6/meridian_heavy_tank.glb")).unwrap();
    assert!(
        d.base.glb == shipped,
        "the base GLB equals assets/set_v6/meridian_heavy_tank.glb"
    );
    // And the GLB with the detail image is a different file that still holds the same base image.
    assert!(d.glb != d.base.glb && d.glb.len() > d.base.glb.len());
}

#[test]
fn the_glb_has_the_detail_image_as_the_normal_texture_under_the_convention_name() {
    let d = detail();
    // The JSON chunk is text.
    let json_len = u32::from_le_bytes(d.glb[12..16].try_into().unwrap()) as usize;
    let json = std::str::from_utf8(&d.glb[20..20 + json_len]).unwrap();
    assert!(
        json.contains("\"normalTexture\":{\"index\":1}"),
        "{json:.400}"
    );
    assert!(json.contains("\"name\":\"sf_detail_meridian_heavy_tank\""));
    assert!(json.contains("\"baseColorTexture\":{\"index\":0}"));
    assert_eq!(json.matches("\"source\"").count(), 2, "two textures");
    // An engine without detail support (this branch) loads it and ignores the image: a model with the second
    // image is still a model. (With support, `sf_render` reads it as `MeshData::detail`; the engine PR of
    // WP11.11h has the test of that on this very file, run with `--ignored`.)
    let model = glb::load_glb(&d.glb, &AxisConvention::ENGINE).expect("the engine loads it");
    let base = glb::load_glb(&d.base.glb, &AxisConvention::ENGINE).unwrap();
    assert_eq!(model.levels.len(), base.levels.len());
    for (a, b) in model.levels.iter().zip(&base.levels) {
        for (pa, pb) in a.parts.iter().zip(&b.parts) {
            assert!(
                pa.mesh.texture == pb.mesh.texture && pa.mesh.texture.is_some()
                    || pa.mesh.texture.is_none()
            );
            assert_eq!(pa.mesh.vertices.len(), pb.mesh.vertices.len());
        }
    }
}

#[test]
fn the_detail_image_says_what_the_roles_say() {
    let d = detail();
    let n = d.rgba.len() / 4;
    assert_eq!(n, 512 * 512);
    let (mut bare, mut rubberish, mut paintish, mut bumpy) = (0usize, 0usize, 0usize, 0usize);
    let mut covered = 0usize;
    for i in 0..n {
        let [r, g, b, a] = texel(d, i);
        if [r, g, b, a] == [128, 128, 204, 0] {
            continue; // outside every chart: flat, the outside roughness, no metal
        }
        covered += 1;
        if a > 200 {
            bare += 1;
        }
        if b > 220 {
            rubberish += 1;
        }
        if a < 30 && (150..210).contains(&b) {
            paintish += 1;
        }
        if r.abs_diff(128) > 12 || g.abs_diff(128) > 12 {
            bumpy += 1;
        }
    }
    println!(
        "covered {covered}, bare {bare}, rubber-rough {rubberish}, paint-like {paintish}, bumpy {bumpy}"
    );
    assert!(covered > n / 4, "{covered}");
    // The tank is mostly paint (the biggest class), with some bare metal (the running gear, the barrel, the chips) and rubber.
    assert!(
        paintish > bare && paintish > rubberish,
        "paint is the biggest share: {paintish} against bare {bare}, rubber {rubberish}"
    );
    assert!(
        bare > covered / 50 && bare < covered / 2,
        "bare metal {bare}"
    );
    assert!(rubberish > covered / 100, "rubber {rubberish}");
    // The rivets, welds, link gaps and grain give the normal something to say, on a part of the texels.
    assert!(
        bumpy > covered / 50 && bumpy < covered * 9 / 10,
        "bumpy {bumpy}"
    );
}

#[test]
fn the_hidden_patch_and_the_flat_default_are_neutral() {
    let d = detail();
    let s = 512usize;
    let hp = Config::shipped().hidden_patch as usize;
    for y in s - hp..s {
        for x in s - hp..s {
            assert_eq!(texel(d, y * s + x), [128, 128, 204, 0]);
        }
    }
}

#[test]
fn the_normal_leans_with_the_height_as_the_engine_reads_it() {
    // x to the right, y up in the picture: a texel with higher ground to its left leans right (R > 128), one with
    // higher ground above it leans down (G < 128). The engine pins the same convention in
    // `sf_render::tests::surface_gpu` (a bump is brighter on the side the sun is on).
    let right = normal_bytes(3000, 0, 0, 0, 50_000, 4000);
    assert!(right[0] > 128 && right[1] == 128, "{right:?}");
    let down = normal_bytes(0, 0, 3000, 0, 50_000, 4000);
    assert!(down[1] < 128 && down[0] == 128, "{down:?}");
}

#[test]
fn the_run_is_deterministic_and_pinned() {
    let d = detail();
    let model = heavy_tank::model(Style::Round);
    let again = paint_named_with_detail(&model, &config(), &DetailLayers::shipped(), STEM);
    assert!(again.png == d.png && again.glb == d.glb);
    println!(
        "detail png {} bytes fnv {:016x}, glb {} bytes fnv {:016x}",
        d.png.len(),
        fnv1a(&d.png),
        d.glb.len(),
        fnv1a(&d.glb)
    );
    assert_eq!(
        (d.png.len(), fnv1a(&d.png), d.glb.len(), fnv1a(&d.glb)),
        PINNED
    );
}

/// The detail image has the same bytes on one thread as on eight (and as the shared run's, on the machine's count).
#[test]
fn the_detail_image_does_not_depend_on_the_thread_count() {
    let model = heavy_tank::model(Style::Round);
    let on = |n| {
        sf_model_gen::paint::detail_rgba_on_threads(
            &model,
            &config(),
            &DetailLayers::shipped(),
            STEM,
            n,
        )
    };
    let one = on(1);
    assert!(one == on(8), "one thread against eight");
    assert!(one == on(3), "one thread against three");
    assert!(one == detail().rgba, "one thread against the shared run");
}

/// `(detail PNG length, its FNV-1a 64, detail GLB length, its FNV-1a 64)`.
/// Moved with the WP11.12j2 fix round (the heavy tank lost two deck stripes; with them back the old pin
/// 322_778 / 0xb46c_8cbc_69b2_c5de / 1_107_112 / 0x8723_fff8_545a_db57 returns, measured 17-12-2026).
const PINNED: (usize, u64, usize, u64) = (
    318_488,
    0x5d44_d2dd_fa9e_9dea,
    1_099_796,
    0x2b77_5031_880d_116e,
);

#[test]
fn the_committed_test_asset_is_a_fresh_run() {
    let path = root().join("assets/source/vehicles_rust").join(TEST_ASSET);
    let d = detail();
    if std::env::var_os("SF_UPDATE_DETAIL").is_some_and(|v| v == "1") {
        std::fs::write(&path, &d.glb).unwrap();
        return;
    }
    let committed = std::fs::read(&path).expect("SF_UPDATE_DETAIL=1 makes it");
    assert!(committed == d.glb, "{TEST_ASSET} differs from a fresh run");
}
