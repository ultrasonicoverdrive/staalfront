//! The soft smoke (WP11.11f), CPU side: the layouts the shader reads, the camera numbers it is given, the
//! flipbook and its loader, the copies in the shader. The pixels, the one draw call, the soft edge and the
//! sample count are in `tests/smoke_gpu.rs`; the pool's part in `effects.rs`; the game's use in `sf_game`.

use super::*;
use crate::camera::{Camera, CameraConfig, DVec2};
use sf_data::smoke_look::SmokeLook;

fn look() -> SmokeLook {
    SmokeLook::embedded()
}

fn book() -> Flipbook {
    Flipbook::placeholder(&look().placeholder)
}

#[test]
fn an_instance_is_three_vec4_and_the_params_seven() {
    assert_eq!(std::mem::size_of::<SmokeInstance>(), 48);
    assert_eq!(std::mem::size_of::<SmokeParams>(), 112);
    // The vertex layout reads exactly the three vec4.
    assert_eq!(SMOKE_ATTRS.len(), 3);
    assert_eq!(SMOKE_ATTRS[2].offset, 32);
}

/// The text of a WGSL `struct name { ... };` item.
fn struct_text<'a>(wgsl: &'a str, name: &str) -> &'a str {
    let at = wgsl
        .find(&format!("struct {name} {{"))
        .unwrap_or_else(|| panic!("struct {name}"));
    let end = wgsl[at..].find("};").unwrap();
    &wgsl[at..at + end + 2]
}

fn plain(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn fn_text<'a>(wgsl: &'a str, name: &str) -> &'a str {
    let at = wgsl
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("fn {name}"));
    let end = wgsl[at..].find("\n}").unwrap();
    &wgsl[at..at + end + 2]
}

#[test]
fn the_copies_in_the_smoke_shader_are_the_ones_of_the_terrain_the_decals_and_the_scene() {
    let terrain = &plain(include_str!("../../../../assets/shaders/terrain.wgsl"));
    let scene = &plain(include_str!("../../../../assets/shaders/scene.wgsl"));
    let decal = &plain(include_str!("../../../../assets/shaders/decal.wgsl"));
    let smoke = &plain(SMOKE_SHADER);
    assert_eq!(
        struct_text(smoke, "Globals"),
        struct_text(terrain, "Globals")
    );
    assert_eq!(struct_text(smoke, "Globals"), struct_text(decal, "Globals"));
    let members = |text: &str| -> Vec<String> {
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("//"))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(
        members(struct_text(smoke, "Globals")),
        members(struct_text(scene, "Globals"))
    );
    assert_eq!(
        fn_text(smoke, "sun_visibility"),
        fn_text(terrain, "sun_visibility")
    );
    assert_eq!(
        fn_text(smoke, "sun_visibility"),
        fn_text(scene, "sun_visibility")
    );
    // The bindings the pipeline layouts give.
    for line in [
        "@group(0) @binding(0) var<uniform> globals: Globals;",
        "@group(0) @binding(1) var sun_shadow_map: texture_depth_2d;",
        "@group(0) @binding(2) var sun_shadow_sampler: sampler_comparison;",
        "@group(1) @binding(0) var<uniform> params: SmokeParams;",
        "@group(1) @binding(1) var flipbook: texture_2d<f32>;",
        "@group(1) @binding(2) var flipbook_sampler: sampler;",
        "@group(2) @binding(0) var scene_depth: DEPTH_TEXTURE_TYPE;",
    ] {
        assert!(smoke.contains(line), "{line}");
    }
}

#[test]
fn the_shader_has_one_depth_type_for_each_sample_count() {
    assert!(SMOKE_SHADER.contains(DEPTH_TOKEN));
    let one = shader_source(false);
    let four = shader_source(true);
    assert!(!one.contains(DEPTH_TOKEN) && !four.contains(DEPTH_TOKEN));
    assert!(one.contains("var scene_depth: texture_depth_2d;"));
    assert!(four.contains("var scene_depth: texture_depth_multisampled_2d;"));
    assert_eq!(
        one.replace("texture_depth_2d;", "T;")
            .replace("T;", "texture_depth_2d;"),
        one
    );
}

#[test]
fn the_params_struct_of_the_shader_is_the_seven_vec4_of_the_cpu() {
    let text = plain(SMOKE_SHADER);
    let members: Vec<&str> = struct_text(&text, "SmokeParams")
        .lines()
        .map(str::trim)
        .filter(|l| l.ends_with(": vec4<f32>,"))
        .collect();
    let names: Vec<&str> = members
        .iter()
        .map(|l| l.split(':').next().unwrap())
        .collect();
    assert_eq!(
        names,
        ["right", "up", "forward", "depth", "light", "flip", "extra"]
    );
}

fn camera() -> Camera {
    let cfg = CameraConfig {
        map_size: DVec2::new(64.0, 64.0),
        far_margin: 0.25,
        ..CameraConfig::default()
    };
    let mut c = Camera::new(cfg, 640, 360);
    c.set_zoom(0.3);
    c.set_focus(DVec2::new(32.0, 32.0));
    c
}

fn ndc(m: Mat4, p: Vec3) -> Vec3 {
    let c = m * p.extend(1.0);
    c.truncate() / c.w
}

#[test]
fn the_camera_axes_are_the_screen_axes() {
    let m = camera().view_proj();
    let (right, up, forward) = camera_axes(m);
    for v in [right, up, forward] {
        assert!((v.length() - 1.0).abs() < 1e-5, "{v}");
    }
    assert!(right.dot(up).abs() < 1e-4 && right.dot(forward).abs() < 1e-4);
    let p = Vec3::new(32.0, 0.0, 32.0);
    let at = ndc(m, p);
    // A metre to the right of the point is to the right on the screen; a metre up is up; the same
    // distance along the view axis changes neither.
    assert!(ndc(m, p + right).x > at.x + 0.001);
    assert!((ndc(m, p + right).y - at.y).abs() < 1e-3);
    assert!(ndc(m, p + up).y > at.y + 0.001);
    assert!((ndc(m, p + up).x - at.x).abs() < 1e-3);
    // The way it looks: the point moves away (a greater view depth).
    let w = |q: Vec3| (m * q.extend(1.0)).w;
    assert!(w(p + forward) > w(p) + 0.5);
}

#[test]
fn the_depth_terms_turn_a_depth_buffer_value_into_a_view_depth() {
    let m = camera().view_proj();
    let (a, b) = depth_terms(m);
    for p in [
        Vec3::new(32.0, 0.0, 32.0),
        Vec3::new(20.0, 3.0, 40.0),
        Vec3::new(45.0, 10.0, 25.0),
    ] {
        let c = m * p.extend(1.0);
        let z = c.z / c.w;
        let w = b / (z - a);
        assert!((w - c.w).abs() < c.w * 1e-3, "{p}: {w} against {}", c.w);
    }
    // The far plane's value of 1 is a depth, the far distance, and finite: the shader divides by it.
    assert!(b / (1.0 - a) > 50.0);
}

#[test]
fn the_frames_run_over_the_life_and_the_angle_turns() {
    assert_eq!(frame_of(0.0, 16), 0.0);
    assert_eq!(frame_of(1.0, 16), 15.0);
    assert_eq!(frame_of(0.5, 16), 7.5);
    assert_eq!(frame_of(2.0, 16), 15.0);
    assert_eq!(frame_of(0.5, 1), 0.0);
    assert_eq!(angle_of(0.0, 0.0, 0.3), 0.0);
    assert!((angle_of(0.5, 2.0, 0.3) - (std::f32::consts::PI + 0.6)).abs() < 1e-6);
}

#[test]
fn the_params_carry_the_look() {
    let l = look();
    let b = book();
    let p = SmokeParams::new(camera().view_proj(), &l, b.shape());
    assert_eq!(p.depth[2], 1.2);
    assert_eq!(p.depth[3], 0.6);
    assert_eq!(p.light, [1.0, 1.0, 0.45, 0.35]);
    assert_eq!(p.flip, [4.0, 4.0, 16.0, 1.0]);
    assert_eq!(p.extra, [1.0, 1.0 / 256.0, 1.0 / 256.0, 0.0]);
    assert_eq!(p.right[3], 0.0);
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[test]
fn the_placeholder_flipbook_is_the_same_everywhere_and_is_a_flipbook() {
    let b = book();
    b.check().unwrap();
    assert_eq!(
        (b.width, b.height, b.cols, b.rows, b.frames),
        (256, 256, 4, 4, 16)
    );
    assert_eq!(b.rgba.len(), 256 * 256 * 4);
    // Drawn with integer hashes, + - * / and sqrt only, so every machine has the same bytes.
    assert_eq!(fnv(&b.rgba), 0xbd261747ecebbdbb, "the picture's hash");
    assert_eq!(b.rgba, book().rgba);
    // Every frame: the edge of the frame is empty (alpha 0, the neutral normal), so frames do not bleed
    // into their neighbours; the middle has density; later frames are thinner than the first.
    let frame_px = 64usize;
    let at = |frame: usize, x: usize, y: usize| {
        let (col, row) = (frame % 4, frame / 4);
        let i = ((row * frame_px + y) * 256 + col * frame_px + x) * 4;
        [b.rgba[i], b.rgba[i + 1], b.rgba[i + 2], b.rgba[i + 3]]
    };
    let mut centre_alpha = Vec::new();
    for f in 0..16 {
        for k in 0..frame_px {
            for (x, y) in [(k, 0), (k, frame_px - 1), (0, k), (frame_px - 1, k)] {
                assert_eq!(at(f, x, y), [128, 128, 255, 0], "frame {f} edge ({x}, {y})");
            }
        }
        centre_alpha.push(at(f, 32, 32)[3]);
        assert!(at(f, 32, 32)[3] > 60, "frame {f} has a body");
    }
    assert!(
        centre_alpha[15] < centre_alpha[0],
        "it thins out: {centre_alpha:?}"
    );
}

#[test]
fn the_baked_normals_look_out_of_the_card_and_tilt_with_the_surface() {
    let b = book();
    let frame_px = 64usize;
    let at = |x: usize, y: usize| {
        let i = (y * 256 + x) * 4;
        let dec = |c: u8| f32::from(c) / 255.0 * 2.0 - 1.0;
        (
            dec(b.rgba[i]),
            dec(b.rgba[i + 1]),
            dec(b.rgba[i + 2]),
            b.rgba[i + 3],
        )
    };
    // In the last third of the way from the middle to the rim of frame 0 (where there is still density) the
    // surface falls away, so the normal tilts outwards: right of the middle, x > 0; above it, y > 0 (the picture's
    // rows run down); and it always has a positive z.
    let mid = frame_px / 2;
    for (dx, dy, sx, sy) in [
        (12i32, 0i32, 1.0f32, 0.0f32),
        (-12, 0, -1.0, 0.0),
        (0, -12, 0.0, 1.0),
        (0, 12, 0.0, -1.0),
    ] {
        let (nx, ny, nz, a) = at((mid as i32 + dx) as usize, (mid as i32 + dy) as usize);
        assert!(a > 0, "density at ({dx}, {dy})");
        assert!(nz > 0.0, "z at ({dx}, {dy}) = {nz}");
        assert!(
            nx * sx + ny * sy > 0.0,
            "the normal at ({dx}, {dy}) leans out: ({nx:.2}, {ny:.2})"
        );
        assert!((nx * nx + ny * ny + nz * nz - 1.0).abs() < 0.12);
    }
}

/// A flipbook file as `tools/sf_fx_gen` writes it, with `grid` x `grid` frames of `px`.
fn files(grid: u32, px: u32) -> (Vec<u8>, String) {
    let size = grid * px;
    let rgba: Vec<u8> = (0..size * size * 4).map(|i| (i % 251) as u8).collect();
    let png = crate::texture::encode_png(size, size, &rgba);
    let manifest = format!(
        "(decal_atlas: (file: \"g.png\", size: (8, 8), padding: 4, entries: []), flipbooks: [\
         (name: \"dust_puff\", kind: Dust, file: \"d.png\", size: (999, 999), frame_px: 96, grid: (8, 8), frames: 64, frame_ms: 80, world_mm: (5000, 5000)), \
         (name: \"smoke_puff\", kind: Smoke, file: \"s.png\", size: ({size}, {size}), frame_px: {px}, grid: ({grid}, {grid}), frames: {}, frame_ms: 100, world_mm: (4000, 4000))])",
        grid * grid
    );
    (png, manifest)
}

#[test]
fn the_manifest_of_the_effect_generator_is_read() {
    let (png, manifest) = files(4, 16);
    let b = Flipbook::from_parts(&png, &manifest, "smoke_puff").unwrap();
    assert_eq!(
        (b.width, b.height, b.cols, b.rows, b.frames),
        (64, 64, 4, 4, 16)
    );
    assert_eq!(b.rgba.len(), 64 * 64 * 4);
    // The right entry is found by name: the other one does not match the picture.
    assert!(Flipbook::from_parts(&png, &manifest, "dust_puff").is_err());
}

#[test]
fn a_manifest_that_does_not_fit_the_picture_is_refused_with_the_reason() {
    let (png, manifest) = files(4, 16);
    let err = |m: String| Flipbook::from_parts(&png, &m, "smoke_puff").unwrap_err();
    assert!(err(manifest.replace("size: (64, 64)", "size: (65, 64)")).contains("manifest says 65"));
    assert!(err(manifest.replace("frame_px: 16", "frame_px: 15")).contains("grid"));
    assert!(err(manifest.replace("frames: 16", "frames: 17")).contains("do not fit"));
    assert!(err(manifest.replace("frames: 16", "frames: 0")).contains("do not fit"));
    assert!(
        err(manifest.replace("smoke_puff\", kind", "nope\", kind")).contains("no flipbook named")
    );
    assert!(err("not ron".to_owned()).contains("manifest"));
    assert!(
        Flipbook::from_parts(b"not a png", &manifest, "smoke_puff")
            .unwrap_err()
            .contains("png")
    );
}

#[test]
fn load_falls_back_to_the_placeholder_and_says_why() {
    let l = look();
    let nowhere = std::path::Path::new("definitely/not/here");
    let (b, why) = Flipbook::load(&l, nowhere);
    assert_eq!(b.rgba, book().rgba);
    assert!(why.unwrap().contains("smoke_puff.png"));
    // No file named: the placeholder without a reason.
    let none = SmokeLook::parse(&sf_data::smoke_look::EMBEDDED_SMOKE_LOOK.replacen(
        "Some((png: \"fx/smoke_puff.png\", manifest: \"fx/fx_manifest.ron\", flipbook: \"smoke_puff\"))",
        "None",
        1,
    ))
    .unwrap();
    let (b, why) = Flipbook::load(&none, nowhere);
    assert_eq!(b.rgba, book().rgba);
    assert!(why.is_none());
    // A real file pair under a folder is read.
    let dir = std::env::temp_dir().join(format!("sf_smoke_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("fx")).unwrap();
    let (png, manifest) = files(4, 16);
    std::fs::write(dir.join("fx/smoke_puff.png"), png).unwrap();
    std::fs::write(dir.join("fx/fx_manifest.ron"), manifest).unwrap();
    let (b, why) = Flipbook::load(&l, &dir);
    std::fs::remove_dir_all(&dir).ok();
    assert!(why.is_none(), "{why:?}");
    assert_eq!((b.width, b.frames), (64, 16));
}

fn test_view_proj() -> Mat4 {
    Mat4::from_rows(Vec4::X, Vec4::Y, Vec4::Z, Vec4::Z)
}

fn puff_at(pos: [f32; 3], seed: f32) -> SmokeInstance {
    SmokeInstance {
        position_size: [pos[0], pos[1], pos[2], 2.0],
        tint: [1.0, 1.0, 1.0, 1.0],
        anim: [0.0, 0.0, seed, 0.0],
    }
}

#[test]
fn puffs_are_sorted_far_to_near() {
    let vp = test_view_proj();
    let row = vp.row(3);
    let mut puffs = vec![
        puff_at([0.0, 0.0, 5.0], 1.0),
        puff_at([0.0, 0.0, 20.0], 2.0),
        puff_at([0.0, 0.0, 2.0], 3.0),
        puff_at([0.0, 0.0, 15.0], 4.0),
        puff_at([0.0, 0.0, 8.0], 5.0),
    ];
    let mut scratch = SortScratch::default();
    sort_back_to_front(&mut puffs, vp, &mut scratch);
    let ws: Vec<f32> = puffs
        .iter()
        .map(|p| {
            let v = Vec3::new(p.position_size[0], p.position_size[1], p.position_size[2]);
            row.dot(v.extend(1.0))
        })
        .collect();
    for pair in ws.windows(2) {
        assert!(pair[0] >= pair[1], "not far to near: {ws:?}");
    }
}

#[test]
fn puffs_at_equal_depth_keep_their_order() {
    let vp = test_view_proj();
    // Mix far/near puffs in with 40 equal-depth puffs so an unstable sort without a tie-break
    // scrambles the z=10 group during partitioning.
    let mut puffs = Vec::with_capacity(48);
    for i in 0..40 {
        if i % 5 == 0 {
            puffs.push(puff_at(
                [0.0, 0.0, if i % 10 == 0 { 5.0 } else { 15.0 }],
                100.0 + i as f32,
            ));
        }
        let x = (i as f32) - 20.0;
        puffs.push(puff_at([x, 0.0, 10.0], (i + 1) as f32));
    }
    let expected: Vec<f32> = (1..=40).map(|i| i as f32).collect();
    let mut scratch = SortScratch::default();
    sort_back_to_front(&mut puffs, vp, &mut scratch);
    let mid_seeds: Vec<f32> = puffs
        .iter()
        .filter(|p| p.position_size[2] == 10.0)
        .map(|p| p.anim[2])
        .collect();
    assert_eq!(mid_seeds, expected);
    sort_back_to_front(&mut puffs, vp, &mut scratch);
    let mid_seeds2: Vec<f32> = puffs
        .iter()
        .filter(|p| p.position_size[2] == 10.0)
        .map(|p| p.anim[2])
        .collect();
    assert_eq!(mid_seeds2, expected);
}

#[test]
fn sorting_does_not_allocate_after_the_first_frame() {
    let vp = test_view_proj();
    let mut puffs = vec![
        puff_at([0.0, 0.0, 5.0], 1.0),
        puff_at([0.0, 0.0, 12.0], 2.0),
        puff_at([0.0, 0.0, 8.0], 3.0),
    ];
    let mut scratch = SortScratch::default();
    sort_back_to_front(&mut puffs, vp, &mut scratch);
    let keys_cap = scratch.keys.capacity();
    let keys_ptr = scratch.keys.as_ptr();
    let out_cap = scratch.out.capacity();
    let out_ptr = scratch.out.as_ptr();
    let puffs_cap = puffs.capacity();
    let puffs_ptr = puffs.as_ptr();

    sort_back_to_front(&mut puffs, vp, &mut scratch);
    assert_eq!(scratch.keys.capacity(), keys_cap);
    assert_eq!(scratch.keys.as_ptr(), keys_ptr);
    // puffs and out were swapped, so out now holds the old puffs buffer
    assert_eq!(scratch.out.capacity(), puffs_cap);
    assert_eq!(scratch.out.as_ptr(), puffs_ptr);
    assert_eq!(puffs.capacity(), out_cap);
    assert_eq!(puffs.as_ptr(), out_ptr);

    let mut nan_puffs = vec![
        puff_at([0.0, 0.0, 5.0], 1.0),
        puff_at([f32::NAN, 0.0, 10.0], 2.0),
    ];
    sort_back_to_front(&mut nan_puffs, vp, &mut scratch);

    // Growing from 3 to 10 puffs reserves enough capacity in one step and stays stable afterwards.
    let mut bigger: Vec<SmokeInstance> = (0..10)
        .map(|i| puff_at([0.0, 0.0, (10 - i) as f32], i as f32))
        .collect();
    sort_back_to_front(&mut bigger, vp, &mut scratch);
    assert!(scratch.keys.capacity() >= 10);
    assert!(bigger.capacity() >= 10);
    let bigger_keys_ptr = scratch.keys.as_ptr();
    let bigger_out_ptr = scratch.out.as_ptr();
    let bigger_puffs_ptr = bigger.as_ptr();
    sort_back_to_front(&mut bigger, vp, &mut scratch);
    assert_eq!(scratch.keys.as_ptr(), bigger_keys_ptr);
    assert_eq!(scratch.out.as_ptr(), bigger_puffs_ptr);
    assert_eq!(bigger.as_ptr(), bigger_out_ptr);
}
