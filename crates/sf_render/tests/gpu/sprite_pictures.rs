//! The effect sprites and the light of a flash (WP11.11q1b) for people to look at, and what they cost. Ignored unless
//! asked: the pictures assert nothing.
//!
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test gpu sprite_pictures::<test> -- --ignored --test-threads 1` writes the
//! light alone (`the_light_alone`), every entry of the sheet (`every_entry`), a fight put together by hand
//! (`a_fight`) and small sprites over a zoom series (`small_sprites`). `sprite_pictures::what_a_full_load_costs` prints GPU
//! times with and without half a screen of sprites, by turns.

use std::path::PathBuf;

use glam::{Mat4, Vec3};
use sf_data::ao_look::AoLook;
use sf_data::bloom_look::BloomLook;
use sf_data::foliage_look::FoliageLook;
use sf_data::grade_look::GradeLook;
use sf_data::haze_look::HazeLook;
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_data::terrain::TerrainTypes;
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::camera::DVec2;
use sf_render::foliage::WindFrame;
use sf_render::glb::{self, AxisConvention};
use sf_render::image::{Rgba8, write_png};
use sf_render::scene::Lighting;
use sf_render::sprite::{FxLight, SpriteInstance, SpriteSheet, Turn, full_load};
use sf_render::sun_shadow::SunShadow;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
use sf_render::tufts::TuftSet;
use sf_render::{
    Camera, CameraConfig, Frustum, GpuOptions, Instancer, Motion, Renderer, ShadowClass, Style,
    UnitId,
};

use crate::sprite_gpu::shipped_sheet;

const W: u32 = 1920;
const H: u32 = 1080;
const HEAVY: u16 = 0;
const LIGHT: u16 = 1;
const RIFLE_M: u16 = 2;
const RIFLE_V: u16 = 3;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn shots() -> PathBuf {
    let dir = PathBuf::from(std::env::var_os("SF_SAVE_SHOTS").expect("set SF_SAVE_SHOTS"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A stretch of grass of the map with the looks of the game, units on it, and the sheet.
struct Stage {
    r: Renderer,
    map: Map,
    inst: Instancer,
    sheet: SpriteSheet,
    middle: Vec3,
    light: Vec3,
    vp: Mat4,
}

impl Stage {
    fn new() -> Stage {
        let assets = assets();
        let map = Map::load(&assets.join("maps/m2")).unwrap();
        let mut r = Renderer::headless(W, H, &GpuOptions::test_hardware())
            .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
        r.set_scene(&[]);
        r.set_msaa(4);
        r.set_surface_look(sf_data::surface_look::SurfaceLook::embedded());
        r.set_terrain_splat(Some(SplatSet::load(&assets, SPLAT_MANIFEST_PATH).unwrap()));
        let tufts = TuftSet::load(&assets, "terrain/tufts/tufts_manifest.ron").unwrap();
        r.set_terrain_tufts(Some(tufts));
        r.set_terrain(&map);
        r.set_ao(Some(AoLook::embedded())).unwrap();
        r.set_haze(Some(HazeLook::embedded())).unwrap();
        r.set_bloom(Some(BloomLook::embedded())).unwrap();
        r.set_wind(WindFrame::new(&FoliageLook::embedded(), 1.3, 0.1));
        let sheet = shipped_sheet();
        r.set_sprite_sheet(Some(&sheet)).unwrap();
        let models: Vec<_> = [
            "meridian_heavy_tank",
            "veyran_light_tank",
            "meridian_rifleman",
            "veyran_rifleman",
        ]
        .iter()
        .map(|s| {
            let path = assets.join(format!("set_v6/{s}.glb"));
            glb::load_glb_file(&path, &AxisConvention::ENGINE).unwrap()
        })
        .collect();
        let size = (map.width() as f32, map.height() as f32);
        let mut inst = Instancer::new(Style::embedded(), size);
        inst.set_models(glb::model_set(&models, &[60.0, 30.0]).unwrap());
        let at = grass(&map);
        let middle = Vec3::new(at[0], map.height_at(at[0], at[1]), at[1]);
        Stage {
            r,
            map,
            inst,
            sheet,
            middle,
            light: Vec3::ONE,
            vp: Mat4::IDENTITY,
        }
    }

    fn light(&mut self, name: &str) {
        let look = LightLook::embedded();
        let p = look.preset(name).unwrap();
        let lighting = Lighting::from_params(&p.light);
        self.light = lighting.lit(Vec3::Y);
        self.r.set_lighting(lighting);
        self.r
            .set_grade(*GradeLook::embedded().preset(&p.grade).unwrap());
        self.r
            .set_sun_shadow(Some(SunShadow::from_params(&p.shadow, &look.shadow_map)));
        self.r.set_haze_light(p.haze);
        self.r.set_bloom_light(p.bloom);
        self.r.set_flash(p.flash);
    }

    /// Units at metres from the middle: shape, player, place, facing.
    fn units(&mut self, put: &[(u16, u8, [f32; 2], u8)]) {
        let motions: Vec<Motion> = put
            .iter()
            .enumerate()
            .map(|(i, &(shape, player, off, facing))| {
                let p = Vec2::new(
                    metres_to_cells(self.middle.x + off[0]),
                    metres_to_cells(self.middle.z + off[1]),
                );
                let class = if shape < RIFLE_M {
                    ShadowClass::Vehicle
                } else {
                    ShadowClass::Infantry
                };
                let f = Facing::new(facing);
                Motion::from_fixed(shape, player, p, p, f, f)
                    .with_shadow_class(class)
                    .with_id(UnitId::from_parts(i as u32 + 1, 0))
            })
            .collect();
        self.inst.update_tick(motions);
    }

    /// The point `off` metres from the middle (x, up from the ground, z).
    fn at(&self, off: [f32; 3]) -> Vec3 {
        let (x, z) = (self.middle.x + off[0], self.middle.z + off[2]);
        Vec3::new(x, self.map.height_at(x, z) + off[1], z)
    }

    /// The muzzle of unit `i` (from 0) of the last [`Stage::units`].
    fn muzzle(&self, i: u32) -> Vec3 {
        let ground = |x: f32, z: f32| self.map.height_at(x, z);
        self.inst
            .anchor_world(i + 1, "muzzle", 0, 0.0, ground)
            .map_or_else(|| panic!("unit {i} has no muzzle"), Vec3::from_array)
    }

    fn view(&mut self, off: [f32; 2], zoom: f64) {
        let cfg = CameraConfig {
            map_size: DVec2::new(f64::from(self.map.width()), f64::from(self.map.height())),
            ..CameraConfig::default()
        };
        let mut cam = Camera::new(cfg, W, H);
        cam.set_zoom(zoom);
        cam.set_focus(DVec2::new(
            f64::from(self.middle.x + off[0]),
            f64::from(self.middle.z + off[1]),
        ));
        self.vp = cam.view_proj();
        self.r.set_view_proj(self.vp);
        let map = &self.map;
        self.inst
            .build(&Frustum::from_view_proj(self.vp), 0.0, |x, z| {
                map.height_at(x, z)
            });
        self.r.upload_units(&self.inst);
        let shadows = self.inst.shadow_instances().to_vec();
        self.r.set_shadows(&shadows);
    }

    fn entry(&self, name: &str) -> usize {
        self.sheet.index_of(name).unwrap()
    }

    /// The colour of a sprite of `name` in the light of the scene.
    fn colour(&self, name: &str, tint: [f32; 3], fade: f32) -> [f32; 4] {
        self.sheet.entries[self.entry(name)].colour(tint, fade, self.light.to_array())
    }

    fn free(&self, name: &str, at: Vec3, scale: f32, angle: f32, frame: f32) -> SpriteInstance {
        SpriteInstance::free(self.entry(name), at, scale, angle).frame(frame)
    }

    fn up(&self, name: &str, at: Vec3, scale: f32, frame: f32, lean: f32) -> SpriteInstance {
        SpriteInstance::upright(self.entry(name), at, scale, false, lean).frame(frame)
    }

    fn along(&self, name: &str, at: Vec3, scale: f32, axis: Vec3, frame: f32) -> SpriteInstance {
        SpriteInstance::along(self.entry(name), at, scale, axis, false).frame(frame)
    }

    fn shot(&mut self, sprites: &[SpriteInstance], lights: &[FxLight]) -> Rgba8 {
        assert_eq!(self.r.set_sprites(sprites), 0);
        assert_eq!(self.r.set_fx_lights(lights), 0);
        self.r.render_to_image().unwrap()
    }
}

/// The middle of the most even grass near the middle of the map, metres.
fn grass(map: &Map) -> [f32; 2] {
    let id = TerrainTypes::embedded().id_of("grass").unwrap();
    let t = map.terrain().unwrap();
    let (w, h) = (t.width() as i32, t.height() as i32);
    let mut best = (f32::MIN, [0.0; 2]);
    for z in 8..h - 8 {
        for x in 8..w - 8 {
            let n = (0..121)
                .filter(|i| t.ids()[((z + i / 11 - 5) * w + x + i % 11 - 5) as usize] == id)
                .count();
            let off = ((x - w / 2) as f32).hypot((z - h / 2) as f32);
            let score = n as f32 - 0.05 * off;
            if score > best.0 {
                best = (score, [x as f32 * 4.0 + 2.0, z as f32 * 4.0 + 2.0]);
            }
        }
    }
    best.1
}

const LIGHTS: [&str; 2] = ["clear_day", "low_dusk"];
/// The light of a cannon, of a rifle and of a fire at their middle: `sprites.ron`, colour in linear light x strength.
const CANNON: [f32; 3] = [2.0, 1.16, 0.31];
const RIFLE: [f32; 3] = [1.0, 0.72, 0.30];
const FIRE: [f32; 3] = [0.8, 0.24, 0.04];

#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_light_alone() {
    let dir = shots();
    let mut s = Stage::new();
    s.units(&[(HEAVY, 0, [0.0, 0.0], 20), (HEAVY, 0, [22.0, 0.0], 20)]);
    for light in LIGHTS {
        s.light(light);
        for (ground, wear) in [("grass", 0), ("mud", 138)] {
            s.r.fill_terrain_wear(wear);
            for on in [false, true] {
                s.view([8.0, 0.0], 0.30);
                // At the muzzle of the first tank, over the ground, and beside the second tank.
                let lights = [
                    FxLight::new(s.muzzle(0), 7.0, CANNON),
                    FxLight::new(s.at([10.0, 1.0, 6.0]), 7.0, CANNON),
                    FxLight::new(s.at([24.0, 2.0, 4.0]), 7.0, CANNON),
                ];
                let img = s.shot(&[], if on { &lights } else { &[] });
                let on = if on { "on" } else { "off" };
                let name = format!("light_{light}_{ground}_030_{on}.png");
                write_png(&dir.join(name), &img).unwrap();
            }
        }
    }
}

/// Every entry in rows on the ground, or before a grey card: books in eight frames, the others in all their variants.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn every_entry() {
    let dir = shots();
    let mut s = Stage::new();
    let mut grey = Vec::new();
    for light in LIGHTS {
        s.light(light);
        // Close by the rows do not fit: four views.
        for (zoom, off, part) in [
            (0.12, [-13.0, -10.0], "_a"),
            (0.12, [12.0, -10.0], "_b"),
            (0.12, [-13.0, 9.0], "_c"),
            (0.12, [12.0, 9.0], "_d"),
            (0.30, [0.0, 0.0], ""),
            (0.60, [0.0, 0.0], ""),
        ] {
            s.view(off, zoom);
            let mut sprites = Vec::new();
            let mut z = -15.0;
            for (k, e) in s.sheet.entries.clone().iter().enumerate() {
                let n = if e.is_book() { 8 } else { e.frames };
                let small = matches!(e.name.as_str(), "chunk" | "spark" | "ember");
                // The small ones and the flashes stand together on the last lines.
                let (x0, gap, line) = match e.name.as_str() {
                    "chunk" => (-26.0, 1.2, 14.0),
                    "spark" => (-14.0, 1.6, 14.0),
                    "ember" => (-6.0, 1.0, 14.0),
                    "dot" => (0.0, 2.0, 14.0),
                    "muzzle_rifle" => (-26.0, 2.2, 17.5),
                    "muzzle_machine_gun" => (-15.0, 2.4, 17.5),
                    "muzzle_cannon" => (-3.0, 5.0, 17.5),
                    _ => {
                        z += if e.name == "earth" { 0.0 } else { 6.0 };
                        (-26.0, 7.0, z)
                    }
                };
                for i in 0..n {
                    let at = s.at([x0 + gap * i as f32, 1.0, line]);
                    let frame = if e.is_book() {
                        i as f32 * (e.frames - 1) as f32 / 7.0
                    } else {
                        i as f32
                    };
                    let sprite = match e.turn {
                        Turn::Along => SpriteInstance::along(k, at, 1.0, Vec3::X, false),
                        Turn::Upright => SpriteInstance::upright(k, at, 1.0, false, 0.0),
                        Turn::Free => SpriteInstance::free(k, at, 1.0, 0.0),
                    };
                    let scale = if small { 2.0 } else { 1.0 };
                    let mut sprite =
                        sprite
                            .frame(frame)
                            .colour(e.colour([1.0; 3], 1.0, s.light.to_array()));
                    sprite.pos_scale[3] = scale;
                    sprites.push(sprite);
                }
            }
            let name =
                |ground: &str| format!("entries_{ground}_{light}_{:03.0}{part}.png", zoom * 100.0);
            let img = s.shot(&sprites, &[]);
            write_png(&dir.join(name("ground")), &img).unwrap();
            grey.push((name("grey"), s.vp, sprites));
        }
    }
    // The same before a grey background: another renderer, with no ground and no look. One at a time.
    let sheet = s.sheet.clone();
    drop(s);
    let mut r = Renderer::headless(W, H, &GpuOptions::test_hardware()).unwrap();
    r.set_scene(&[]);
    r.set_background([118; 3]);
    r.set_sprite_sheet(Some(&sheet)).unwrap();
    for (name, vp, sprites) in grey {
        r.set_view_proj(vp);
        r.set_sprites(&sprites);
        write_png(&dir.join(name), &r.render_to_image().unwrap()).unwrap();
    }
}

/// A moment of a fight, put together by hand.
fn fight(s: &Stage) -> (Vec<SpriteInstance>, Vec<FxLight>) {
    let axis = |f: u8| {
        let (z, x) = (f32::from(f) / 256.0 * std::f32::consts::TAU).sin_cos();
        Vec3::new(x, 0.0, z)
    };
    let (mut sprites, mut lights) = (Vec::new(), Vec::new());
    let plain = [1.0; 3];
    // The cannon of the first tank: flash, two puffs of powder smoke, dust under the barrel, its light.
    let m = s.muzzle(0);
    let a = axis(12);
    sprites.push(s.along("muzzle_cannon", m, 1.0, a, 0.0));
    let powder = s.colour("wisp", [0.62, 0.60, 0.57], 0.5);
    sprites.push(s.up("wisp", m + a * 2.6, 0.7, 1.2, 0.3).colour(powder));
    sprites.push(
        s.up("wisp", m + a * 1.2 + Vec3::Y * 0.4, 0.5, 0.6, 0.3)
            .colour(powder),
    );
    let under = m + a * 1.5;
    let under = Vec3::new(under.x, s.map.height_at(under.x, under.z) + 0.2, under.z);
    let soil = s.colour("dust", [0.8, 0.72, 0.6], 0.6);
    sprites.push(s.up("dust", under, 1.3, 1.5, 0.0).colour(soil));
    lights.push(FxLight::new(m + a * 1.5, 7.0, CANNON));
    // The machine gun of the light tank and the rifles.
    let m = s.muzzle(1);
    sprites.push(s.along("muzzle_machine_gun", m, 1.0, axis(140), 1.0));
    lights.push(FxLight::new(m + axis(140) * 0.5, 3.0, RIFLE));
    for (i, facing, variant) in [(3, 5, 0), (4, 10, 1), (5, 0, 2), (6, 130, 3), (8, 120, 0)] {
        let m = s.muzzle(i);
        sprites.push(s.along("muzzle_rifle", m, 1.0, axis(facing), variant as f32));
        lights.push(FxLight::new(m + axis(facing) * 0.4, 2.5, RIFLE));
        // A tracer on its way.
        let on = m + axis(facing) * (6.0 + 2.0 * variant as f32);
        sprites.push(s.along("spark", on, 2.5, axis(facing), (variant % 4) as f32));
    }
    // Two shells: one that just hit, one half a second old.
    for (off, age, fire) in [
        ([-7.0, 0.0, -7.0], 0.12, true),
        ([9.0, 0.0, 9.0], 0.36, false),
    ] {
        let at = s.at(off);
        let earth = &s.sheet.entries[s.entry("earth")];
        let soil = s.colour("earth", [0.9, 0.85, 0.78], 1.0);
        sprites.push(
            s.up("earth", at, 0.9, earth.frame_at(age), 0.0)
                .colour(soil),
        );
        for k in 0..8 {
            let way = axis((k * 32) as u8);
            let far = 7.0 * age + 0.6 * (k % 3) as f32;
            let up = 1.0 + 9.0 * age - 9.8 * age * age + 0.5 * (k % 2) as f32;
            let stone = s.colour("chunk", plain, 1.0);
            sprites.push(
                s.free(
                    "chunk",
                    at + way * far + Vec3::Y * up,
                    0.9,
                    k as f32,
                    k as f32,
                )
                .colour(stone),
            );
        }
        if fire {
            sprites.push(s.free("fireball", at + Vec3::Y * 0.7, 0.8, 0.4, age / 0.05));
            lights.push(FxLight::new(at + Vec3::Y, 10.0, CANNON));
        } else {
            let brown = s.colour("wisp", [0.42, 0.35, 0.27], 0.6);
            sprites.push(
                s.up("wisp", at + Vec3::Y * 2.0, 1.6, 2.0, 0.8)
                    .colour(brown),
            );
        }
    }
    // The burning tank: tongues on the hull, embers over it, black smoke that leans in the wind.
    let on = s.at([13.0, 1.7, -4.0]);
    for (off, scale, frame) in [
        ([-1.2, 0.0, 0.2], 1.0, 2.3),
        ([0.2, 0.3, -0.1], 1.3, 7.7),
        ([1.3, -0.1, 0.3], 0.8, 12.4),
    ] {
        sprites.push(s.up("flame", on + Vec3::from_array(off), scale, frame, 0.5));
    }
    for k in 0..5 {
        let up = 1.2 + 0.7 * k as f32;
        let off = Vec3::new(
            0.5 * (k % 3) as f32 - 0.4 + 0.25 * up,
            up,
            0.3 * (k % 2) as f32,
        );
        sprites.push(s.free("ember", on + off, 1.4, k as f32, (k % 4) as f32));
    }
    let wind = {
        let w = WindFrame::new(&FoliageLook::embedded(), 1.3, 0.1).wind;
        Vec3::new(w[0], 0.0, w[1])
    };
    for k in 0..18 {
        let age = k as f32 * 0.28;
        let up = 1.6 + 1.7 * age;
        let away = wind * (0.14 * age * age + 0.4 * age);
        let side = Vec3::new(0.35, 0.0, 0.2) * if k % 2 == 0 { 1.0 } else { -1.0 };
        let fade = 0.95 * (1.0 - age / 7.0);
        let soot = s.colour("wisp", [0.055, 0.05, 0.047], fade);
        let mut puff = s
            .up(
                "wisp",
                on + Vec3::Y * up + away + side,
                0.8 + 0.3 * age,
                0.4 + age * 0.7,
                0.5,
            )
            .colour(soot);
        puff.anim[2] = if k % 2 == 0 { 1.0 } else { -1.0 };
        sprites.push(puff);
    }
    lights.push(FxLight::new(on + Vec3::Y, 5.0, FIRE));
    (sprites, lights)
}

/// The units of the fight: shape, player, place, facing. The light tank at 2 burns.
const FIGHTERS: [(u16, u8, [f32; 2], u8); 9] = [
    (HEAVY, 0, [-15.0, 2.0], 12),
    (LIGHT, 1, [19.0, 4.0], 140),
    (LIGHT, 1, [13.0, -4.0], 100),
    (RIFLE_M, 0, [-10.0, 8.0], 5),
    (RIFLE_M, 0, [-11.5, 10.0], 10),
    (RIFLE_M, 0, [-12.0, -4.0], 0),
    (RIFLE_V, 1, [15.0, 11.0], 130),
    (RIFLE_V, 1, [17.0, 12.5], 128),
    (RIFLE_V, 1, [16.0, -9.0], 120),
];

#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn a_fight() {
    let dir = shots();
    let mut s = Stage::new();
    s.units(&FIGHTERS);
    for light in LIGHTS {
        s.light(light);
        for zoom in [0.12, 0.30] {
            s.view([2.0, 1.0], zoom);
            let (sprites, lights) = fight(&s);
            for on in [true, false] {
                let img = if on {
                    s.shot(&sprites, &lights)
                } else {
                    s.shot(&[], &[])
                };
                let name = format!(
                    "fight_{light}_{:03.0}{}.png",
                    zoom * 100.0,
                    if on { "" } else { "_off" }
                );
                write_png(&dir.join(name), &img).unwrap();
            }
        }
    }
}

/// The same small sprites while the camera pulls away in small steps: how much each one's light jumps from step to step.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn small_sprites() {
    let dir = shots();
    let mut s = Stage::new();
    s.light("low_dusk");
    let steps: Vec<f64> = (0..24).map(|i| 0.30 + 0.004 * f64::from(i)).collect();
    for name in ["muzzle_rifle", "spark", "ember", "wisp"] {
        let mut sums = Vec::new();
        let mut strip = Vec::new();
        for zoom in &steps {
            s.view([0.0, 0.0], *zoom);
            let bare = s.shot(&[], &[]);
            let at = s.at([0.0, 1.5, 0.0]);
            let sprite = if name == "wisp" {
                s.up(name, at, 0.4, 1.0, 0.0)
            } else {
                s.along(name, at, 1.0, Vec3::new(0.8, 0.0, 0.6), 0.0)
            };
            let img = s.shot(&[sprite], &[]);
            let (cx, cy) = (W / 2, H / 2);
            let mut sum = 0.0;
            for y in cy - 40..cy + 40 {
                for x in cx - 40..cx + 40 {
                    let (a, b) = (img.pixel(x, y), bare.pixel(x, y));
                    sum += (0..3)
                        .map(|k| (f64::from(a[k]) - f64::from(b[k])).abs())
                        .sum::<f64>();
                    strip.extend_from_slice(&a);
                }
            }
            sums.push(sum);
        }
        // What is left when the smooth shrinking is taken out: each step against the mean of its neighbours.
        let jumps: Vec<f64> = sums
            .windows(3)
            .map(|w| (w[1] / ((w[0] + w[2]) * 0.5).max(1.0) - 1.0).abs())
            .collect();
        let worst = jumps.iter().fold(0.0f64, |a, b| a.max(*b));
        let mean = jumps.iter().sum::<f64>() / jumps.len() as f64;
        println!(
            "{name}: a step differs {:.1} % on average, {:.1} % at worst",
            mean * 100.0,
            worst * 100.0
        );
        let img = Rgba8 {
            width: 80,
            height: 80 * steps.len() as u32,
            pixels: strip,
        };
        write_png(&dir.join(format!("small_{name}.png")), &img).unwrap();
    }
}

/// The median and the 99th percentile of the scene pass (the fx pass is in it) and of the bloom, ms, of `n` frames.
fn times(r: &mut Renderer, tag: &mut u64, n: usize) -> [[f64; 2]; 2] {
    let first = *tag + 12;
    let (mut scene, mut frame) = (Vec::new(), Vec::new());
    while scene.len() < n && *tag < first + 10 * n as u64 {
        r.set_gpu_frame_tag(*tag);
        *tag += 1;
        r.render().unwrap();
        let wait = sf_render::wgpu::PollType::wait_indefinitely();
        r.gpu().device.poll(wait).unwrap();
        for (_, t) in r.take_gpu_pass_times().into_iter().filter(|t| t.0 >= first) {
            scene.push(t.scene_ms);
            frame.push(t.frame_ms);
        }
    }
    [scene, frame].map(|mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        [v[v.len() / 2], v[v.len() * 99 / 100]]
    })
}

#[test]
#[ignore = "a measurement, run by hand on a real GPU"]
fn what_a_full_load_costs() {
    let mut s = Stage::new();
    if !s.r.enable_gpu_timing() {
        println!("the adapter has no timestamp queries: nothing measured");
        return;
    }
    s.light("low_dusk");
    let mut tag = 0;
    for zoom in [0.12, 0.30] {
        s.view([0.0, 0.0], zoom);
        let (sprites, lights) = full_load(&s.sheet, s.vp, (W, H), s.middle.y, 0.5, 0.5);
        println!(
            "zoom {zoom:.2}: {} sprites, {} lights",
            sprites.len(),
            lights.len()
        );
        // What costs: whole frames read the atlas once, not twice; one small sprite is what the pass costs by itself.
        let whole: Vec<_> = sprites.iter().map(|s| s.frame(s.anim[1].floor())).collect();
        let small = [s.free("chunk", s.at([0.0, 1.0, 0.0]), 1.0, 0.0, 0.0)];
        for pair in 0..3 {
            let mut got = Vec::new();
            for (name, a, b) in [
                ("off", &[][..], &[][..]),
                ("all", &sprites[..], &lights[..]),
                ("sprites", &sprites[..], &[][..]),
                ("lights", &[][..], &lights[..]),
                ("one tap", &whole[..], &[][..]),
                ("small", &small[..], &[][..]),
            ] {
                s.r.set_sprites(a);
                s.r.set_fx_lights(b);
                got.push((name, times(&mut s.r, &mut tag, 300)));
            }
            let off = got[0].1;
            for (name, t) in &got {
                println!(
                    "  pair {pair} {name:>8}: scene {:.3} (p99 {:.3}) frame {:.3} (p99 {:.3}); over off: frame {:+.3} (p99 {:+.3})",
                    t[0][0],
                    t[0][1],
                    t[1][0],
                    t[1][1],
                    t[1][0] - off[1][0],
                    t[1][1] - off[1][1]
                );
            }
        }
    }
}

/// What lights cost that lie on one spot and what small ones far apart cost: each light's quad sums all the lights before
/// it in the list, also those elsewhere. No budget is applied: the lights go to the renderer as they are.
#[test]
#[ignore = "a measurement, run by hand on a real GPU"]
fn what_many_lights_cost() {
    let mut s = Stage::new();
    if !s.r.enable_gpu_timing() {
        println!("the adapter has no timestamp queries: nothing measured");
        return;
    }
    s.light("low_dusk");
    s.view([0.0, 0.0], 0.30);
    let on_a_spot = |n: usize| -> Vec<FxLight> {
        (0..n)
            .map(|_| FxLight::new(s.at([6.0, 1.0, 4.0]), 7.0, CANNON))
            .collect()
    };
    let far_apart: Vec<FxLight> = (0..64)
        .map(|i| {
            let (x, z) = ((i % 8) as f32 * 4.0 - 14.0, (i / 8) as f32 * 4.0 - 14.0);
            FxLight::new(s.at([x, 1.0, z]), 1.5, CANNON)
        })
        .collect();
    let sets = [
        ("off", Vec::new()),
        ("16 on a spot", on_a_spot(16)),
        ("64 on a spot", on_a_spot(64)),
        ("64 small, apart", far_apart),
    ];
    let mut tag = 0;
    for pair in 0..3 {
        let mut got = Vec::new();
        for (name, lights) in &sets {
            s.r.set_fx_lights(lights);
            got.push((name, times(&mut s.r, &mut tag, 300)));
        }
        let off = got[0].1;
        for (name, t) in &got {
            println!(
                "  pair {pair} {name:>16}: frame {:.3} (p99 {:.3}); over off: {:+.3} (p99 {:+.3})",
                t[1][0],
                t[1][1],
                t[1][0] - off[1][0],
                t[1][1] - off[1][1]
            );
        }
    }
}
