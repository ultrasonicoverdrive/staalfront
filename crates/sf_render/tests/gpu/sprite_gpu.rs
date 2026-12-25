//! WP11.11q1b: the effect sprites and the short light of a flash on the GPU (`docs/rules/sprite_pass.md`), each rule at 1
//! and at 4 samples a pixel.
//!
//! `SF_SAVE_SHOTS=<dir>` is not used here: the pictures for people are in `sprite_pictures.rs`.

use std::path::PathBuf;

use glam::camera::rh;
use glam::{Mat4, Vec3};
use sf_data::bloom_look::BloomLook;
use sf_data::map::Map;
use sf_render::camera::DVec2;
use sf_render::foliage::WindFrame;
use sf_render::image::Rgba8;
use sf_render::scene::{Instance, MeshKind};
use sf_render::smoke::camera_axes;
use sf_render::sprite::{
    FxLight, LIGHT_CAP, LIGHT_CAPACITY, SPRITE_CAPACITY, SpriteEntry, SpriteInstance, SpriteSheet,
    Turn,
};
use sf_render::{Camera, CameraConfig, GpuOptions, Renderer};

const SIZE: u32 = 256;
const SAMPLES: [u32; 2] = [1, 4];

// ---------------------------------------------------------------- the sheet

/// The shipped atlas with the table of its manifest.
pub fn shipped_sheet() -> SpriteSheet {
    SpriteSheet::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap()
}

/// Cells of 32 px in a row, each one colour inside its gutter of 4 px, as one book of one-metre pictures.
fn plain_sheet(cells: &[[u8; 4]], frames: u32) -> SpriteSheet {
    let n = cells.len() as u32;
    let mut rgba = vec![0u8; (n * 32 * 32 * 4) as usize];
    for y in 4..28 {
        for x in (0..n * 32).filter(|x| (4..28).contains(&(x % 32))) {
            let at = ((y * n * 32 + x) * 4) as usize;
            rgba[at..at + 4].copy_from_slice(&cells[(x / 32) as usize]);
        }
    }
    let entry = |cell| SpriteEntry {
        name: format!("plain {cell}"),
        cell: (cell, 0),
        span: (1, 1),
        columns: frames,
        frames,
        frame_ms: if frames > 1 { 100 } else { 0 },
        loops: false,
        world_m: [1.0, 1.0],
        pivot: [0.5, 0.5],
        turn: Turn::Free,
        lit: false,
    };
    SpriteSheet {
        size: (n * 32, 32),
        cell_px: 32,
        gutter: 4,
        entries: (0..n / frames).map(|k| entry(k * frames)).collect(),
        rgba,
    }
}

// ---------------------------------------------------------------- the scene

fn renderer(samples: u32) -> Renderer {
    let options = GpuOptions::software();
    let mut r = Renderer::headless(SIZE, SIZE, &options)
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(SIZE, SIZE, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    assert_eq!(r.set_msaa(samples), samples);
    r
}

fn render(r: &mut Renderer) -> Rgba8 {
    let scope = r
        .gpu()
        .device
        .push_error_scope(sf_render::wgpu::ErrorFilter::Validation);
    let img = r.render_to_image().expect("render");
    if let Some(e) = pollster::block_on(scope.pop()) {
        panic!("wgpu validation error: {e}");
    }
    img
}

fn draw(r: &mut Renderer, sprites: &[SpriteInstance], lights: &[FxLight]) -> Rgba8 {
    assert_eq!(r.set_sprites(sprites), 0);
    assert_eq!(r.set_fx_lights(lights), 0);
    render(r)
}

struct Ground {
    map: Map,
    vp: Mat4,
}

impl Ground {
    /// The test map under the camera.
    fn under(r: &mut Renderer) -> Ground {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64");
        let map = Map::load(&dir).expect("committed test map loads");
        let cfg = CameraConfig {
            map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
            far_margin: 0.25,
            ..CameraConfig::default()
        };
        let mut c = Camera::new(cfg, SIZE, SIZE);
        c.set_zoom(0.35);
        c.set_focus(DVec2::new(32.0, 32.0));
        r.set_terrain(&map);
        r.set_view_proj(c.view_proj());
        Ground {
            map,
            vp: c.view_proj(),
        }
    }

    fn at(&self, x: f32, up: f32, z: f32) -> Vec3 {
        Vec3::new(x, self.map.height_at(x, z) + up, z)
    }

    fn px(&self, p: Vec3) -> [f32; 2] {
        let n = self.vp.project_point3(p);
        [
            (n.x * 0.5 + 0.5) * SIZE as f32,
            (0.5 - n.y * 0.5) * SIZE as f32,
        ]
    }
}

/// A camera 10 m before the origin, looking at it level, over nothing: a metre is 24 px or so.
fn before_nothing(r: &mut Renderer, background: u8) -> Mat4 {
    r.set_scene(&[]);
    r.set_background([background; 3]);
    let vp = rh::proj::directx::perspective(1.0, 1.0, 0.5, 100.0)
        * rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, Vec3::Y);
    r.set_view_proj(vp);
    vp
}

fn linear(byte: u8) -> f32 {
    let c = f32::from(byte) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn light_at(img: &Rgba8, x: u32, y: u32) -> f32 {
    img.pixel(x, y)[..3].iter().map(|b| linear(*b)).sum()
}

/// Every pixel that is not as in `bare`: its place and how much light it won.
fn changes(img: &Rgba8, bare: &Rgba8) -> Vec<([f32; 2], f32)> {
    (0..img.height)
        .flat_map(|y| (0..img.width).map(move |x| (x, y)))
        .filter(|&(x, y)| img.pixel(x, y) != bare.pixel(x, y))
        .map(|(x, y)| {
            let more = light_at(img, x, y) - light_at(bare, x, y);
            ([x as f32 + 0.5, y as f32 + 0.5], more)
        })
        .collect()
}

/// How much the picture changed in all, and the middle of the change.
fn weight(c: &[([f32; 2], f32)]) -> (f32, [f32; 2]) {
    let sum: f32 = c.iter().map(|c| c.1.abs()).sum();
    let mid = [0, 1].map(|k| c.iter().map(|c| c.0[k] * c.1.abs()).sum::<f32>() / sum.max(1e-9));
    (sum, mid)
}

fn cube(at: Vec3) -> Instance {
    Instance {
        model: (Mat4::from_translation(at) * Mat4::from_scale(Vec3::splat(2.0))).to_cols_array_2d(),
        color: [0.5, 0.5, 0.2, 1.0],
    }
}

// ---------------------------------------------------------------- the rules

#[test]
fn without_sprites_and_lights_the_picture_is_the_old_one_bit_for_bit() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        let g = Ground::under(&mut r);
        let before = render(&mut r);
        let sprites = [SpriteInstance::upright(
            1,
            g.at(32.0, 0.5, 32.0),
            3.0,
            false,
            0.0,
        )];
        let lights = [FxLight::new(g.at(32.0, 1.0, 32.0), 5.0, [2.0; 3])];
        // Without a sheet nothing is drawn.
        assert!(before.pixels == draw(&mut r, &sprites, &lights).pixels);
        r.set_sprite_sheet(Some(&shipped_sheet())).unwrap();
        assert!(before.pixels == draw(&mut r, &[], &[]).pixels);
        assert_eq!(r.draw_stats().fx_draw_calls, 0);
        // With both there is one call for each, and taking them away gives the old picture.
        assert!(before.pixels != draw(&mut r, &sprites, &lights).pixels);
        let s = r.draw_stats();
        assert_eq!(
            (s.fx_draw_calls, s.sprite_instances, s.fx_light_instances),
            (2, 1, 1)
        );
        assert!(before.pixels == draw(&mut r, &[], &[]).pixels);
        r.set_sprites(&sprites);
        r.set_sprite_sheet(None).unwrap();
        assert!(before.pixels == render(&mut r).pixels);
    }
}

#[test]
fn a_sprite_in_the_ground_is_hidden_and_its_foot_fades() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        let g = Ground::under(&mut r);
        // A white card of 4 m.
        r.set_sprite_sheet(Some(&plain_sheet(&[[255; 4]], 1)))
            .unwrap();
        let bare = draw(&mut r, &[], &[]);
        let card = |up: f32, fade: f32| {
            SpriteInstance::upright(0, g.at(32.0, up, 32.0), 4.0, false, 0.0).fade_m(fade)
        };
        assert!(bare.pixels == draw(&mut r, &[card(-9.0, 0.6)], &[]).pixels);
        // Half in the ground: the wider the fade, the less of it.
        let sums = [0.01, 1.0, 3.0]
            .map(|fade| weight(&changes(&draw(&mut r, &[card(0.0, fade)], &[]), &bare)).0);
        assert!(
            sums[0] > sums[1] * 1.05 && sums[1] > sums[2] * 1.05 && sums[2] > 0.0,
            "{samples}: {sums:?}"
        );
        // Behind a model it is hidden, before it it is seen.
        let at = g.at(32.0, 1.0, 32.0);
        r.set_instances(MeshKind::Cube, &[cube(at)]);
        let model = draw(&mut r, &[], &[]);
        let forward = camera_axes(g.vp).2;
        let small = |p: Vec3| SpriteInstance::free(0, p, 1.5, 0.0);
        let p = g.px(at).map(|v| v as u32);
        let behind = draw(&mut r, &[small(at + forward * 4.0)], &[]);
        assert_eq!(model.pixel(p[0], p[1]), behind.pixel(p[0], p[1]));
        let front = draw(&mut r, &[small(at - forward * 4.0)], &[]);
        assert!(light_at(&front, p[0], p[1]) > light_at(&model, p[0], p[1]) + 0.3);
    }
}

#[test]
fn a_flash_lies_along_a_direction_of_the_world() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        let g = Ground::under(&mut r);
        let sheet = shipped_sheet();
        let flash = sheet.index_of("muzzle_cannon").unwrap();
        r.set_sprite_sheet(Some(&sheet)).unwrap();
        // A full wind bends nothing here.
        r.set_wind(WindFrame {
            wind: [1.0, 0.0, 1.0, 0.0],
            ..WindFrame::CALM
        });
        let bare = draw(&mut r, &[], &[]);
        let at = g.at(32.0, 5.0, 32.0);
        let from = g.px(at);
        for turn in 0..8 {
            let a = turn as f32 * std::f32::consts::FRAC_PI_4 + 0.2;
            let axis = Vec3::new(a.cos(), 0.0, a.sin());
            let sprite = SpriteInstance::along(flash, at, 2.0, axis, false).fade_m(0.01);
            let (sum, mid) = weight(&changes(&draw(&mut r, &[sprite], &[]), &bare));
            let to = g.px(at + axis * 3.0);
            let way = [to[0] - from[0], to[1] - from[1]];
            let got = [mid[0] - from[0], mid[1] - from[1]];
            let (l, m) = (way[0].hypot(way[1]), got[0].hypot(got[1]));
            let cos = (way[0] * got[0] + way[1] * got[1]) / (l * m);
            assert!(sum > 0.0 && cos > 0.98, "{samples} {turn}: {way:?} {got:?}");
            // Foreshortened with the axis: its light lies at the same share of the way.
            assert!(
                (0.4..1.2).contains(&(m / l)),
                "{samples} {turn}: {m} of {l}"
            );
        }
    }
}

#[test]
fn a_standing_sprite_leans_in_the_wind_and_its_foot_stays() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        let g = Ground::under(&mut r);
        let mut sheet = plain_sheet(&[[255; 4]], 1);
        sheet.entries[0].pivot = [0.5, 1.0];
        r.set_sprite_sheet(Some(&sheet)).unwrap();
        let bare = draw(&mut r, &[], &[]);
        let card = SpriteInstance::upright(0, g.at(32.0, 2.0, 32.0), 5.0, false, 3.0).fade_m(0.01);
        let rows = |r: &mut Renderer| {
            let c = changes(&draw(r, &[card], &[]), &bare);
            let ys = || c.iter().map(|c| c.0[1]);
            let (top, foot) = (ys().fold(1e9, f32::min), ys().fold(0.0, f32::max));
            [top + 3.0, foot - 3.0].map(|y| {
                let line: Vec<f32> = c.iter().filter(|c| c.0[1] == y).map(|c| c.0[0]).collect();
                line.iter().sum::<f32>() / line.len() as f32
            })
        };
        // Seen from above it is as tall as it is wide, not flattened.
        let c = changes(&draw(&mut r, &[card], &[]), &bare);
        let [w, h] = [0, 1].map(|k| {
            let of = || c.iter().map(|c| c.0[k]);
            of().fold(0.0, f32::max) - of().fold(1e9, f32::min)
        });
        assert!((h / w - 1.0).abs() < 0.12, "{samples}: {w} x {h}");
        let calm = rows(&mut r);
        r.set_wind(WindFrame {
            wind: [1.0, 0.0, 1.0, 0.0],
            ..WindFrame::CALM
        });
        let wind = rows(&mut r);
        // The wind blows along +x, to the right on the screen.
        assert!((calm[0] - calm[1]).abs() < 1.0, "{samples}: {calm:?}");
        assert!(wind[0] > calm[0] + 6.0, "{samples}: {calm:?} {wind:?}");
        assert!(
            (wind[1] - calm[1]).abs() < 4.0,
            "{samples}: {calm:?} {wind:?}"
        );
    }
}

#[test]
fn a_frame_and_a_half_is_the_mean_of_the_two_in_light() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        before_nothing(&mut r, 0);
        let sheet = plain_sheet(&[[200, 90, 20, 255], [20, 90, 220, 255], [255; 4]], 3);
        r.set_sprite_sheet(Some(&sheet)).unwrap();
        let mut at = |frame: f32| {
            let s = SpriteInstance::free(0, Vec3::ZERO, 4.0, 0.0).frame(frame);
            let img = draw(&mut r, &[s], &[]);
            [0, 1, 2].map(|k| linear(img.pixel(SIZE / 2, SIZE / 2)[k]))
        };
        let (a, b, half) = (at(0.0), at(1.0), at(0.5));
        for k in 0..3 {
            let want = (a[k] + b[k]) * 0.5;
            assert!(
                (half[k] - want).abs() < 0.012,
                "{samples}: {a:?} {b:?} {half:?}"
            );
        }
        // After the last frame it stays; the third is not blended with what lies beside it.
        assert_eq!(at(2.0), at(9.7));
        // The shipped burst: the same over the whole picture.
        let sheet = shipped_sheet();
        let burst = sheet.index_of("fireball").unwrap();
        r.set_sprite_sheet(Some(&sheet)).unwrap();
        let mut sum = |frame: f32| {
            let s = SpriteInstance::free(burst, Vec3::ZERO, 2.0, 0.0).frame(frame);
            let s = s.colour([0.5, 0.5, 0.5, 0.5]);
            let img = draw(&mut r, &[s], &[]);
            (0..SIZE * SIZE)
                .map(|i| light_at(&img, i % SIZE, i / SIZE))
                .sum::<f32>()
        };
        let (a, b, half) = (sum(5.0), sum(6.0), sum(5.5));
        assert!(((a + b) * 0.5 / half - 1.0).abs() < 0.02, "{a} {b} {half}");
    }
}

#[test]
fn fire_adds_and_soot_covers_and_a_fade_fades_both() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        before_nothing(&mut r, 124);
        // Light without alpha, black matter, and white matter of half the cover (its colour is stored in light: 188 = 0.5).
        let sheet = plain_sheet(&[[188, 0, 0, 0], [0, 0, 0, 255], [188, 188, 188, 128]], 1);
        r.set_sprite_sheet(Some(&sheet)).unwrap();
        let bare = draw(&mut r, &[], &[]);
        let ground = linear(bare.pixel(128, 128)[0]);
        let mut at = |entry: usize, colour: [f32; 4]| {
            let s = SpriteInstance::free(entry, Vec3::ZERO, 4.0, 0.0).colour(colour);
            let p = draw(&mut r, &[s], &[]).pixel(128, 128);
            [linear(p[0]), linear(p[1])]
        };
        let near = |got: [f32; 2], want: [f32; 2]| {
            assert!(
                (0..2).all(|k| (got[k] - want[k]).abs() < 0.015),
                "{samples}: {got:?}, not {want:?} (ground {ground})"
            );
        };
        near(at(0, [1.0; 4]), [ground + 0.5, ground]);
        near(at(1, [1.0; 4]), [0.0, 0.0]);
        near(at(1, [0.5; 4]), [ground * 0.5; 2]);
        // Premultiplied: 0.5 of white and half of the ground, not a quarter of white.
        near(at(2, [1.0; 4]), [0.5 + ground * 0.5; 2]);
        near(at(2, [0.5; 4]), [0.25 + ground * 0.75; 2]);
        // A colour with alpha 0 makes even matter add.
        near(at(2, [1.0, 1.0, 1.0, 0.0]), [ground + 0.5; 2]);
    }
}

#[test]
fn a_far_sprite_shows_nothing_of_its_neighbours() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        before_nothing(&mut r, 90);
        // An empty cell between two white ones.
        let sheet = plain_sheet(&[[255; 4], [0; 4], [255; 4]], 1);
        r.set_sprite_sheet(Some(&sheet)).unwrap();
        let bare = draw(&mut r, &[], &[]);
        // From 24 px a side (the texels one to one) to 2 px.
        for scale in [1.0, 0.5, 0.25, 0.12, 0.08] {
            let s = |k| SpriteInstance::free(k, Vec3::ZERO, scale, 0.0);
            // By parts of a pixel, so that some pixel is read close to the edge of the cell.
            for step in 0..8 {
                let mut at = s(1);
                at.pos_scale[0] = step as f32 * 0.006;
                let empty = changes(&draw(&mut r, &[at], &[]), &bare);
                assert!(
                    empty.is_empty(),
                    "{samples}, scale {scale}, {step}: {empty:?}"
                );
            }
            assert!(!changes(&draw(&mut r, &[s(0)], &[]), &bare).is_empty());
        }
    }
}

#[test]
fn a_near_sprite_lies_over_a_far_one_whatever_the_order() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        before_nothing(&mut r, 90);
        let sheet = plain_sheet(&[[255, 0, 0, 255], [0, 0, 255, 255]], 1);
        r.set_sprite_sheet(Some(&sheet)).unwrap();
        let near = SpriteInstance::free(0, Vec3::Z, 3.0, 0.0);
        let far = SpriteInstance::free(1, -Vec3::Z, 3.0, 0.0);
        let nowhere = SpriteInstance::free(1, Vec3::NAN, 3.0, 0.0);
        let unknown = SpriteInstance::free(7, Vec3::Z * 2.0, 3.0, 0.0);
        let a = draw(&mut r, &[near, far, nowhere, unknown], &[]);
        assert_eq!(r.draw_stats().sprite_instances, 2);
        let b = draw(&mut r, &[far, near], &[]);
        assert!(a.pixels == b.pixels);
        let p = a.pixel(128, 128);
        assert!(p[0] > 200 && p[2] < 40, "{p:?}");
    }
}

#[test]
fn a_light_brightens_ground_and_model_inside_its_ball_and_nothing_outside() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        let g = Ground::under(&mut r);
        r.set_sprite_sheet(Some(&shipped_sheet())).unwrap();
        let on = g.at(35.0, 1.0, 32.0);
        r.set_instances(MeshKind::Cube, &[cube(on)]);
        let bare = draw(&mut r, &[], &[]);
        let middle = g.at(32.0, 1.0, 32.0);
        let light = FxLight::new(middle, 5.0, [3.0, 1.5, 0.0]);
        let lit = draw(&mut r, &[], &[light]);
        assert_eq!(r.draw_stats().fx_light_instances, 1);
        // Times 1 + L (1 - d2 / r2)^2 / (1 + 6 d2 / r2): the ground at the middle, and the model's near side.
        let gain = |p: Vec3| {
            let p = g.px(p).map(|v| v as u32);
            let (a, b) = (bare.pixel(p[0], p[1]), lit.pixel(p[0], p[1]));
            [0, 1, 2].map(|k| linear(b[k]) / linear(a[k]).max(1e-4))
        };
        let got = gain(g.at(32.0, 0.0, 32.0));
        let fall = |p: Vec3| {
            let far = (p - middle).length_squared() / 25.0;
            (1.0 - far).powi(2) / (1.0 + 6.0 * far)
        };
        let full = fall(middle - Vec3::Y);
        let want = [1.0 + 3.0 * full, 1.0 + 1.5 * full, 1.0];
        for k in 0..3 {
            assert!(
                (got[k] / want[k] - 1.0).abs() < 0.08,
                "{samples}: {got:?}, not {want:?}"
            );
        }
        // The cube stands on its place: its top is 2 m up.
        let top = on + Vec3::Y * 2.0;
        let model = gain(top);
        let there = 1.0 + 3.0 * fall(top);
        assert!(
            (model[0] / there - 1.0).abs() < 0.05 && there > 1.05,
            "{model:?}, not {there}"
        );
        assert!((model[2] - 1.0).abs() < 0.02, "{samples}: {model:?}");
        // What changed lies inside the ball, and the change reaches well out.
        let c = changes(&lit, &bare);
        let from = g.px(middle);
        let right = camera_axes(g.vp).0;
        let radius = (g.px(middle + right * 5.0)[0] - from[0]).abs() * 1.12;
        let far = c
            .iter()
            .map(|(p, _)| (p[0] - from[0]).hypot(p[1] - from[1]))
            .fold(0.0, f32::max);
        assert!(
            far <= radius && far > radius * 0.5,
            "{samples}: {far} of {radius}"
        );
        assert!(c.iter().all(|c| c.1 > 0.0), "nothing gets darker");
        // A light of less share is less light; none is the old picture.
        r.set_flash(0.5);
        let half = draw(&mut r, &[], &[light]);
        let p = g.px(g.at(32.0, 0.0, 32.0)).map(|v| v as u32);
        let [a, b, c] = [&bare, &half, &lit].map(|i| linear(i.pixel(p[0], p[1])[0]));
        assert!(((b - a) / (c - a) - 0.5).abs() < 0.06, "{a} {b} {c}");
        r.set_flash(0.0);
        assert!(bare.pixels == draw(&mut r, &[], &[light]).pixels);
        r.set_flash(1.0);
        // High over the ground the ball reaches nothing: no disc in the air.
        let high = FxLight::new(g.at(32.0, 9.0, 32.0), 4.0, [5.0; 3]);
        r.set_instances(MeshKind::Cube, &[]);
        let bare = draw(&mut r, &[], &[]);
        assert!(bare.pixels == draw(&mut r, &[], &[high]).pixels);
    }
}

/// How much light a flat dark slab wins from `lights`, times what it had: red at metres `along` x from its middle. The
/// lights are metres from the middle of its top.
fn gains(r: &mut Renderer, lights: &[([f32; 2], f32, [f32; 3])], along: &[f32]) -> Vec<[f32; 3]> {
    let g = Ground::under(r);
    let foot = g.at(32.0, 2.0, 32.0);
    let slab = Instance {
        model: (Mat4::from_translation(foot) * Mat4::from_scale(Vec3::new(14.0, 1.0, 14.0)))
            .to_cols_array_2d(),
        color: [0.05, 0.05, 0.05, 1.0],
    };
    r.set_instances(MeshKind::Cube, &[slab]);
    let top = foot + Vec3::Y;
    let lights: Vec<_> = lights
        .iter()
        .map(|&([x, up], radius, l)| FxLight::new(top + Vec3::new(x, up, 0.0), radius, l))
        .collect();
    let bare = draw(r, &[], &[]);
    let lit = draw(r, &[], &lights);
    // Nothing gets darker: a pixel that is no number would come out black.
    assert!(changes(&lit, &bare).iter().all(|c| c.1 > 0.0));
    along
        .iter()
        .map(|x| {
            let p = g.px(top + Vec3::X * *x).map(|v| v as u32);
            let (a, b) = (bare.pixel(p[0], p[1]), lit.pixel(p[0], p[1]));
            [0, 1, 2].map(|k| linear(b[k]) / linear(a[k]))
        })
        .collect()
}

/// The falloff of a light of `radius`, `d` metres from it.
fn falloff(d: f32, radius: f32) -> f32 {
    let far = (d / radius).powi(2);
    (1.0 - far).max(0.0).powi(2) / (1.0 + 6.0 * far)
}

#[test]
fn lights_on_one_spot_add_up_and_stay_under_the_cap() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        r.set_sprite_sheet(Some(&shipped_sheet())).unwrap();
        let one = ([0.0, 1.0], 5.0, [3.0, 1.5, 0.75]);
        let at = falloff(1.0, 5.0);
        // One, two and three of them: 1 + n L.
        for n in 1..=3 {
            let gain = gains(&mut r, &vec![one; n], &[0.0]);
            for (got, l) in gain[0].iter().zip(one.2) {
                let want = 1.0 + n as f32 * l * at;
                assert!(
                    (got / want - 1.0).abs() < 0.05,
                    "{samples}, {n} lights: {got}, not {want}"
                );
            }
        }
        // Sixty-four: the cap, in the colour of the light.
        let gain = gains(&mut r, &[one; LIGHT_CAPACITY], &[0.0, 1.0, -1.0]);
        assert_eq!(r.draw_stats().fx_light_instances as usize, LIGHT_CAPACITY);
        for got in &gain {
            for (got, share) in got.iter().zip([1.0, 0.5, 0.25]) {
                let want = 1.0 + LIGHT_CAP * share;
                assert!(
                    (got / want - 1.0).abs() < 0.07,
                    "{samples}: {got}, not {want}"
                );
            }
        }
    }
}

#[test]
fn two_lights_half_over_each_other_are_the_sum_everywhere() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        r.set_sprite_sheet(Some(&shipped_sheet())).unwrap();
        let along: Vec<f32> = (-26..=26).map(|i| i as f32 * 0.25).collect();
        let pair = [
            ([-2.0, 1.0], 5.0, [3.0, 3.0, 3.0]),
            ([2.0, 1.0], 5.0, [3.0, 3.0, 3.0]),
        ];
        let gain = gains(&mut r, &pair, &along);
        for (x, got) in along.iter().zip(&gain) {
            let l = |c: f32| 3.0 * falloff((x - c).hypot(1.0), 5.0);
            let want = 1.0 + l(-2.0) + l(2.0);
            assert!(
                (got[0] / want - 1.0).abs() < 0.07,
                "{samples}, {x} m: {got:?}, not {want}"
            );
        }
    }
}

#[test]
fn what_is_no_number_leaves_the_picture_alone() {
    let mut r = renderer(1);
    let g = Ground::under(&mut r);
    r.set_sprite_sheet(Some(&shipped_sheet())).unwrap();
    r.set_bloom(Some(BloomLook::embedded())).unwrap();
    let bare = draw(&mut r, &[], &[]);
    let at = g.at(32.0, 1.0, 32.0);
    let sprite = SpriteInstance::upright(1, at, 3.0, false, 0.0).colour([f32::NAN, 1.0, 1.0, 0.0]);
    let light = FxLight::new(at, 5.0, [f32::INFINITY, 1.0, 1.0]);
    assert!(bare.pixels == draw(&mut r, &[sprite], &[light]).pixels);
    assert_eq!(r.draw_stats().fx_light_instances, 0);
}

#[test]
fn a_far_sprite_takes_the_colour_of_the_haze() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        before_nothing(&mut r, 0);
        let look = sf_data::haze_look::HazeLook::embedded();
        r.set_haze(Some(look)).unwrap();
        let red = [1.0, 0.0, 0.0];
        r.set_haze_light(sf_data::light_look::HazeColours {
            colour: red,
            sun_tint: red,
        });
        r.set_sprite_sheet(Some(&plain_sheet(&[[255; 4]], 1)))
            .unwrap();
        let sprite = [SpriteInstance::free(0, Vec3::ZERO, 4.0, 0.0)];
        // The sprite is 10 m away: at the focus there is no haze, at ten times the focus the share of the far layer.
        for (focus, share) in [
            (10.0, 0.0),
            (
                1.0,
                look.far.max * (1.0 - (-(10.0 - look.far.start) / look.far.reach).exp()),
            ),
        ] {
            r.set_focus_distance(Some(focus));
            let p = draw(&mut r, &sprite, &[]).pixel(128, 128);
            let got = [0, 1, 2].map(|k| linear(p[k]));
            let want = [1.0, 1.0 - share, 1.0 - share];
            assert!(
                (0..3).all(|k| (got[k] - want[k]).abs() < 0.015),
                "{samples}, {focus} m: {got:?}, not {want:?}"
            );
        }
    }
}

#[test]
fn a_lit_sprite_is_lighter_on_the_side_of_the_sun() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        before_nothing(&mut r, 0);
        r.set_lighting(sf_render::scene::Lighting {
            direction: Vec3::X,
            ..Default::default()
        });
        let mut sheet = plain_sheet(&[[128, 128, 128, 255]], 1);
        let mut sides = |lit: bool, angle: f32| {
            sheet.entries[0].lit = lit;
            r.set_sprite_sheet(Some(&sheet)).unwrap();
            let img = draw(
                &mut r,
                &[SpriteInstance::free(0, Vec3::ZERO, 4.0, angle)],
                &[],
            );
            [100, 156].map(|x| light_at(&img, x, 128))
        };
        let [left, right] = sides(false, 0.0);
        assert!((left - right).abs() < 0.01, "{left} {right}");
        // The sun stands on the left, however the card is turned.
        for angle in [0.0, 1.0, 3.0] {
            let [left, right] = sides(true, angle);
            assert!(left > right * 1.3, "{samples}, {angle}: {left} {right}");
        }
    }
}

#[test]
fn a_flame_glows_and_smoke_does_not() {
    for samples in SAMPLES {
        let mut r = renderer(samples);
        before_nothing(&mut r, 0);
        let sheet = shipped_sheet();
        r.set_sprite_sheet(Some(&sheet)).unwrap();
        r.set_bloom(Some(BloomLook::embedded())).unwrap();
        // Light far from every sprite: the bloom's.
        let mut halo = |name: &str, colour: [f32; 4]| {
            let k = sheet.index_of(name).unwrap();
            let s = SpriteInstance::free(k, Vec3::ZERO, 1.0, 0.0)
                .frame(3.0)
                .colour(colour);
            let img = draw(&mut r, &[s], &[]);
            let sum: f32 = (0..SIZE)
                .flat_map(|x| [(x, 70), (x, 190)])
                .map(|(x, y)| light_at(&img, x, y))
                .sum();
            (sum, r.draw_stats().bloom_passes)
        };
        let (fire, passes) = halo("flame", [1.0; 4]);
        assert!(fire > 0.05 && passes > 0, "{samples}: {fire}");
        assert!(halo("flame", [0.3; 4]).0 < fire * 0.6);
        assert_eq!(halo("wisp", [1.0; 4]), (0.0, 0));
        // The dot is matter as it is, and light with alpha 0.
        assert_eq!(halo("dot", [1.0; 4]), (0.0, 0));
        assert!(halo("dot", [1.0, 1.0, 1.0, 0.0]).0 > 0.05);
    }
}

#[test]
fn it_follows_a_resize_and_the_sample_count_and_cuts_what_is_too_much() {
    let mut r = renderer(1);
    let g = Ground::under(&mut r);
    r.set_sprite_sheet(Some(&shipped_sheet())).unwrap();
    let sprites = [SpriteInstance::upright(
        1,
        g.at(32.0, 0.0, 32.0),
        3.0,
        false,
        0.0,
    )];
    let lights = [FxLight::new(g.at(32.0, 1.0, 32.0), 5.0, [2.0; 3])];
    let one = draw(&mut r, &sprites, &lights);
    r.set_msaa(4);
    assert!(one.pixels != draw(&mut r, &sprites, &lights).pixels);
    r.resize(200, 120);
    draw(&mut r, &sprites, &lights);
    r.resize(SIZE, SIZE);
    r.set_msaa(1);
    assert!(one.pixels == draw(&mut r, &sprites, &lights).pixels);
    let many = vec![sprites[0]; SPRITE_CAPACITY + 3];
    assert_eq!(r.set_sprites(&many), 3);
    assert_eq!(r.set_fx_lights(&vec![lights[0]; LIGHT_CAPACITY + 2]), 2);
    render(&mut r);
    let s = r.draw_stats();
    assert_eq!(s.sprite_instances as usize, SPRITE_CAPACITY);
    assert_eq!(s.fx_light_instances as usize, LIGHT_CAPACITY);
    // A sheet that does not fit is refused and the old one stays.
    let mut broken = shipped_sheet();
    broken.entries[0].cell = (15, 0);
    assert!(r.set_sprite_sheet(Some(&broken)).is_err());
    assert!(one.pixels == draw(&mut r, &sprites, &lights).pixels);
}
