//! WP11.11b: the light on the GPU. The hemisphere ambient (a face looking up gets the sky, one
//! looking down the ground, one sideways the mean) against `Lighting::lit`, the flat ambient of the
//! default light, and the muted team colour: applied to what the world draws with the player colour,
//! not to the strategic icons and not to the UI.
//!
//! Same adapter rules as `screenshot.rs`: a software adapter is preferred (DX12 WARP on Windows,
//! lavapipe elsewhere); no adapter is a failure, on CI a missing software adapter is not masked. One
//! headless renderer at a time in a thread (a second one waits for the first forever).

use std::path::PathBuf;

use sf_data::map::Map;
use sf_render::camera::DVec2;
use sf_render::glam::{Mat4, Vec3};
use sf_render::grade::linear_to_srgb8;
use sf_render::icons::{IconConfig, IconId, IconInstance};
use sf_render::image::Rgba8;
use sf_render::scene::{Lighting, MeshKind, SceneObject};
use sf_render::{Camera, CameraConfig, GpuOptions, OverlayFrame, Renderer};

const W: u32 = 320;
const H: u32 = 180;

fn renderer(w: u32, h: u32) -> Renderer {
    Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"))
}

/// Which way the plane under test faces, and so where the eye is.
#[derive(Clone, Copy)]
enum Face {
    Up,
    Down,
    Side,
}

impl Face {
    /// The unit normal of the plane (the mesh's own normal is +Y).
    fn normal(self) -> Vec3 {
        match self {
            Face::Up => Vec3::Y,
            Face::Down => Vec3::NEG_Y,
            Face::Side => Vec3::Z,
        }
    }
}

/// The centre pixel of a big plane of this colour facing `face`, seen from straight in front, under
/// `lighting`: the colour that reaches the frame (no grade: the renderer's neutral look).
fn plane_pixel(face: Face, colour: [f32; 3], lighting: Lighting) -> [u8; 3] {
    let turn = match face {
        Face::Up => Mat4::IDENTITY,
        Face::Down => Mat4::from_rotation_x(std::f32::consts::PI),
        Face::Side => Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2),
    };
    let n = face.normal();
    let eye = n * 4.0;
    let up = if matches!(face, Face::Side) {
        Vec3::Y
    } else {
        Vec3::NEG_Z
    };
    let view = sf_render::glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, up);
    let proj = sf_render::glam::camera::rh::proj::directx::perspective(
        30_f32.to_radians(),
        64.0 / 48.0,
        0.1,
        50.0,
    );
    let mut r = renderer(64, 48);
    r.set_lighting(lighting);
    r.set_view_proj(proj * view);
    r.set_scene(&[SceneObject {
        mesh: MeshKind::Plane,
        transform: turn * Mat4::from_scale(Vec3::new(20.0, 1.0, 20.0)),
        color: colour,
    }]);
    let img = r.render_to_image().expect("render");
    let p = img.pixel(32, 24);
    [p[0], p[1], p[2]]
}

fn near(got: [u8; 3], want: [u8; 3], by: u8, what: &str) {
    for i in 0..3 {
        assert!(
            got[i].abs_diff(want[i]) <= by,
            "{what}: got {got:?}, wanted {want:?} (within {by})"
        );
    }
}

/// A light of an ambient only: sky (0.8, 0.4, 0.2), ground (0.2, 0.4, 0.8), no sun.
fn ambient_only() -> Lighting {
    Lighting {
        color: Vec3::ZERO,
        ambient: Vec3::new(0.8, 0.4, 0.2),
        ambient_ground: Vec3::new(0.2, 0.4, 0.8),
        ..Lighting::default()
    }
}

/// What `Lighting::lit` (the CPU copy of the shaders' sum) gives for a plane of `colour`.
fn expected(face: Face, colour: [f32; 3], l: &Lighting) -> [u8; 3] {
    let lit = l.lit(face.normal());
    [0, 1, 2].map(|i| linear_to_srgb8(colour[i] * lit[i]))
}

/// The hemisphere: up is the sky, down the ground, sideways the mean of the two. The pixels are
/// pinned as literals (a grey of linear 0.5 times the ambient, sRGB encoded) and agree with the CPU
/// function the readability test uses.
#[test]
fn a_face_looking_up_gets_the_sky_and_one_looking_down_the_ground() {
    let l = ambient_only();
    let grey = [0.5; 3];
    let up = plane_pixel(Face::Up, grey, l);
    near(up, [170, 124, 89], 2, "up: sky (0.8, 0.4, 0.2) x 0.5");
    near(
        up,
        expected(Face::Up, grey, &l),
        2,
        "up against Lighting::lit",
    );
    let down = plane_pixel(Face::Down, grey, l);
    near(
        down,
        [89, 124, 170],
        2,
        "down: ground (0.2, 0.4, 0.8) x 0.5",
    );
    near(
        down,
        expected(Face::Down, grey, &l),
        2,
        "down against Lighting::lit",
    );
    let side = plane_pixel(Face::Side, grey, l);
    near(
        side,
        [137, 124, 137],
        2,
        "sideways: the mean (0.5, 0.4, 0.5) x 0.5",
    );
    near(
        side,
        expected(Face::Side, grey, &l),
        2,
        "side against Lighting::lit",
    );
}

/// The default light has the same colour for the sky and the ground: a face looking down is the
/// flat ambient of before WP11.11b, (0.22, 0.25, 0.30), and the sun lifts only the face looking up.
#[test]
fn the_default_light_is_still_the_flat_ambient() {
    let l = Lighting::default();
    let grey = [0.5; 3];
    // Linear 0.5 x (0.22, 0.25, 0.30) = (0.11, 0.125, 0.15) -> sRGB (93, 99, 108).
    near(
        plane_pixel(Face::Down, grey, l),
        [93, 99, 108],
        2,
        "down, flat ambient",
    );
    let up = plane_pixel(Face::Up, grey, l);
    near(
        up,
        expected(Face::Up, grey, &l),
        2,
        "up against Lighting::lit",
    );
    assert!(up[0] > 150, "the sun lights the top: {up:?}");
}

/// The team colour: the plane's colour is the player colour (a placeholder mesh is all team), so the
/// world mutes it. Pixels pinned for saturation 0.5 and value 0.8 on a red.
#[test]
fn the_team_colour_is_muted_in_the_world() {
    let red = [0.8, 0.1, 0.1];
    let flat = Lighting {
        color: Vec3::ZERO,
        ambient: Vec3::splat(1.0),
        ambient_ground: Vec3::splat(1.0),
        ..Lighting::default()
    };
    // Full strength: the colour as it is, linear (0.8, 0.1, 0.1) -> sRGB (231, 89, 89).
    near(
        plane_pixel(Face::Up, red, flat),
        [231, 89, 89],
        2,
        "full strength",
    );
    // Muted: luminance 0.2126 * 0.8 + 0.7152 * 0.1 + 0.0722 * 0.1 = 0.2488; half way to the grey
    // (0.5244, 0.1744, 0.1744), times 0.8: (0.4195, 0.1395, 0.1395) -> sRGB (173, 104, 104).
    let muted = Lighting {
        team_saturation: 0.5,
        team_value: 0.8,
        ..flat
    };
    near(
        plane_pixel(Face::Up, red, muted),
        [173, 104, 104],
        2,
        "muted",
    );
}

/// An opaque egui rectangle of 40 x 30 points at (20, 20).
fn rect_frame() -> OverlayFrame {
    let ctx = egui::Context::default();
    let input = |time: f64| egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(W as f32, H as f32),
        )),
        time: Some(time),
        ..Default::default()
    };
    let ui = |ui: &mut egui::Ui| {
        egui::Area::new(egui::Id::new("rect"))
            .fixed_pos(egui::pos2(20.0, 20.0))
            .show(ui.ctx(), |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(40.0, 30.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, 0.0, egui::Color32::from_rgb(200, 30, 30));
            });
    };
    let warm_up = ctx.run_ui(input(0.0), ui);
    let out = ctx.run_ui(input(1.0), ui);
    let mut textures_delta = warm_up.textures_delta;
    textures_delta.append(out.textures_delta);
    OverlayFrame {
        jobs: ctx.tessellate(out.shapes, out.pixels_per_point),
        textures_delta,
        pixels_per_point: out.pixels_per_point,
    }
}

/// The mute is for the world only: with and without it the strategic icon and the UI rectangle are
/// the same bytes, and a team-coloured block in the world is not.
#[test]
fn the_mute_does_not_touch_the_icons_or_the_ui() {
    let map =
        Map::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64"))
            .expect("test map");
    let mut cam = Camera::new(
        CameraConfig {
            map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
            far_margin: 0.25,
            ..CameraConfig::default()
        },
        W,
        H,
    );
    cam.set_zoom(0.3);
    cam.set_focus(DVec2::new(32.0, 32.0));
    let icon_rgb = [0.8_f32, 0.1, 0.1];
    let icon = IconInstance::new(
        [32.0, map.height_at(32.0, 32.0) + 2.0, 32.0],
        IconId(0),
        icon_rgb,
        sf_render::icons::Blend::ICONS,
    );
    let block = SceneObject {
        mesh: MeshKind::Cube,
        transform: Mat4::from_translation(Vec3::new(27.0, map.height_at(27.0, 32.0), 32.0))
            * Mat4::from_scale(Vec3::splat(2.5)),
        color: icon_rgb,
    };
    let frame = |lighting: Lighting| -> Rgba8 {
        let mut r = renderer(W, H);
        r.set_scene(&[block]);
        r.set_terrain(&map);
        r.set_view_proj(cam.view_proj());
        r.set_icons(&[icon], IconConfig::default().params(1.0));
        r.set_lighting(lighting);
        r.set_overlay(rect_frame());
        r.render_to_image().expect("render")
    };
    let full = frame(Lighting::default());
    let muted = frame(Lighting {
        team_saturation: 0.3,
        team_value: 0.7,
        ..Lighting::default()
    });
    let want = icon_rgb.map(linear_to_srgb8);
    let mut icon_pixels = 0;
    let mut changed = 0;
    for y in 0..H {
        for x in 0..W {
            let (a, b) = (full.pixel(x, y), muted.pixel(x, y));
            let same = (0..3).all(|i| a[i] == b[i]);
            let in_ui = (24..46).contains(&y) && (24..56).contains(&x);
            if in_ui {
                assert!(same, "UI pixel ({x},{y}) changed with the mute");
            }
            // The icon's own fill colour (the lit block is brighter, so it is not among these).
            if x > 70 && (0..3).all(|i| a[i].abs_diff(want[i]) <= 2) {
                icon_pixels += 1;
                assert!(same, "icon pixel ({x},{y}) changed with the mute");
            }
            if !same {
                changed += 1;
            }
        }
    }
    assert!(icon_pixels > 40, "the icon fill is {icon_pixels} pixels");
    assert!(
        changed > 40,
        "the block in the world changed by {changed} pixels only"
    );
}

/// The terrain shader has its own copy of the hemisphere: ground facing up (nearly all of it) gets the
/// sky. With no sun, a light of sky S and ground G draws the terrain like a light of S and S, and not
/// like one of G and G.
#[test]
fn the_terrain_gets_the_sky_ambient() {
    let map =
        Map::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64"))
            .expect("test map");
    let mut cam = Camera::new(
        CameraConfig {
            map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
            far_margin: 0.25,
            ..CameraConfig::default()
        },
        64,
        48,
    );
    cam.set_zoom(0.2);
    cam.set_focus(DVec2::new(32.0, 32.0));
    let frame = |sky: Vec3, ground: Vec3| -> Rgba8 {
        let mut r = renderer(64, 48);
        r.set_scene(&[]);
        r.set_terrain(&map);
        r.set_view_proj(cam.view_proj());
        r.set_lighting(Lighting {
            color: Vec3::ZERO,
            ambient: sky,
            ambient_ground: ground,
            ..Lighting::default()
        });
        r.render_to_image().expect("render")
    };
    let mean = |im: &Rgba8| -> f64 {
        im.pixels
            .chunks_exact(4)
            .map(|p| f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2]))
            .sum::<f64>()
            / (64.0 * 48.0 * 3.0)
    };
    let (s, g) = (Vec3::new(0.6, 0.6, 0.6), Vec3::new(0.1, 0.1, 0.1));
    let mixed = mean(&frame(s, g));
    let sky_only = mean(&frame(s, s));
    let ground_only = mean(&frame(g, g));
    println!("terrain mean: mixed {mixed:.1}, sky {sky_only:.1}, ground {ground_only:.1}");
    // Slopes tilt a little; the terrain is still lit by the sky almost fully.
    assert!(
        (mixed - sky_only).abs() < 0.1 * (sky_only - ground_only),
        "the terrain is lit by the sky: {mixed} against {sky_only} (ground {ground_only})"
    );
    assert!(sky_only > ground_only + 20.0, "the pictures differ at all");
}

/// Lit window panes (WP11.11r) on the shipped barracks, loaded the way the game loads a building: the glow
/// shows only when the light has one, only on a model drawn at its full light (not one the fog of war dims),
/// only for the finished model (not the scaffolding), and not every pane is lit.
#[test]
fn window_panes_glow_in_a_lit_preset_only_for_a_building_in_sight() {
    use sf_math::render_bridge::metres_to_cells;
    use sf_math::{Facing, Vec2};
    use sf_render::{FrameView, Frustum, Instancer, Motion, Style, UnitId};

    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let config = std::fs::read_to_string(assets.join(sf_render::glb::MODELS_CONFIG)).unwrap();
    // The number of pixels the window glow changes, of a building drawn with light factor `dim`.
    let changed = |file: &str, off: Lighting, on: Lighting, dim: f32, ghost: bool| -> usize {
        let pack = sf_render::glb::load_pack_model(&config, file, IconId(0), &assets, None)
            .expect("barracks");
        let mut inst = Instancer::new(Style::embedded(), (64.0, 64.0));
        inst.set_models(pack.set);
        let mut r = renderer(W, H);
        r.set_scene(&[]);
        let at = Vec3::new(32.0, 0.0, 32.0);
        let p = Vec2::new(metres_to_cells(32.0), metres_to_cells(32.0));
        let unit = Motion::from_fixed(0, 0, p, p, Facing::new(0), Facing::new(0))
            .with_id(UnitId::from_parts(1, 0))
            .with_dim(dim);
        let unit = if ghost {
            unit.with_dark_windows()
        } else {
            unit
        };
        // Two sides at once: every side of the building with a window is seen from one of the two.
        let mut shots = Vec::new();
        for eye in [Vec3::new(14.0, 9.0, 11.0), Vec3::new(-14.0, 9.0, -11.0)] {
            let vp = sf_render::glam::camera::rh::proj::directx::perspective(
                35_f32.to_radians(),
                W as f32 / H as f32,
                0.5,
                100.0,
            ) * sf_render::glam::camera::rh::view::look_at_mat4(at + eye, at, Vec3::Y);
            inst.update_tick([unit]);
            let frustum = Frustum::from_view_proj(vp);
            inst.build_frame(&FrameView::models_only(&frustum, 1.0), |_, _| 0.0);
            r.set_view_proj(vp);
            r.upload_units(&inst);
            r.set_lighting(off);
            let dark = r.render_to_image().expect("render");
            r.set_lighting(on);
            shots.push((dark, r.render_to_image().expect("render")));
        }

        shots
            .iter()
            .map(|(a, b)| {
                (0..H)
                    .flat_map(|y| (0..W).map(move |x| (x, y)))
                    .filter(|&(x, y)| a.pixel(x, y) != b.pixel(x, y))
                    .count()
            })
            .sum()
    };
    const BARRACKS: &str = "set_v6/meridian_barracks.glb";
    let lit = |share: f32| Lighting {
        window_glow: Vec3::new(1.3, 0.8, 0.3),
        window_share: share,
        ..Lighting::default()
    };
    let meridian = |file: &str, share: f32, dim: f32| -> usize {
        changed(file, Lighting::default(), lit(share), dim, false)
    };
    let all = meridian(BARRACKS, 1.0, 1.0);
    assert!(all > 30, "every pane lit: {all} pixels");
    let some = meridian(BARRACKS, 0.5, 1.0);
    assert!(some > 0 && some < all, "half: {some} of {all}");
    assert_eq!(
        meridian(BARRACKS, 0.5, 1.0),
        some,
        "the same panes every time"
    );
    assert_eq!(meridian(BARRACKS, 0.0, 1.0), 0, "no share, no light");
    assert_eq!(meridian(BARRACKS, 1.0, 0.45), 0, "out of sight");
    assert_eq!(
        changed(BARRACKS, Lighting::default(), lit(1.0), 1.0, true),
        0,
        "a fog ghost"
    );
    assert_eq!(
        meridian("set_v6/meridian_barracks_scaffolding.glb", 1.0, 1.0),
        0,
        "unfinished"
    );

    // The unframed Veyran openings, with the light the game makes of the dusk preset: the same preset with
    // and without its windows.
    let look = sf_data::light_look::LightLook::embedded();
    let mut dusk = look.preset("dusk").expect("dusk").light;
    let mut windows = dusk.windows.expect("lit windows at dusk");
    windows.share = 1.0;
    dusk.windows = Some(windows);
    let mut unlit = dusk;
    unlit.windows = None;
    let openings = changed(
        "set_v6/veyran_barracks.glb",
        Lighting::from_params(&unlit),
        Lighting::from_params(&dusk),
        1.0,
        false,
    );
    assert!(openings > 30, "Veyran openings at dusk: {openings} pixels");
}
