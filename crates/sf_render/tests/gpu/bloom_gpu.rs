//! WP11.11l: the bloom on the GPU, on a ground plane with boxes and glow instances.
//!
//! * Off is the old picture bit for bit: no look, `enabled: false`, on then off, and bloom on while nothing glows
//!   (then no pass is recorded and the grade pass adds nothing). A strength of 0 and the `grade_image` preview too.
//! * A flash raises the pixel 8 pixels away and not the ones 200 pixels away.
//! * Only the glow class enters: a smoke-class instance writes nothing into the emissive target.
//! * A flash behind a building does not bloom (depth test by hand, also under MSAA).
//! * A sunlit white wall at dusk adds nothing: nothing but glow sources enters, there is no threshold.
//! * The energy of the chain is stable across levels (within 5 %); a hot pixel does not light the chain (Karis).
//! * The shares of `bloom_look.ron`: a tracer batch has its own; a grown quad keeps its light (`min_px`).
//! * The light's strength and gain act; golden `tests/golden/bloom_256.png`.
//!
//! Regenerate the golden with `SF_UPDATE_GOLDEN=1 cargo test -p sf_render --test bloom_gpu`; the pictures of the
//! PR with `SF_SAVE_SHOTS=<dir>`.

use std::path::PathBuf;

use glam::{Mat4, Vec3};
use sf_data::bloom_look::{BloomLook, EMBEDDED_BLOOM_LOOK};
use sf_data::light_look::{BloomLight, LightLook};
use sf_render::EffectInstance;
use sf_render::image::{self, Rgba8, Tolerance, compare};
use sf_render::scene::{Lighting, MeshKind, PlaceholderCamera, SceneObject};
use sf_render::{GpuOptions, Renderer};

const W: u32 = 640;
const H: u32 = 360;

const TOLERANCE: Tolerance = Tolerance {
    channel: 12,
    max_ratio: 0.02,
};

fn renderer_of(w: u32, h: u32) -> Renderer {
    let mut r = Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_background([0, 0, 0]);
    r
}

fn render_checked(r: &mut Renderer) -> Rgba8 {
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

fn look() -> BloomLook {
    BloomLook::embedded()
}

fn light_of(name: &str) -> BloomLight {
    LightLook::embedded().preset(name).unwrap().bloom
}

fn ground() -> SceneObject {
    SceneObject {
        mesh: MeshKind::Plane,
        transform: Mat4::from_scale(Vec3::new(4000.0, 1.0, 4000.0)),
        color: [0.2, 0.3, 0.1],
    }
}

fn boxed(x: f32, z: f32, w: f32, h: f32, d: f32, color: [f32; 3]) -> SceneObject {
    SceneObject {
        mesh: MeshKind::Cube,
        transform: Mat4::from_translation(Vec3::new(x, 0.0, z))
            * Mat4::from_scale(Vec3::new(w, h, d)),
        color,
    }
}

/// The view of a camera `dist` metres from `target`, `pitch` degrees above the horizon, looking along -z.
fn view(target: Vec3, dist: f32, pitch: f32) -> Mat4 {
    let p = pitch.to_radians();
    PlaceholderCamera {
        eye: target + Vec3::new(0.0, p.sin(), p.cos()) * dist,
        target,
        fov_y_radians: 45_f32.to_radians(),
    }
    .view_proj(W as f32 / H as f32)
}

/// A glow instance: a premultiplied colour with blend alpha 0 (what the pool writes for a glowing particle).
fn glow(pos: Vec3, size_px: f32, rgb: [f32; 3]) -> EffectInstance {
    EffectInstance {
        position: pos.to_array(),
        size_px,
        color: [rgb[0], rgb[1], rgb[2], 0.0],
    }
}

/// A smoke-class instance: blend alpha above 0.
fn puff(pos: Vec3, size_px: f32, rgb: [f32; 3]) -> EffectInstance {
    EffectInstance {
        position: pos.to_array(),
        size_px,
        color: [rgb[0] * 0.9, rgb[1] * 0.9, rgb[2] * 0.9, 0.9],
    }
}

const FLASH: [f32; 3] = [1.0, 0.7, 0.3];

/// The screen pixel a world point is drawn at.
fn pixel_of(vp: Mat4, p: Vec3) -> (u32, u32) {
    let c = vp * p.extend(1.0);
    let (x, y) = (c.x / c.w, c.y / c.w);
    (
        ((x * 0.5 + 0.5) * W as f32) as u32,
        ((0.5 - y * 0.5) * H as f32) as u32,
    )
}

struct Setup<'a> {
    objects: &'a [SceneObject],
    effects: &'a [EffectInstance],
    /// Index of the first tracer dot; `None`: all are particles.
    first_tracer: Option<usize>,
    bloom: Option<BloomLook>,
    light: BloomLight,
    lighting: Option<Lighting>,
    msaa: u32,
}

impl<'a> Setup<'a> {
    fn new(objects: &'a [SceneObject], effects: &'a [EffectInstance]) -> Self {
        Setup {
            objects,
            effects,
            first_tracer: None,
            bloom: None,
            light: light_of("day"),
            lighting: None,
            msaa: 1,
        }
    }

    fn on(mut self) -> Self {
        self.bloom = Some(look());
        self
    }

    fn build(&self) -> Renderer {
        let mut r = renderer_of(W, H);
        if self.msaa > 1 {
            assert_eq!(r.set_msaa(self.msaa), self.msaa, "MSAA is supported");
        }
        r.set_scene(self.objects);
        r.set_view_proj(view(Vec3::ZERO, 14.0, 45.0));
        if let Some(l) = self.lighting {
            r.set_lighting(l);
        }
        r.set_bloom_light(self.light);
        if self.bloom.is_some() {
            r.set_bloom(self.bloom).expect("the bloom is taken");
        }
        r.set_effects_with_tracers(
            self.effects,
            self.first_tracer.unwrap_or(self.effects.len()),
        );
        r
    }
}

fn differing(a: &Rgba8, b: &Rgba8) -> usize {
    a.pixels
        .chunks_exact(4)
        .zip(b.pixels.chunks_exact(4))
        .filter(|(p, q)| p != q)
        .count()
}

fn save(name: &str, img: &Rgba8) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        image::write_png(&dir.join(name), img).expect("write shot");
    }
}

/// The sum of the three channels of the pixel (0..765).
fn sum(img: &Rgba8, x: u32, y: u32) -> i32 {
    let p = img.pixel(x, y);
    i32::from(p[0]) + i32::from(p[1]) + i32::from(p[2])
}

fn f16(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let man = f32::from(h & 0x3ff);
    match exp {
        0 => sign * man * 2f32.powi(-24),
        31 => sign * f32::INFINITY,
        _ => sign * (1.0 + man / 1024.0) * 2f32.powi(exp - 15),
    }
}

/// The texels of an `Rgba16Float` texture as `[r, g, b]`, row by row.
fn read(r: &Renderer, texture: &sf_render::wgpu::Texture) -> (u32, u32, Vec<[f32; 3]>) {
    use sf_render::wgpu;
    let (device, queue) = (&r.gpu().device, &r.gpu().queue);
    let (w, h) = (texture.width(), texture.height());
    let padded =
        (w * 8).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test readback"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |v| {
        let _ = tx.send(v);
    });
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    rx.recv().unwrap().unwrap();
    let mapped = buffer.slice(..).get_mapped_range().unwrap();
    let mut out = Vec::new();
    for row in mapped.chunks_exact(padded as usize).take(h as usize) {
        for px in row[..w as usize * 8].chunks_exact(8) {
            let c = |i: usize| f16(u16::from_le_bytes([px[i * 2], px[i * 2 + 1]]));
            out.push([c(0), c(1), c(2)]);
        }
    }
    (w, h, out)
}

fn total(texels: &[[f32; 3]]) -> f64 {
    texels.iter().map(|p| f64::from(p[0] + p[1] + p[2])).sum()
}

fn mean(texels: &[[f32; 3]]) -> f64 {
    total(texels) / texels.len() as f64
}

fn maximum(texels: &[[f32; 3]]) -> f32 {
    texels
        .iter()
        .map(|p| p[0].max(p[1]).max(p[2]))
        .fold(0.0, f32::max)
}

// ---------------------------------------------------------------------------------------------

fn off_check(msaa: u32) {
    let objects = [ground(), boxed(2.0, -3.0, 1.0, 1.0, 1.0, [0.5, 0.2, 0.2])];
    let effects = [glow(Vec3::new(0.0, 0.3, 0.0), 8.0, FLASH)];
    let base = render_checked(&mut {
        let mut s = Setup::new(&objects, &effects);
        s.msaa = msaa;
        s.build()
    });
    // No look, a look that is off, switched on and off again.
    let mut r = {
        let mut s = Setup::new(&objects, &effects);
        s.msaa = msaa;
        s.build()
    };
    r.set_bloom(None).unwrap();
    assert!(base.pixels == render_checked(&mut r).pixels, "no look");
    let off = BloomLook::parse(&EMBEDDED_BLOOM_LOOK.replacen("enabled: true", "enabled: false", 1))
        .unwrap();
    r.set_bloom(Some(off)).unwrap();
    assert!(r.bloom_look().is_none());
    assert!(
        base.pixels == render_checked(&mut r).pixels,
        "enabled: false"
    );
    r.set_bloom(Some(look())).unwrap();
    let on = render_checked(&mut r);
    assert!(on.pixels != base.pixels, "the bloom changes the picture");
    r.set_bloom(None).unwrap();
    assert!(base.pixels == render_checked(&mut r).pixels, "on, then off");
    assert_eq!(r.bloom_vram_bytes(), 0);
    assert_eq!(r.draw_stats().bloom_passes, 0);
}

#[test]
fn off_is_the_old_picture_bit_for_bit() {
    off_check(1);
}

#[test]
fn off_is_the_old_picture_bit_for_bit_under_msaa_4() {
    off_check(4);
}

#[test]
fn bloom_on_with_nothing_glowing_records_nothing_and_is_the_old_picture() {
    let objects = [ground(), boxed(2.0, -3.0, 1.0, 1.0, 1.0, [0.9, 0.9, 0.9])];
    // Nothing at all, and smoke-class instances only (they never glow).
    let smoke = [puff(Vec3::new(0.0, 0.5, 0.0), 40.0, [0.8, 0.8, 0.8])];
    for effects in [&[][..], &smoke[..]] {
        let base = render_checked(&mut Setup::new(&objects, effects).build());
        let mut r = Setup::new(&objects, effects).on().build();
        let img = render_checked(&mut r);
        assert!(base.pixels == img.pixels, "{} instances", effects.len());
        assert_eq!(r.draw_stats().bloom_passes, 0, "no glow source, no passes");
    }
    // With a glow source the chain is recorded: the emissive pass, three down steps and three up steps.
    let glowing = [glow(Vec3::new(0.0, 0.3, 0.0), 8.0, FLASH)];
    let mut r = Setup::new(&objects, &glowing).on().build();
    render_checked(&mut r);
    assert_eq!(r.draw_stats().bloom_passes, 7);
    assert_eq!(r.bloom_gpu().unwrap().passes(), 7);
}

#[test]
fn a_flash_raises_the_pixel_8_pixels_away_and_not_the_ones_200_pixels_away() {
    let objects = [ground()];
    let effects = [glow(Vec3::new(0.0, 0.3, 0.0), 12.0, FLASH)];
    let off = render_checked(&mut Setup::new(&objects, &effects).build());
    let mut r = Setup::new(&objects, &effects).on().build();
    let on = render_checked(&mut r);
    save("bloom_flash_on.png", &on);
    save("bloom_flash_off.png", &off);
    let (cx, cy) = pixel_of(view(Vec3::ZERO, 14.0, 45.0), Vec3::new(0.0, 0.3, 0.0));
    let rise = |dx: u32| sum(&on, cx + dx, cy) - sum(&off, cx + dx, cy);
    println!(
        "rise (sum of the three channels, 0..765) at 8 px {}, 16 px {}, 32 px {}, 64 px {}, 100 px {}, 200 px {}",
        rise(8),
        rise(16),
        rise(32),
        rise(64),
        rise(100),
        rise(200)
    );
    assert!(rise(8) >= 8, "8 px away rises: {}", rise(8));
    assert!(
        rise(8) > rise(16) && rise(16) >= 1,
        "and falls with the distance"
    );
    // 200 px away and beyond: not one pixel differs.
    for y in 0..H {
        for x in 0..W {
            if x.abs_diff(cx) >= 200 {
                assert_eq!(on.pixel(x, y), off.pixel(x, y), "({x}, {y})");
            }
        }
    }
    // Nothing falls below: the bloom never darkens a pixel.
    for (p, q) in on.pixels.chunks_exact(4).zip(off.pixels.chunks_exact(4)) {
        assert!(p[0] >= q[0] && p[1] >= q[1] && p[2] >= q[2]);
    }
}

#[test]
fn a_smoke_class_instance_writes_nothing_into_the_emissive_target() {
    let objects = [ground()];
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    // A glow source on the left (so the chain is recorded) and a bright smoke-class puff on the right.
    let effects = [
        glow(Vec3::new(-3.0, 0.3, 0.0), 8.0, FLASH),
        puff(Vec3::new(3.0, 0.3, 0.0), 30.0, [4.0, 4.0, 4.0]),
    ];
    let mut r = Setup::new(&objects, &effects).on().build();
    render_checked(&mut r);
    let (w, _, texels) = read(&r, r.bloom_gpu().unwrap().down_level(0));
    let (gx, gy) = pixel_of(vp, Vec3::new(-3.0, 0.3, 0.0));
    let (sx, sy) = pixel_of(vp, Vec3::new(3.0, 0.3, 0.0));
    let at = |x: u32, y: u32| texels[(y / 4 * w + x / 4) as usize];
    assert!(
        at(gx, gy)[0] > 0.1,
        "the glow is in the target: {:?}",
        at(gx, gy)
    );
    // The puff covers 30 px (7 target pixels): every one of them is exactly zero.
    for dy in -3_i32..=3 {
        for dx in -3_i32..=3 {
            let p = at((sx as i32 + dx * 4) as u32, (sy as i32 + dy * 4) as u32);
            assert_eq!(p, [0.0; 3], "puff texel ({dx}, {dy})");
        }
    }
}

/// WP11.11p: the dust behind moving vehicles never glows. The discs the game's own particle pool makes of the
/// shipped dust (`dust_cloud`) all carry a blend alpha above 0 (alpha 0 is the glow class marker: such a colour
/// is added, and only such an instance enters the bloom), and drawn as the game draws them
/// (`set_ground_effects`) the emissive target under the cloud is exactly zero.
#[test]
fn the_shipped_dust_never_carries_blend_alpha_0_and_writes_nothing_into_the_emissive_target() {
    // No ground object: the dust is drawn before every mesh, so a ground plane drawn as a mesh would cover it
    // (in the game the ground is the terrain, which is drawn before the dust).
    let objects: [SceneObject; 0] = [];
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let at = Vec3::new(3.0, 0.3, 0.0);
    let cloud = super::dust_cloud::cloud(
        at,
        40,
        2.0,
        200.0,
        vp,
        [W as f32, H as f32],
        45_f32.to_radians(),
    );
    assert!(
        cloud.iter().all(|i| i.color[3] > 0.0),
        "no dust instance has the glow class marker"
    );
    let effects = [glow(Vec3::new(-3.0, 0.3, 0.0), 8.0, FLASH)];
    let bare = render_checked(&mut Setup::new(&objects, &effects).on().build());
    let mut r = Setup::new(&objects, &effects).on().build();
    r.set_ground_effects(&cloud);
    let with = render_checked(&mut r);
    let (w, _, texels) = read(&r, r.bloom_gpu().unwrap().down_level(0));
    let (gx, gy) = pixel_of(vp, Vec3::new(-3.0, 0.3, 0.0));
    let (sx, sy) = pixel_of(vp, at);
    let at_px = |x: u32, y: u32| texels[(y / 4 * w + x / 4) as usize];
    assert!(at_px(gx, gy)[0] > 0.1, "the glow is in the target");
    // The cloud is seen in the picture, so the zero below is not for want of dust.
    assert!(
        (sum(&with, sx, sy) - sum(&bare, sx, sy)).abs() > 60,
        "the dust is drawn: {} against {}",
        sum(&with, sx, sy),
        sum(&bare, sx, sy)
    );
    for dy in -3_i32..=3 {
        for dx in -3_i32..=3 {
            let p = at_px((sx as i32 + dx * 4) as u32, (sy as i32 + dy * 4) as u32);
            assert_eq!(p, [0.0; 3], "dust texel ({dx}, {dy})");
        }
    }
}

#[test]
fn a_flash_behind_a_building_does_not_bloom() {
    // The box stands in front of the flash (towards the camera, which is at +z) and is tall enough to hide it.
    let flash_at = Vec3::new(0.0, 0.5, -2.0);
    let wall = boxed(0.0, 0.0, 6.0, 8.0, 1.0, [0.5, 0.5, 0.5]);
    let effects = [glow(flash_at, 10.0, FLASH)];
    for msaa in [1, 4] {
        let behind = [ground(), wall];
        let mut s = Setup::new(&behind, &effects);
        s.msaa = msaa;
        let off = render_checked(&mut s.build());
        s.bloom = Some(look());
        let mut r = s.build();
        let on = render_checked(&mut r);
        assert_eq!(r.draw_stats().bloom_passes, 7, "the chain is recorded");
        drop(r);
        assert_eq!(
            differing(&on, &off),
            0,
            "a flash behind a building adds no bloom (msaa {msaa})"
        );
        // The same flash in the open does.
        let open = [ground()];
        let mut s = Setup::new(&open, &effects);
        s.msaa = msaa;
        let off = render_checked(&mut s.build());
        s.bloom = Some(look());
        let on = render_checked(&mut s.build());
        assert!(differing(&on, &off) > 1000, "in the open it blooms");
    }
}

#[test]
fn a_sunlit_white_wall_at_dusk_adds_nothing_there_is_no_threshold() {
    let dusk = LightLook::embedded().preset("dusk").unwrap().clone();
    let lighting = Lighting::from_params(&dusk.light);
    // A white wall facing the sun and a flash far from it, so that the chain is recorded.
    let wall = boxed(0.0, 0.0, 4.0, 3.0, 4.0, [1.0, 1.0, 1.0]);
    let objects = [ground(), wall];
    let effects = [glow(Vec3::new(40.0, 0.3, -30.0), 6.0, FLASH)];
    let mut s = Setup::new(&objects, &effects);
    s.lighting = Some(lighting);
    s.light = dusk.bloom;
    let off = render_checked(&mut s.build());
    s.bloom = Some(look());
    let mut r = s.build();
    let on = render_checked(&mut r);
    save("bloom_wall_dusk.png", &on);
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let (wx, wy) = pixel_of(vp, Vec3::new(0.0, 3.0, 0.0));
    assert!(
        sum(&off, wx, wy) > 600,
        "the wall is bright at dusk: {}",
        sum(&off, wx, wy)
    );
    // Not a pixel of the wall (a 100 px square round its top) changed.
    for y in wy.saturating_sub(50)..wy + 50 {
        for x in wx.saturating_sub(50)..wx + 50 {
            assert_eq!(on.pixel(x, y), off.pixel(x, y), "({x}, {y})");
        }
    }
    // And the emissive target holds nothing where the wall is.
    let (w, _, texels) = read(&r, r.bloom_gpu().unwrap().down_level(0));
    assert_eq!(texels[(wy / 4 * w + wx / 4) as usize], [0.0; 3]);
}

#[test]
fn the_energy_is_the_same_on_every_level_within_five_percent() {
    let objects = [ground()];
    // A soft flash well inside the picture, bright enough to matter and dim enough for the Karis average to be
    // flat (the Karis average takes about 8 % of a texel at 0.7 away on the first step; documented).
    let effects = [glow(Vec3::new(0.0, 0.3, 0.0), 120.0, [0.1, 0.08, 0.06])];
    let mut r = Setup::new(&objects, &effects).on().build();
    render_checked(&mut r);
    let bloom = r.bloom_gpu().unwrap();
    let base = mean(&read(&r, bloom.down_level(0)).2);
    assert!(base > 0.002, "there is light to measure: {base}");
    for level in 1..4 {
        let m = mean(&read(&r, bloom.down_level(level)).2);
        println!("down level {level}: mean {m:.6} against {base:.6}");
        assert!(
            (m / base - 1.0).abs() < 0.05,
            "down level {level}: {m} against {base}"
        );
    }
    for level in 0..3 {
        let m = mean(&read(&r, bloom.up_level(level)).2);
        println!("up level {level}: mean {m:.6}");
        assert!(
            (m / base - 1.0).abs() < 0.05,
            "up level {level}: {m} against {base}"
        );
    }
}

#[test]
fn one_hot_pixel_does_not_light_the_chain_the_karis_average() {
    let objects = [ground()];
    // A glow of 1 pixel, a thousand times too bright (a firefly).
    let effects = [glow(
        Vec3::new(0.0, 0.3, 0.0),
        1.0,
        [40000.0, 40000.0, 40000.0],
    )];
    let mut r = Setup::new(&objects, &effects).on().build();
    render_checked(&mut r);
    let bloom = r.bloom_gpu().unwrap();
    let hot = maximum(&read(&r, bloom.down_level(0)).2);
    let first = maximum(&read(&r, bloom.down_level(1)).2);
    println!("hot pixel {hot}, first level {first}");
    assert!(hot > 100.0, "the pixel is hot: {hot}");
    // A plain 13-tap average keeps 72 of it (measured with the average switched off); the Karis average, with the
    // knee of the shipped file, keeps a few.
    assert!(first < 12.0, "the first step tames the pixel: {first}");
}

#[test]
fn the_shares_scale_each_source_and_a_grown_quad_keeps_its_light() {
    let objects = [ground()];
    let effects = [glow(Vec3::new(0.0, 0.3, 0.0), 24.0, [0.3, 0.3, 0.3])];
    let energy = |first_tracer: usize| {
        let mut s = Setup::new(&objects, &effects).on();
        s.first_tracer = Some(first_tracer);
        let mut r = s.build();
        render_checked(&mut r);
        total(&read(&r, r.bloom_gpu().unwrap().down_level(0)).2)
    };
    let particles = energy(1);
    let tracers = energy(0);
    println!("particle share {particles:.4}, tracer share {tracers:.4}");
    assert!(particles > 0.0);
    assert!(
        (tracers / particles - 0.5).abs() < 0.01,
        "the tracer share (0.5) halves it: {}",
        tracers / particles
    );
    // `min_px` 3.0 grows a 1 px dot to 12 px and keeps its light: energy goes with the area of the dot.
    let dot = |size: f32, c: f32| {
        let e = [glow(Vec3::new(0.0, 0.3, 0.0), size, [c, c, c])];
        let mut r = Setup::new(&objects, &e).on().build();
        render_checked(&mut r);
        total(&read(&r, r.bloom_gpu().unwrap().down_level(0)).2)
    };
    let small = dot(1.0, 0.5);
    let big = dot(4.0, 0.5);
    // A 24 px dot is not grown (it is past 12 px): against the grown 4 px dot its light is the area, 36 times.
    let large = dot(24.0, 0.5);
    println!("1 px dot {small:.4}, 4 px dot {big:.4}, 24 px dot {large:.4}");
    assert!(
        (large / big / 36.0 - 1.0).abs() < 0.2,
        "a grown dot keeps the light of its own area: {}",
        large / big
    );
    assert!(small > 0.0, "a dot of one pixel does not vanish");
    assert!(
        (big / small / 16.0 - 1.0).abs() < 0.2,
        "energy goes with the area: {}",
        big / small
    );
}

#[test]
fn the_lights_strength_and_gain_act_and_zero_is_off() {
    let objects = [ground()];
    let effects = [glow(Vec3::new(0.0, 0.3, 0.0), 8.0, FLASH)];
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let (cx, cy) = pixel_of(vp, Vec3::new(0.0, 0.3, 0.0));
    let rise = |light: BloomLight| {
        let off = render_checked(&mut Setup::new(&objects, &effects).build());
        let mut s = Setup::new(&objects, &effects).on();
        s.light = light;
        let on = render_checked(&mut s.build());
        (
            sum(&on, cx + 8, cy) - sum(&off, cx + 8, cy),
            differing(&on, &off),
        )
    };
    let base = rise(BloomLight {
        strength: 0.6,
        gain: 2.0,
        scene: sf_data::light_look::SceneBloom::OFF,
    });
    let stronger = rise(BloomLight {
        strength: 1.2,
        gain: 2.0,
        scene: sf_data::light_look::SceneBloom::OFF,
    });
    let gainier = rise(BloomLight {
        strength: 0.6,
        gain: 4.0,
        scene: sf_data::light_look::SceneBloom::OFF,
    });
    println!("rise at 8 px: {base:?}, strength x2 {stronger:?}, gain x2 {gainier:?}");
    assert!(stronger.0 > base.0 && gainier.0 > base.0);
    assert_eq!(
        rise(BloomLight {
            strength: 0.0,
            gain: 2.0,
            scene: sf_data::light_look::SceneBloom::OFF,
        })
        .1,
        0,
        "strength 0"
    );
    assert_eq!(
        rise(BloomLight {
            strength: 0.6,
            gain: 0.0,
            scene: sf_data::light_look::SceneBloom::OFF,
        })
        .1,
        0,
        "gain 0"
    );
    // The shipped lights differ: dusk blooms more than overcast.
    let dusk = rise(light_of("dusk")).0;
    let overcast = rise(light_of("overcast")).0;
    assert!(dusk > overcast, "{dusk} against {overcast}");
}

#[test]
fn the_grade_image_preview_runs_with_the_bloom_at_zero() {
    let objects = [ground()];
    let effects = [glow(Vec3::new(0.0, 0.3, 0.0), 8.0, FLASH)];
    let input = {
        let mut px = Vec::new();
        for y in 0..H {
            for x in 0..W {
                px.extend([(x % 251) as u8, (y % 241) as u8, ((x + y) % 239) as u8, 255]);
            }
        }
        Rgba8::new(W, H, px)
    };
    let mut plain = Setup::new(&objects, &effects).build();
    let want = plain.grade_image(&input).unwrap();
    drop(plain);
    // A renderer whose last frame had the bloom at full strength still grades a picture as it is.
    let mut r = Setup::new(&objects, &effects).on().build();
    render_checked(&mut r);
    let got = r.grade_image(&input).unwrap();
    assert!(want.pixels == got.pixels);
}

#[test]
fn it_survives_a_resize_and_works_under_msaa() {
    let objects = [ground()];
    let effects = [glow(Vec3::new(0.0, 0.3, 0.0), 8.0, FLASH)];
    let mut s = Setup::new(&objects, &effects);
    s.msaa = 4;
    let off = render_checked(&mut s.build());
    s.bloom = Some(look());
    let mut r = s.build();
    let on = render_checked(&mut r);
    assert!(differing(&on, &off) > 500, "blooms under MSAA");
    r.resize(480, 270);
    assert_eq!(r.bloom_gpu().unwrap().size(), (480, 270));
    let img = render_checked(&mut r);
    assert_eq!((img.width, img.height), (480, 270));
    r.set_msaa(1);
    render_checked(&mut r);
    assert_eq!(r.draw_stats().bloom_passes, 7);
}

#[test]
fn the_video_memory_is_the_chain() {
    let objects = [ground()];
    let mut r = Setup::new(&objects, &[]).on().build();
    assert_eq!(
        r.bloom_vram_bytes(),
        sf_render::bloom::vram_bytes((W, H), 4)
    );
    assert!(r.bloom_vram_bytes() < 3_000_000);
    r.resize(1920, 1080);
    assert!((2_700_000..2_900_000).contains(&r.bloom_vram_bytes()));
}

// ---------------------------------------------------------------------------------------------
// Golden

fn golden(name: &str, actual: &Rgba8) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("SF_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        image::write_png(&path, actual).expect("write golden");
        return;
    }
    let golden = image::read_png(&path).expect("golden (SF_UPDATE_GOLDEN=1 makes it)");
    let diff = compare(actual, &golden, TOLERANCE.channel).expect("same size");
    println!(
        "{name}: {} of {} pixels differ, max channel {}",
        diff.differing, diff.total, diff.max_channel
    );
    assert!(diff.within(TOLERANCE), "{name}");
}

#[test]
fn the_bloomed_scene_matches_the_golden() {
    let dusk = LightLook::embedded().preset("dusk").unwrap().clone();
    let objects = [
        ground(),
        boxed(-5.0, -2.0, 2.0, 3.0, 2.0, [0.5, 0.45, 0.4]),
        boxed(4.0, -4.0, 2.0, 5.0, 2.0, [0.35, 0.4, 0.3]),
    ];
    let effects = [
        glow(Vec3::new(-1.0, 0.4, 0.0), 14.0, [1.0, 0.8, 0.4]),
        glow(Vec3::new(1.5, 0.4, 1.0), 9.0, [1.0, 0.6, 0.3]),
        glow(Vec3::new(5.5, 0.5, -6.0), 12.0, [1.0, 0.9, 0.6]),
        glow(Vec3::new(4.0, 0.5, -6.0), 12.0, [1.0, 0.7, 0.3]),
    ];
    let mut s = Setup::new(&objects, &effects).on();
    s.lighting = Some(Lighting::from_params(&dusk.light));
    s.light = dusk.bloom;
    let img = render_checked(&mut s.build());
    save("bloom_golden.png", &img);
    golden("bloom_256.png", &img);
}

#[test]
#[ignore = "writes the pictures of the PR: SF_SHOTS_DIR=<dir> SF_BLOOM_SETTINGS=\"strength,gain;...\""]
fn pictures_for_the_pr() {
    let dir = std::env::var_os("SF_SHOTS_DIR").expect("SF_SHOTS_DIR");
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let settings: Vec<(f32, f32)> = std::env::var("SF_BLOOM_SETTINGS")
        .unwrap_or("0.6,2.0".into())
        .split(';')
        .map(|p| {
            let v: Vec<f32> = p.split(',').map(|x| x.parse().unwrap()).collect();
            (v[0], v[1])
        })
        .collect();
    let objects = [
        ground(),
        boxed(-5.0, -2.0, 2.0, 3.0, 2.0, [0.5, 0.45, 0.4]),
        boxed(4.0, -4.0, 2.0, 5.0, 2.0, [0.35, 0.4, 0.3]),
        boxed(-1.0, 3.0, 1.4, 0.8, 1.0, [0.7, 0.1, 0.08]),
        boxed(2.5, 2.0, 1.4, 0.8, 1.0, [0.12, 0.3, 0.55]),
    ];
    // Game-sized: a bullet flash 28 px, a cannon flash 3 x 50 px, fire 64 px, an explosion of overlapping 64 px discs.
    let mut effects = vec![
        glow(Vec3::new(-1.0, 0.9, 3.0), 28.0, [1.0, 0.89, 0.59]),
        glow(Vec3::new(2.5, 0.9, 2.0), 50.0, [1.0, 0.78, 0.43]),
        glow(Vec3::new(2.9, 0.9, 2.1), 40.0, [1.0, 0.78, 0.43]),
        glow(Vec3::new(4.0, 3.0, -4.0), 64.0, [1.0, 0.59, 0.2]),
    ];
    for i in 0..9 {
        let a = i as f32 * 0.7;
        effects.push(glow(
            Vec3::new(
                -5.0 + a.cos() * 1.2,
                1.0 + (i % 3) as f32 * 0.5,
                -1.0 + a.sin() * 1.2,
            ),
            50.0 + (i % 4) as f32 * 6.0,
            [1.0, 0.55, 0.2],
        ));
    }
    for light_name in ["day", "dusk"] {
        let preset = LightLook::embedded().preset(light_name).unwrap().clone();
        let mut s = Setup::new(&objects, &effects);
        s.lighting = Some(Lighting::from_params(&preset.light));
        let mut r = s.build();
        let img = render_checked(&mut r);
        image::write_png(&dir.join(format!("{light_name}_off.png")), &img).unwrap();
        r.set_bloom(Some(look())).unwrap();
        for (st, g) in &settings {
            r.set_bloom_light(BloomLight {
                strength: *st,
                gain: *g,
                scene: sf_data::light_look::SceneBloom::OFF,
            });
            let img = render_checked(&mut r);
            image::write_png(&dir.join(format!("{light_name}_s{st}_g{g}.png")), &img).unwrap();
        }
    }
}

#[test]
fn the_halo_beyond_its_reach_is_inside_the_readability_budget() {
    // `sf_render::bloom::HALO_BUDGET`: the linear light every shipped light's limits still hold under
    // (`terrain_readability.rs` reads the same constant).
    const HALO_BUDGET: f32 = sf_render::bloom::HALO_BUDGET;
    // The most light the pool puts in one place: `effects.ron` `explosion_large` has 14 particles, capped at
    // 64 px; all 14 at the cap, overlapping. And two such explosions side by side.
    let explosion = |cx: f32| {
        (0..14).map(move |i| {
            let a = i as f32 * 0.45;
            glow(
                Vec3::new(
                    cx + a.cos() * 1.2,
                    1.0 + (i % 3) as f32 * 0.5,
                    -1.0 + a.sin() * 1.2,
                ),
                64.0,
                [1.0, 0.55, 0.2],
            )
        })
    };
    let one: Vec<EffectInstance> = explosion(-5.0).collect();
    let two: Vec<EffectInstance> = explosion(-5.0).chain(explosion(-3.0)).collect();
    for (label, effects) in [("one explosion", one), ("two explosions", two)] {
        halo_case(label, &effects, HALO_BUDGET);
    }
}

fn halo_case(label: &str, effects: &[EffectInstance], budget: f32) {
    let vp = view(Vec3::ZERO, 14.0, 45.0);
    let objects = [ground()];
    let discs: Vec<(f32, f32, f32)> = effects
        .iter()
        .map(|g| {
            let (x, y) = pixel_of(vp, Vec3::from_array(g.position));
            (x as f32, y as f32, g.size_px * 0.5)
        })
        .collect();
    for name in ["neutral", "day", "overcast", "dusk"] {
        let l = light_of(name);
        let mut s = Setup::new(&objects, effects).on();
        s.light = l;
        let mut r = s.build();
        render_checked(&mut r);
        let (w, _, t) = read(&r, r.bloom_gpu().unwrap().up_level(0));
        let mut worst_far = 0.0_f32;
        let mut worst_near = 0.0_f32;
        for (i, p) in t.iter().enumerate() {
            let (x, y) = ((i as u32 % w * 4 + 2) as f32, (i as u32 / w * 4 + 2) as f32);
            let edge = discs
                .iter()
                .map(|(cx, cy, rad)| ((x - cx).hypot(y - cy) - rad).max(0.0))
                .fold(f32::MAX, f32::min);
            let halo = p[0].max(p[1]).max(p[2]) * l.strength;
            if edge >= 128.0 {
                worst_far = worst_far.max(halo);
            } else if edge >= 8.0 {
                worst_near = worst_near.max(halo);
            }
        }
        println!(
            "{label}, {name}: halo within 128 px of a glow up to {worst_near:.5}, beyond it {worst_far:.6}"
        );
        assert!(worst_near > 0.05, "{label}, {name}: the halo is there");
        assert!(worst_far <= budget, "{label}, {name}: {worst_far}");
    }
}

/// No glow is the old picture bit for bit also with everything else on: MSAA 4, the haze, the occlusion, a graded
/// look and a soft smoke puff (sweep of PR 257).
#[test]
fn no_glow_is_the_old_picture_with_msaa_haze_occlusion_grade_and_smoke() {
    let objects = [ground(), boxed(2.0, -3.0, 1.0, 1.0, 1.0, [0.9, 0.9, 0.9])];
    let shot = |bloom: bool| {
        let mut s = Setup::new(&objects, &[]);
        s.msaa = 4;
        if bloom {
            s = s.on();
        }
        let mut r = s.build();
        let grades = sf_data::grade_look::GradeLook::embedded();
        r.set_grade(*grades.preset("bleach").unwrap());
        r.set_focus_distance(Some(6.0));
        r.set_haze_light(LightLook::embedded().preset("day").unwrap().haze);
        r.set_haze(Some(sf_data::haze_look::HazeLook::test_look()))
            .unwrap();
        r.set_ao(Some(sf_data::ao_look::AoLook::embedded()))
            .unwrap();
        let smoke_look = sf_data::smoke_look::SmokeLook::embedded();
        let book = sf_render::smoke::Flipbook::placeholder(&smoke_look.placeholder);
        r.set_smoke_flipbook(&book, &smoke_look).unwrap();
        r.set_smoke(&[sf_render::smoke::SmokeInstance {
            position_size: [0.0, 1.0, -2.0, 6.0],
            tint: [0.5, 0.5, 0.5, 1000.0],
            anim: [5.0, 0.0, 0.0, 0.0],
        }]);
        let img = render_checked(&mut r);
        (img, r.draw_stats())
    };
    let (base, _) = shot(false);
    let (on, stats) = shot(true);
    assert_eq!(stats.bloom_passes, 0);
    assert!(stats.ao_passes > 0, "the occlusion is recorded");
    assert!(
        base.pixels == on.pixels,
        "{} pixels differ",
        differing(&base, &on)
    );
}

// ---------------------------------------------------------------------------------------------
// WP11.18a: the light of the scene itself

fn scene_bloom(share: f32) -> BloomLight {
    BloomLight {
        strength: 0.8,
        gain: 2.5,
        scene: sf_data::light_look::SceneBloom {
            threshold: 1.6,
            knee: 0.5,
            share,
        },
    }
}

/// A light that shows the colour of a level face as it is (sun and sky straight down, sum 1).
fn plain_light() -> Lighting {
    Lighting {
        direction: Vec3::new(0.0, -1.0, 0.0),
        color: Vec3::splat(0.7),
        ambient: Vec3::splat(0.3),
        ambient_ground: Vec3::splat(0.3),
        ..Lighting::default()
    }
}

#[test]
fn a_share_of_0_is_the_old_picture_and_records_nothing() {
    let objects = [ground(), boxed(0.0, 0.0, 1.0, 0.2, 1.0, [3.0; 3])];
    let base = render_checked(&mut Setup::new(&objects, &[]).build());
    let mut s = Setup::new(&objects, &[]).on();
    s.light = scene_bloom(0.0);
    let mut r = s.build();
    let img = render_checked(&mut r);
    assert!(base.pixels == img.pixels, "{}", differing(&base, &img));
    assert_eq!(r.draw_stats().bloom_passes, 0);
}

/// A patch of light 3.0 blooms without a glow source, level 0 holds what the CPU copy says, the ground at 0.3 writes
/// nothing, and the halo more than 128 px from every pixel over the threshold is inside the readability budget.
#[test]
fn a_patch_over_the_threshold_blooms_and_its_halo_stays_in_the_budget() {
    let light = scene_bloom(0.25);
    for msaa in [1, 4] {
        let objects = [ground(), boxed(0.0, 0.0, 2.0, 0.2, 2.0, [3.0; 3])];
        let mut s = Setup::new(&objects, &[]);
        s.lighting = Some(plain_light());
        s.msaa = msaa;
        let base = render_checked(&mut s.build());
        s.light = light;
        let mut r = s.on().build();
        let img = render_checked(&mut r);
        assert_eq!(r.draw_stats().bloom_passes, 7, "no glow source is needed");
        let gpu = r.bloom_gpu().unwrap();
        let (w, _, level0) = read(&r, gpu.down_level(0));
        let want = sf_render::bloom::bright(&light.scene, [3.0; 3])[0];
        let (cx, cy) = pixel_of(view(Vec3::ZERO, 14.0, 45.0), Vec3::new(0.0, 0.2, 0.0));
        let centre = level0[(cy / 4 * w + cx / 4) as usize];
        println!("msaa {msaa}: level 0 at the patch {centre:?}, wanted {want:.4}");
        assert!((centre[0] - want).abs() < 0.01, "{centre:?} against {want}");
        assert_eq!(level0[0], [0.0; 3], "the ground does not bloom");
        // The halo, from the nearest texel that has light over the threshold.
        let lit: Vec<(f32, f32)> = level0
            .iter()
            .enumerate()
            .filter(|(_, p)| p[0] > 0.0)
            .map(|(i, _)| ((i as u32 % w * 4 + 2) as f32, (i as u32 / w * 4 + 2) as f32))
            .collect();
        let (_, _, halo) = read(&r, gpu.up_level(0));
        let (mut near, mut far) = (0.0_f32, 0.0_f32);
        for (i, p) in halo.iter().enumerate() {
            let (x, y) = ((i as u32 % w * 4 + 2) as f32, (i as u32 / w * 4 + 2) as f32);
            let edge = lit
                .iter()
                .map(|(a, b)| (x - a).hypot(y - b))
                .fold(f32::MAX, f32::min);
            let h = p[0].max(p[1]).max(p[2]) * light.strength;
            if edge >= 128.0 {
                far = far.max(h);
            } else if edge >= 8.0 {
                near = near.max(h);
            }
        }
        println!(
            "msaa {msaa}: {} lit texels, halo within 128 px up to {near:.4}, beyond it {far:.6}",
            lit.len()
        );
        assert!(lit.len() > 100 && near > 0.01, "the patch has a halo");
        assert!(far <= sf_render::bloom::HALO_BUDGET, "{far}");
        assert!(differing(&base, &img) > 500, "and the picture shows it");
    }
}
