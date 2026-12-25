//! The craters with relief (WP11.20c) for people to look at, and what they cost. Ignored unless asked: they assert nothing.
//!
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test gpu crater_pictures::shelled -- --ignored --test-threads 1` writes a shelled field
//! on grass, on a road, on mud, on rock and at the water, at three zooms, under a low and a high sun, with the flat craters of
//! before (`_flat`) and with relief. `SF_SHOT` keeps only the pictures whose name holds that text.
//! `crater_pictures::what_the_craters_cost` prints GPU times of the same field, by turns.

use std::path::PathBuf;

use sf_data::decal_look::DecalLook;
use sf_data::grade_look::GradeLook;
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_data::terrain::TerrainTypes;
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::camera::DVec2;
use sf_render::decal::{DecalAtlas, DecalBook, DecalInstance, mix_bits};
use sf_render::glb::{self, AxisConvention};
use sf_render::scene::Lighting;
use sf_render::sun_shadow::SunShadow;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
use sf_render::tufts::{TuftBlocker, TuftSet};
use sf_render::{
    Camera, CameraConfig, Frustum, GpuOptions, Instancer, Motion, Renderer, ShadowClass, Style,
    TerrainGround, UnitId,
};

const W: u32 = 1920;
const H: u32 = 1080;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// The middle of a stretch of `kind` near the middle of the map, metres: the cell with most of its own kind round it when
/// `whole`, else with half.
fn place(map: &Map, kind: &str, whole: bool) -> [f32; 2] {
    let id = TerrainTypes::embedded().id_of(kind).unwrap();
    let t = map.terrain().unwrap();
    let (w, h) = (t.width() as i32, t.height() as i32);
    let mut best = (f32::MIN, [0.0; 2]);
    for z in 8..h - 8 {
        for x in 8..w - 8 {
            let n = (0..49)
                .filter(|i| {
                    let (a, b) = (x + i % 7 - 3, z + i / 7 - 3);
                    t.ids()[(b * w + a) as usize] == id
                })
                .count() as f32;
            let score = if whole { n } else { -(n - 20.0).abs() };
            let off = ((x - w / 2) as f32).hypot((z - h / 2) as f32);
            let score = score - 0.05 * off;
            if score > best.0 {
                best = (score, [x as f32 * 4.0 + 2.0, z as f32 * 4.0 + 2.0]);
            }
        }
    }
    best.1
}

struct Field {
    r: Renderer,
    map: Map,
    inst: Instancer,
    flat: DecalBook,
    relief: DecalBook,
}

impl Field {
    fn new(map: &str, tufts: bool) -> Field {
        let assets = assets();
        let map = Map::load(&assets.join("maps").join(map)).unwrap();
        let mut r = Renderer::headless(W, H, &GpuOptions::test_hardware())
            .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
        r.set_scene(&[]);
        r.set_msaa(4);
        r.set_surface_look(sf_data::surface_look::SurfaceLook::embedded());
        r.set_terrain_splat(Some(SplatSet::load(&assets, SPLAT_MANIFEST_PATH).unwrap()));
        if tufts {
            let set = TuftSet::load(&assets, "terrain/tufts/tufts_manifest.ron").unwrap();
            r.set_terrain_tufts(Some(set));
        }
        r.set_terrain(&map);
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
        let look = DecalLook::embedded();
        let mut old = look.clone();
        old.relief.enabled = false;
        let (atlas, why) = DecalAtlas::load(&look, &assets);
        assert_eq!(why, None);
        r.set_decal_atlas(&atlas).unwrap();
        Field {
            r,
            map,
            inst,
            flat: DecalBook::new(&old, &atlas),
            relief: DecalBook::new(&look, &atlas),
        }
    }

    fn light(&mut self, name: &str) {
        let look = LightLook::embedded();
        let p = look.preset(name).unwrap();
        self.r.set_lighting(Lighting::from_params(&p.light));
        self.r
            .set_grade(*GradeLook::embedded().preset(&p.grade).unwrap());
        let sun = SunShadow::from_params(&p.shadow, &look.shadow_map);
        self.r.set_sun_shadow(Some(sun));
    }

    /// `n` shells within `half` metres of `at`, the sizes the weapons of the game give.
    fn shell(&mut self, at: [f32; 2], half: [f32; 2], n: u32) {
        let ground = TerrainGround::new(&self.map);
        for book in [&mut self.flat, &mut self.relief] {
            book.clear();
            for i in 0..n {
                let part = |k: u32| mix_bits(i * 7 + k + 900) as f32 / u32::MAX as f32 * 2.0 - 1.0;
                let pos = [at[0] + part(1) * half[0], at[1] + part(2) * half[1]];
                let size = [5.4, 5.4, 5.4, 6.0, 3.0][i as usize % 5];
                book.add_crater(pos, size, 0.0, &ground);
            }
            book.build(0.0, None);
        }
    }

    /// The decals and the bare ground of one of the two books.
    fn marks(&mut self, relief: bool) -> Vec<DecalInstance> {
        let book = if relief {
            &mut self.relief
        } else {
            &mut self.flat
        };
        let bare: Vec<_> = book
            .bare_discs()
            .map(|(at, r)| TuftBlocker::disc(at, r))
            .collect();
        self.r.set_tuft_blockers(&bare);
        book.build(0.0, None).to_vec()
    }

    /// Tanks and riflemen beside and in the first craters, of both players.
    fn units(&mut self, at: [f32; 2]) {
        let spots: Vec<[f32; 2]> = self.relief.marks().iter().map(|m| m.pos).collect();
        let near = |k: usize| {
            let mut s = spots.clone();
            s.sort_by(|a, b| {
                let d = |p: &[f32; 2]| (p[0] - at[0]).hypot(p[1] - at[1]);
                d(a).total_cmp(&d(b))
            });
            s[k % s.len()]
        };
        let put = [
            (0u16, 0u8, near(1), [4.5, 1.0], 20u8),
            (1, 1, near(3), [0.0, 0.0], 150),
            (2, 0, near(0), [0.3, 0.2], 40),
            (2, 0, near(0), [2.6, 1.6], 60),
            (3, 1, near(2), [0.0, 0.4], 200),
            (3, 1, near(2), [-2.8, 0.6], 170),
            (3, 1, near(4), [0.8, 0.0], 100),
            (2, 0, near(5), [-0.6, 0.2], 90),
        ];
        let motions: Vec<Motion> = put
            .iter()
            .enumerate()
            .map(|(i, &(shape, player, c, off, f))| {
                let p = Vec2::new(
                    metres_to_cells(c[0] + off[0]),
                    metres_to_cells(c[1] + off[1]),
                );
                let class = if shape < 2 {
                    ShadowClass::Vehicle
                } else {
                    ShadowClass::Infantry
                };
                Motion::from_fixed(shape, player, p, p, Facing::new(f), Facing::new(f))
                    .with_shadow_class(class)
                    .with_id(UnitId::from_parts(i as u32 + 1, 0))
            })
            .collect();
        self.inst.update_tick(motions);
    }

    fn view(&mut self, at: [f32; 2], zoom: f64) {
        let cfg = CameraConfig {
            map_size: DVec2::new(f64::from(self.map.width()), f64::from(self.map.height())),
            ..CameraConfig::default()
        };
        let mut cam = Camera::new(cfg, W, H);
        cam.set_zoom(zoom);
        cam.set_focus(DVec2::new(f64::from(at[0]), f64::from(at[1])));
        let vp = cam.view_proj();
        self.r.set_view_proj(vp);
        let map = &self.map;
        self.inst.build(&Frustum::from_view_proj(vp), 0.0, |x, z| {
            map.height_at(x, z)
        });
        self.r.upload_units(&self.inst);
        let shadows = self.inst.shadow_instances().to_vec();
        self.r.set_shadows(&shadows);
    }
}

#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn shelled_fields() {
    let dir = PathBuf::from(std::env::var_os("SF_SAVE_SHOTS").expect("set SF_SAVE_SHOTS"));
    std::fs::create_dir_all(&dir).unwrap();
    let only = std::env::var("SF_SHOT").unwrap_or_default();
    let mut f = Field::new("m2", true);
    let places = [
        ("grass", "grass", true),
        ("mud", "grass", true),
        ("road", "road", false),
        ("rock", "rock", false),
        ("water", "water", false),
    ];
    for (name, kind, whole) in places {
        let at = place(&f.map, kind, whole);
        f.r.fill_terrain_wear(if name == "mud" { 138 } else { 0 });
        f.shell(at, [34.0, 24.0], 46);
        f.units(at);
        for light in ["low_dusk", "clear_day"] {
            for zoom in [0.12, 0.30, 0.55] {
                for relief in [false, true] {
                    let kind = if relief { "relief" } else { "flat" };
                    let file = format!("{name}_{light}_{:03.0}_{kind}.png", zoom * 100.0);
                    if !file.contains(&only) {
                        continue;
                    }
                    f.light(light);
                    let marks = f.marks(relief);
                    f.r.set_decals(&marks);
                    f.view(at, zoom);
                    let img = f.r.render_to_image().unwrap();
                    sf_render::image::write_png(&dir.join(file), &img).unwrap();
                }
            }
        }
    }
}

/// The median and the 99th percentile of the scene pass and of the frame, ms, of `n` frames after a warm-up.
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
fn what_the_craters_cost() {
    let mut f = Field::new("m2", true);
    if !f.r.enable_gpu_timing() {
        println!("the adapter has no timestamp queries: nothing measured");
        return;
    }
    let at = place(&f.map, "grass", true);
    f.light("low_dusk");
    let mut tag = 0;
    for (n, half) in [(20, [30.0, 20.0]), (60, [30.0, 20.0]), (200, [45.0, 30.0])] {
        f.shell(at, half, n);
        f.units(at);
        for zoom in [0.12, 0.30, 0.55] {
            // none, flat, relief, by turns.
            let mut all: [Vec<[[f64; 2]; 2]>; 3] = Default::default();
            for _ in 0..10 {
                for (k, out) in all.iter_mut().enumerate() {
                    let marks = f.marks(k == 2);
                    f.r.set_decals(if k == 0 { &[] } else { &marks });
                    f.view(at, zoom);
                    out.push(times(&mut f.r, &mut tag, 40));
                }
            }
            let mid = |v: &[[[f64; 2]; 2]], a: usize, b: usize| {
                let mut v: Vec<f64> = v.iter().map(|t| t[a][b]).collect();
                v.sort_by(f64::total_cmp);
                v[v.len() / 2]
            };
            for (name, v) in ["none", "flat", "relief"].iter().zip(&all) {
                println!(
                    "{n:>3} shells zoom {zoom:.2} {name:>6}: scene {:.3} (p99 {:.3}) frame {:.3} (p99 {:.3})",
                    mid(v, 0, 0),
                    mid(v, 0, 1),
                    mid(v, 1, 0),
                    mid(v, 1, 1)
                );
            }
        }
    }
}
