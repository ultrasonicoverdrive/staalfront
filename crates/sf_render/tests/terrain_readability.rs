//! WP11.6e: units stay readable against every terrain type, measured on the shipped data.
//!
//! The unit side is the shipped glb models loaded by the engine's own loader (`glb::load_glb_file`:
//! the baked vertex colour times the material colour, in linear light), the visible body (every
//! non-team triangle the game camera sees, weighted by its area as projected toward the camera, at
//! the camera pitch of the zoom 0.30 and 0.12 views from `camera.ron`, over eight unit headings,
//! every level of detail) lit with the engine's default light (`scene::Lighting::default`, the same
//! `ambient + light * max(n.l, 0)` as `scene.wgsl`). The terrain side is the shipped texture of
//! each look (`TerrainLook::texture`, every ore level as well) lit as level ground the way
//! `terrain.wgsl` does. Colours are compared as CIE L*a*b* distance (dE76) of the colours that
//! reach the screen.
//!
//! Two things are held, per unit model, per level of detail and per terrain look:
//!
//! * the mean body colour is at least `MIN_MEAN_DE` from the mean terrain colour, and
//! * the share of the body (by area) that lies within `CLOSE_DE` of the terrain mean is at most
//!   `MAX_CLOSE_SHARE`: a hull that is two thirds sand and one third olive is allowed to have its
//!   olive parts close to olive grass, but not to be mostly olive-on-olive.
//!
//! The team stripes are held against the terrain as well (the four player colours of `units.ron`
//! as the engine draws them: full strength, the same lighting as a top face).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use sf_data::grade_look::{GradeLook, GradeParams};
use sf_data::light_look::LightLook;
use sf_render::glam::Vec3;
use sf_render::glb::{self, AxisConvention, LoadedModel};
use sf_render::scene::Lighting;
use sf_render::skin::TONED;
use sf_render::terrain_look::TerrainLooks;
use sf_render::texture::BaseTexture;

/// Mean body colour against mean terrain colour (dE76 of the rendered colours). 12 is a chosen
/// value, not a measured one: about five just-noticeable differences (dE 2.3), so two flat patches
/// read as two colours rather than two shades of one. It was set before the palette was tuned and is
/// not fitted to the measured minima (those are in the PR body and docs/art-style.md).
const MIN_MEAN_DE: f64 = 12.0;
/// A body triangle this close to the terrain mean counts as "close" (the same 12).
const CLOSE_DE: f64 = 12.0;
/// The most body area that may be close to the terrain: half. A hull with an olive trim may have
/// part of it near olive grass, never most of it.
const MAX_CLOSE_SHARE: f64 = 0.5;
/// The 5th-percentile texel of the terrain texture against the mean body colour.
const MIN_TEXEL_DE: f64 = 8.0;
/// A team stripe against the terrain mean: the stripes are saturated and bright, the terrain muted.
const MIN_STRIPE_DE: f64 = 30.0;
/// A unit paint (as a top face renders it) against a ground colour (as rendered).
const MIN_PAINT_DE: f64 = 12.0;
/// The grass mean against each of the two reference colours.
const REFERENCE_DE: f64 = 8.0;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

// ---------------------------------------------------------------------------------------------
// WP0.114g: what makes this program fast enough to run with every look package. Nothing here changes a printed
// number: a value is computed once and shared, on more than one thread, and rounded no further than before (only the
// close share adds its areas per colour instead of per face, so its last bits may differ).
// ---------------------------------------------------------------------------------------------

/// Values computed once per key and kept for the rest of the run. Two tests that ask for the same key at the same
/// time compute it once: the second waits; other keys do not wait.
///
/// The key must hold EVERY input the value depends on. A light or a grade goes in as its `Debug` text ([`bits`]),
/// never as the name of its preset: a dimmed or shaded light has the name of the light it came from.
struct Memo<V>(Mutex<BTreeMap<String, Arc<OnceLock<Arc<V>>>>>);

impl<V> Memo<V> {
    const fn new() -> Self {
        Self(Mutex::new(BTreeMap::new()))
    }

    fn get(&self, key: String, make: impl FnOnce() -> V) -> Arc<V> {
        let slot = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(key)
            .or_default()
            .clone();
        slot.get_or_init(|| Arc::new(make())).clone()
    }
}

/// A key that tells two values apart when any bit of any field differs: `Debug` prints every field, and a float as the
/// shortest text that reads back as the same float. So a type in a key must derive `Debug`, and an input that is not a
/// field of these types must be added to the key by hand.
fn bits(v: &impl std::fmt::Debug) -> String {
    format!("{v:?}")
}

/// `f` of every item, in the order of the items, on all the cores.
fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut out: Vec<(usize, R)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.min(items.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut own = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else {
                            return own;
                        };
                        own.push((i, f(item)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| {
                w.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

/// A hash for keys of a few small numbers (a colour in steps): the standard one costs more than what it looks up.
#[derive(Default)]
struct SmallHasher(u64);

impl std::hash::Hasher for SmallHasher {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(u64::from(*b));
        }
    }

    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

/// A map with a rendered colour in steps (1/255 or 1/1023 a channel) as its key.
type ColourMap<V> = std::collections::HashMap<u64, V, std::hash::BuildHasherDefault<SmallHasher>>;

/// A colour (sRGB, 0 to 1 and over) in whole steps of `1 / steps`.
fn in_steps(c: [f64; 3], steps: f64) -> [u16; 3] {
    c.map(|v| (v.max(0.0) * steps).round() as u16)
}

/// The three steps in one number.
fn packed(k: [u16; 3]) -> u64 {
    u64::from(k[0]) << 32 | u64::from(k[1]) << 16 | u64::from(k[2])
}

/// The model at `path`, read and decoded once per program (every test of this program reads the same shipped
/// files, many of them over and over: one reading per path is the same value as one per call). The model is kept
/// for the rest of the run, so a test holds a reference, not a copy. It is CPU data only: no GPU object, no device
/// slot (WP0.114b).
fn load(path: &str) -> &'static LoadedModel {
    static MODELS: Memo<&'static LoadedModel> = Memo::new();
    *MODELS.get(path.to_owned(), || {
        let model = glb::load_glb_file(&assets().join(path), &AxisConvention::ENGINE)
            .unwrap_or_else(|e| panic!("{path}: {e}"));
        Box::leak(Box::new(model))
    })
}

/// The photo tiles of `assets/`, decoded once per program (`terrains` reads them for every light).
fn photo_set() -> &'static sf_render::terrain_photo::PhotoSet {
    static PHOTO: OnceLock<sf_render::terrain_photo::PhotoSet> = OnceLock::new();
    PHOTO.get_or_init(|| sf_render::terrain_photo::PhotoSet::load(&assets()).unwrap())
}

/// Every Meridian and Veyran unit model of `unit_defs.ron` (infantry, vehicles and vessels), read
/// from the file so a new unit is measured without touching this test. Structures stand still on
/// their own footprint and are left out; so are the neutral and Network models (not a player
/// faction: the brief of WP11.6e leaves them out, see `no_terrain_colour_is_a_unit_paint`).
fn units() -> Vec<String> {
    static UNITS: OnceLock<Vec<String>> = OnceLock::new();
    UNITS.get_or_init(read_units).clone()
}

fn read_units() -> Vec<String> {
    let text = std::fs::read_to_string(assets().join("config/unit_defs.ron")).unwrap();
    let mut out: Vec<String> = Vec::new();
    for record in text.split("kind:").skip(1) {
        let Some(cat) = record.split("category:").nth(1) else {
            continue;
        };
        let cat = cat.trim_start();
        if !["Infantry", "Vehicle", "Vessel"]
            .iter()
            .any(|c| cat.starts_with(c))
        {
            continue;
        }
        for g in record.split("Glb(\"").skip(1) {
            let path = g.split('"').next().unwrap();
            let file = path.rsplit('/').next().unwrap();
            if (file.starts_with("meridian_") || file.starts_with("veyran_"))
                && !out.iter().any(|p| p == path)
            {
                out.push(path.to_owned());
            }
        }
    }
    out.sort();
    out
}

/// The camera pitches of the two views the test stands for (zoom 0.30 and 0.12), from `camera.ron`.
fn pitches() -> [f64; 2] {
    static PITCHES: OnceLock<[f64; 2]> = OnceLock::new();
    *PITCHES.get_or_init(read_pitches)
}

fn read_pitches() -> [f64; 2] {
    let cfg = sf_render::zoom::CameraSettings::embedded()
        .camera_config(sf_render::glam::DVec2::new(256.0, 256.0));
    let mut cam = sf_render::Camera::new(cfg, 1920, 1080);
    [0.30, 0.12].map(|z| {
        cam.set_zoom(z);
        cam.pitch()
    })
}

/// Unit headings the body is averaged over (a unit turns; the light and the camera do not).
const HEADINGS: usize = 8;

/// Linear light to sRGB. Light over 1 keeps its value (the same curve carried on, WP11.18a): the grade cuts it off or
/// rolls it off (`graded`), not the light.
fn lin_to_srgb(l: f64) -> f64 {
    let l = l.max(0.0);
    if l <= 0.003_130_8 {
        12.92 * l
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    }
}

fn srgb_to_lin(s: f64) -> f64 {
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// sRGB 0..1 to CIE L*a*b* (D65).
fn lab(srgb: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = srgb.map(srgb_to_lin);
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
    let f = |t: f64| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn de(a: [f64; 3], b: [f64; 3]) -> f64 {
    lab_distance(lab(a), lab(b))
}

/// [`de`] of two colours already in L*a*b*: the conversion is the costly part, and a measurement compares one colour
/// with many.
fn lab_distance(la: [f64; 3], lb: [f64; 3]) -> f64 {
    ((la[0] - lb[0]).powi(2) + (la[1] - lb[1]).powi(2) + (la[2] - lb[2]).powi(2)).sqrt()
}

/// The light a surface receives as the shaders compute it (`Lighting::lit`, the production code:
/// hemisphere ambient plus `colour * max(n . to_light, 0)`).
fn lit_factor(light: &Lighting, normal: [f64; 3]) -> [f64; 3] {
    light
        .lit(Vec3::new(
            normal[0] as f32,
            normal[1] as f32,
            normal[2] as f32,
        ))
        .to_array()
        .map(f64::from)
}

/// Linear colour times light, to sRGB (0..1, more for light over 1).
fn shown(light: &Lighting, linear: [f64; 3], normal: [f64; 3]) -> [f64; 3] {
    let f = lit_factor(light, normal);
    [
        lin_to_srgb(linear[0] * f[0]),
        lin_to_srgb(linear[1] * f[1]),
        lin_to_srgb(linear[2] * f[2]),
    ]
}

/// One visible body triangle: rendered colour (sRGB 0..1) and area.
struct Face {
    colour: [f64; 3],
    area: f64,
}

/// The barycentric points a textured triangle is sampled at: the centroids of the nine small
/// triangles of the triangle cut in three along each edge (a fixed grid, nearest texel each).
const TEXEL_SAMPLES: [[f64; 2]; 9] = [
    [1.0 / 9.0, 1.0 / 9.0],
    [4.0 / 9.0, 1.0 / 9.0],
    [7.0 / 9.0, 1.0 / 9.0],
    [1.0 / 9.0, 4.0 / 9.0],
    [4.0 / 9.0, 4.0 / 9.0],
    [1.0 / 9.0, 7.0 / 9.0],
    [2.0 / 9.0, 2.0 / 9.0],
    [5.0 / 9.0, 2.0 / 9.0],
    [2.0 / 9.0, 5.0 / 9.0],
];

/// The colour a textured triangle shows (linear, before the vertex colour) and the share of it that is
/// not team colour: the mean of the texels at [`TEXEL_SAMPLES`] whose alpha does not mark the team
/// mask (`BaseTexture::is_team_texel`, the renderer's threshold). `None` when every sample is a team
/// texel. The texture is sRGB, as the renderer's `Rgba8UnormSrgb` view reads it; UVs wrap (repeat).
fn texel_body(tex: &BaseTexture, uv: [[f32; 2]; 3]) -> Option<([f64; 3], f64)> {
    let (w, h) = (tex.width(), tex.height());
    let mut sum = [0.0; 3];
    let mut n = 0usize;
    for [b1, b2] in TEXEL_SAMPLES {
        let b0 = 1.0 - b1 - b2;
        let at = |k: usize| {
            b0 * f64::from(uv[0][k]) + b1 * f64::from(uv[1][k]) + b2 * f64::from(uv[2][k])
        };
        let x = ((at(0).rem_euclid(1.0) * f64::from(w)) as u32).min(w - 1);
        let y = ((at(1).rem_euclid(1.0) * f64::from(h)) as u32).min(h - 1);
        if tex.is_team_texel(x, y) {
            continue;
        }
        let i = (y as usize * w as usize + x as usize) * 4;
        for (k, s) in sum.iter_mut().enumerate() {
            *s += srgb_to_lin(f64::from(tex.rgba()[i + k]) / 255.0);
        }
        n += 1;
    }
    (n > 0).then(|| {
        (
            sum.map(|s| s / n as f64),
            n as f64 / TEXEL_SAMPLES.len() as f64,
        )
    })
}

/// The visible body of one level of a model seen at `pitch`: every non-team triangle, turned to
/// each of `HEADINGS` headings, lit as rendered, weighted by its area projected toward the eye
/// (back faces weigh 0 and are dropped). The eye looks down at `pitch` from +z, as `Camera` does.
/// A part with a base-colour texture (the painted models of set v6) shows texture x vertex colour, as
/// the shader draws it: [`texel_body`] gives the texture's colour over the triangle and the face's
/// weight is scaled by its non-team share. A textured part without UVs panics: measuring it from the
/// vertex colour alone would measure white (the guard of the J3 fix, where the v6 vehicles were
/// measured as white boxes from WP11.12b on).
///
/// The load of a harvester (the part `load`, its cargo of ore) is not body: it comes and goes, and like the team
/// colour it is held on its own (`a_full_harvester_keeps_the_body_limits_on_every_ground_of_the_game`).
fn body(light: &Lighting, model: &'static LoadedModel, level: usize, pitch: f64) -> Vec<Face> {
    body_with(light, model, level, pitch, false)
}

/// [`body`], with the load when `cargo` is set.
fn body_with(
    light: &Lighting,
    model: &'static LoadedModel,
    level: usize,
    pitch: f64,
    cargo: bool,
) -> Vec<Face> {
    body_toned(light, model, level, pitch, cargo, 0.0)
}

/// [`body_with`], of a man whose cloth and pack have this tone (WP11.13b-1), as `scene.wgsl` draws it: the linear colour of
/// the marked triangles times `1 + tone`.
fn body_toned(
    light: &Lighting,
    model: &'static LoadedModel,
    level: usize,
    pitch: f64,
    cargo: bool,
    tone: f64,
) -> Vec<Face> {
    let eye = [0.0, pitch.sin(), pitch.cos()];
    let mut out = Vec::new();
    for tri in triangles(model, level, cargo).iter() {
        let n0 = tri.normal;
        let toned = tri.colour.map(|c| c * (1.0 + tone));
        for h in 0..HEADINGS {
            let (s, c) = (std::f64::consts::TAU * h as f64 / HEADINGS as f64).sin_cos();
            let n = [c * n0[0] + s * n0[2], n0[1], -s * n0[0] + c * n0[2]];
            let facing = n[0] * eye[0] + n[1] * eye[1] + n[2] * eye[2];
            if facing <= 0.0 {
                continue;
            }
            out.push(Face {
                colour: shown(light, if tri.toned { toned } else { tri.colour }, n),
                area: 0.5 * tri.len * facing * tri.share,
            });
        }
    }
    out
}

/// A body triangle before any light, heading or pitch.
struct Triangle {
    /// Linear: vertex colour times texture.
    colour: [f64; 3],
    normal: [f64; 3],
    /// Twice its area.
    len: f64,
    /// The share of it that is not team colour.
    share: f64,
    /// Whether the tone of a man works on it.
    toned: bool,
}

/// The body triangles of a level, read once per program: no light, heading or pitch changes them.
fn triangles(model: &'static LoadedModel, level: usize, cargo: bool) -> Arc<Vec<Triangle>> {
    static TRIANGLES: Memo<Vec<Triangle>> = Memo::new();
    // A model of `load` lives as long as the program, so its address names it.
    let key = format!("{:p} {level} {cargo}", std::ptr::from_ref(model));
    TRIANGLES.get(key, || read_triangles(model, level, cargo))
}

fn read_triangles(model: &LoadedModel, level: usize, cargo: bool) -> Vec<Triangle> {
    let mut out = Vec::new();
    for part in &model.levels[level].parts {
        if part.name == "load" && !cargo {
            continue;
        }
        let m = &part.mesh;
        for t in m.indices.chunks(3) {
            let v = [
                &m.vertices[t[0] as usize],
                &m.vertices[t[1] as usize],
                &m.vertices[t[2] as usize],
            ];
            // The team material is the player colour (held separately).
            if v.iter().any(|v| v.color[3] > 0.0) {
                continue;
            }
            let p = |i: usize| v[i].position.map(f64::from);
            let (a, b, c) = (p(0), p(1), p(2));
            let (e1, e2) = (
                [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
                [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
            );
            let cross = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let len = (cross[0].powi(2) + cross[1].powi(2) + cross[2].powi(2)).sqrt();
            if len < 1e-12 {
                continue;
            }
            // The part frames of a tank only turn about Y: the up axis of a part is the world's.
            let normal = v[0].normal.map(f64::from);
            let mut colour: [f64; 3] = std::array::from_fn(|k| {
                f64::from(v[0].color[k] + v[1].color[k] + v[2].color[k]) / 3.0
            });
            let mut share = 1.0;
            if let Some(tex) = &m.texture {
                assert_eq!(
                    m.uvs.len(),
                    m.vertices.len(),
                    "{}: a textured part without UVs cannot be measured",
                    model.name
                );
                let uv = [
                    m.uvs[t[0] as usize],
                    m.uvs[t[1] as usize],
                    m.uvs[t[2] as usize],
                ];
                let Some((texel, s)) = texel_body(tex, uv) else {
                    continue;
                };
                colour = std::array::from_fn(|k| colour[k] * texel[k]);
                share = s;
            }
            out.push(Triangle {
                colour,
                normal,
                len,
                share,
                toned: t.iter().all(|i| {
                    m.skin
                        .get(*i as usize)
                        .is_some_and(|s| s.joints[3] == TONED)
                }),
            });
        }
    }
    out
}

fn mean_of(faces: &[Face]) -> [f64; 3] {
    let total: f64 = faces.iter().map(|f| f.area).sum();
    std::array::from_fn(|k| faces.iter().map(|f| f.colour[k] * f.area).sum::<f64>() / total)
}

/// The texels of a look's texture in linear light, before any light.
fn linear_texels(texture: &[u8]) -> Vec<[f64; 3]> {
    texture
        .chunks(4)
        .map(|p| [p[0], p[1], p[2]].map(|c| srgb_to_lin(f64::from(c) / 255.0)))
        .collect()
}

fn mean_px(px: &[[f64; 3]]) -> [f64; 3] {
    std::array::from_fn(|k| px.iter().map(|p| p[k]).sum::<f64>() / px.len() as f64)
}

/// Every terrain texture of the shipped looks, in linear light and before any light: each type, and each fill
/// level of the ore. Decoded once per program (`terrains` lights it for every light of every test).
fn terrain_texels() -> &'static [(String, Vec<[f64; 3]>)] {
    static TEXELS: OnceLock<Vec<(String, Vec<[f64; 3]>)>> = OnceLock::new();
    TEXELS.get_or_init(|| {
        let looks = TerrainLooks::embedded();
        let mut out = Vec::new();
        for name in ["grass", "road", "water", "rock", "ore", "bridge"] {
            out.push((
                name.to_owned(),
                linear_texels(&looks.look_for(name).texture()),
            ));
        }
        // WP11.10-0: the photo tiles (dev switch `--terrain-photo`) as the shader shows them, repeat fix
        // included: the 256 px mip (32 px per metre of the 8 m tile, the density of the generated looks; the
        // closest zoom shows the full 128 px per metre, which is finer grain, not a wider spread), every
        // texel scaled by step 1 (`mix(1, ratio, far_amount)`, the ratio of another texel's luminance to the
        // mean, so the spread of the tile itself) and by step 2 (plus or minus `vary_amount`, taken as
        // uniform over the whole range, wider than the value noise the shader uses). Step 3 only moves texels.
        let photo = photo_set();
        let (far, vary) = (
            f64::from(photo.repeat.far_amount),
            f64::from(photo.repeat.vary_amount),
        );
        for t in &photo.tiles {
            let level = t
                .texture
                .mip_chain()
                .into_iter()
                .find(|l| l.width == 256)
                .unwrap();
            let lin = linear_texels(&level.rgba);
            let lum = |c: &[f64; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            let mean = lin.iter().map(lum).sum::<f64>() / lin.len() as f64;
            let n = lin.len();
            let px: Vec<[f64; 3]> = lin
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let other = &lin[(i * 7919 + 13) % n];
                    let ratio = lum(other) / mean;
                    let v = ((i * 2_654_435_761) % 1000) as f64 / 500.0 - 1.0;
                    let k = (1.0 - far + far * ratio) * (1.0 + vary * v);
                    [c[0] * k, c[1] * k, c[2] * k]
                })
                .collect();
            let name = match t.level {
                Some(n) => format!("{}{n}_photo", t.terrain),
                None => format!("{}_photo", t.terrain),
            };
            out.push((name, px));
        }
        let ore = looks.look_for("ore");
        for (i, level) in looks.resource().unwrap().levels.iter().enumerate() {
            out.push((format!("ore{i}"), linear_texels(&ore.level_texture(level))));
        }
        // WP11.11j4a: the ore ground the game draws (the tile with whole stones on the cracked earth); the "ore"
        // entries above are the painted look a game without the splat tiles shows.
        let set = sf_render::terrain_splat::SplatSet::load(
            &assets(),
            sf_render::terrain_splat::SPLAT_MANIFEST_PATH,
        )
        .expect("splat set");
        let res = looks.resource().unwrap();
        for (i, level) in res.levels.iter().enumerate() {
            let px = set
                .ground_texels(0, &res.ground, level.fill)
                .expect("the ore tile");
            let px = px.iter().map(|c| c.map(f64::from)).collect();
            out.push((format!("ore{i}_tile"), px));
        }
        // WP11.18c3: the packed earth of the road and the slabs of rock the game draws; "road" and "rock" above are
        // the painted looks.
        let road = set.road_texels(looks.road().unwrap());
        let rock = set.rock_texels(looks.rock().unwrap());
        // WP11.18c4: the planks of a bridge with their worn lanes.
        let deck = set.deck_texels(looks.deck().unwrap(), &looks.road().unwrap().lanes);
        for (name, px) in [
            ("road_tile", road),
            ("rock_tile", rock),
            ("bridge_tile", deck),
        ] {
            let px = px.expect("the tile of the ground");
            out.push((
                name.to_owned(),
                px.iter().map(|c| c.map(f64::from)).collect(),
            ));
        }
        out
    })
}

/// Every terrain texture as rendered: every texel of the texture of a look, lit as level ground.
fn terrains(light: &Lighting) -> Vec<(String, Vec<[f64; 3]>)> {
    terrain_texels()
        .iter()
        .map(|(name, lin)| {
            let lit = lin
                .iter()
                .map(|c| shown(light, *c, [0.0, 1.0, 0.0]))
                .collect();
            (name.clone(), lit)
        })
        .collect()
}

/// Every terrain texture with its name, as the shipped looks draw them.
fn names_of(terrains: &[(String, Vec<[f64; 3]>)]) -> Vec<&str> {
    terrains.iter().map(|(n, _)| n.as_str()).collect()
}

/// The guard of the J3 fix: every measured model is measured by its paint. A model with a textured
/// part must show a body that is not white (the colour `body()` measured for the painted v6 vehicles
/// while it read the vertex colours only), and a measured model with neither a vertex colour off white
/// nor a texture is refused (it would be measured as a white box). Also pins that the painted
/// vehicles are measured at all.
#[test]
fn every_measured_model_is_measured_by_its_paint() {
    let pitch = pitches()[0];
    let mut textured = 0;
    for path in units() {
        let model = load(&path);
        let parts = || model.levels.iter().flat_map(|l| &l.parts);
        let has_texture = parts().any(|p| p.mesh.texture.is_some());
        let has_colour = parts().any(|p| {
            p.mesh
                .vertices
                .iter()
                .any(|v| v.color[3] == 0.0 && v.color[..3].iter().any(|c| *c < 0.99))
        });
        assert!(
            has_texture || has_colour,
            "{path}: neither a texture nor a vertex colour, it would measure as white"
        );
        if has_texture {
            textured += 1;
            let mean = mean_of(&body(&Lighting::default(), model, 0, pitch));
            let white = shown(&Lighting::default(), [1.0; 3], [0.0, 1.0, 0.0]);
            let d = de(mean, white);
            assert!(
                d > 20.0,
                "{path}: textured body measures near white (dE {d:.1})"
            );
        }
    }
    assert_eq!(
        textured, 27,
        "the painted vehicles, vessels and soldiers of set v6"
    );
}

/// Both factions, every unit model, every level of detail, against every terrain look (and every
/// fill level of the ore): the mean body colour stands clear of the terrain, and not most of the
/// body is close to it. The olive of Meridian on the olive grass is the case this guards.
#[test]
fn every_unit_reads_against_every_terrain_as_rendered() {
    let terrains = terrains(&Lighting::default());
    assert_eq!(
        names_of(&terrains),
        [
            "grass",
            "road",
            "water",
            "rock",
            "ore",
            "bridge",
            "grass_photo",
            "road_photo",
            "rock_photo",
            "bridge_photo",
            "ore0_photo",
            "ore1_photo",
            "ore2_photo",
            "ore3_photo",
            "ore0",
            "ore1",
            "ore2",
            "ore3",
            "ore0_tile",
            "ore1_tile",
            "ore2_tile",
            "ore3_tile",
            "road_tile",
            "rock_tile",
            "bridge_tile"
        ]
    );
    let units = units();
    // 25 measured before the list came from the file, plus the Veyran rocket trooper and scout.
    assert_eq!(units.len(), 27, "{units:?}");
    let terrain_means: Vec<(&String, [f64; 3])> =
        terrains.iter().map(|(n, px)| (n, mean_px(px))).collect();
    let mut worst: std::collections::BTreeMap<String, (f64, f64)> = Default::default();
    let mut checked = 0;
    for file in &units {
        let model = load(file);
        assert_eq!(model.levels.len(), 3, "{file}: three levels of detail");
        for (level, pitch) in (0..model.levels.len()).flat_map(|l| pitches().map(|p| (l, p))) {
            let faces = body(&Lighting::default(), model, level, pitch);
            assert!(
                !faces.is_empty(),
                "{file} L{level} pitch {pitch:.2}: no visible body"
            );
            let total: f64 = faces.iter().map(|f| f.area).sum();
            let mean = mean_of(&faces);
            let labs: Vec<[f64; 3]> = faces.iter().map(|f| lab(f.colour)).collect();
            for (name, tm) in &terrain_means {
                let (tm, tm_lab) = (*tm, lab(*tm));
                let d = de(mean, tm);
                let w = worst.entry((*name).clone()).or_insert((f64::MAX, 0.0_f64));
                w.0 = w.0.min(d);
                assert!(
                    d >= MIN_MEAN_DE,
                    "{file} L{level} pitch {pitch:.2} on {name}: mean body {:?} is only dE {d:.1} from the terrain {:?}",
                    mean.map(|c| (c * 255.0).round()),
                    tm.map(|c| (c * 255.0).round())
                );
                let close: f64 = faces
                    .iter()
                    .zip(&labs)
                    .filter(|(_, l)| lab_distance(**l, tm_lab) < CLOSE_DE)
                    .map(|(f, _)| f.area)
                    .sum::<f64>()
                    / total;
                w.1 = w.1.max(close);
                assert!(
                    close <= MAX_CLOSE_SHARE,
                    "{file} L{level} pitch {pitch:.2} on {name}: {:.0} % of the body is within dE {CLOSE_DE} of the terrain",
                    close * 100.0
                );
                checked += 1;
            }
        }
    }
    for (name, (d, close)) in &worst {
        println!("{name}: smallest mean dE {d:.1}, largest close share {close:.2}");
    }
    // 6 types, the 8 photo tiles (WP11.10-0 and 11.10a) and the 4 ore levels, painted and as the tile (WP11.11j4a),
    // the tiles of road and rock (WP11.18c3) and that of the bridge (WP11.18c4): 25 grounds.
    assert_eq!(checked, units.len() * 3 * 2 * 25);
}

/// The pixel-level worst case too: no unit's mean body colour lies inside the spread of the
/// terrain texture itself (the 5th percentile of the dE to every texel stays over
/// `MIN_TEXEL_DE`), so a noisy texel does not swallow a hull.
#[test]
fn no_unit_hides_in_the_texture_noise() {
    let light = Lighting::default();
    let terrains: Vec<(String, Vec<[f64; 3]>)> = par_map(&terrains(&light), |(name, px)| {
        (name.clone(), px.iter().map(|p| lab(*p)).collect())
    });
    let mut lowest: std::collections::BTreeMap<String, f64> = Default::default();
    let cases = body_cases();
    let all = par_map(&cases, |(file, level, pitch)| {
        let mean = lab(mean_of(&body(&light, load(file), *level, *pitch)));
        let p5_on = |(_, px): &(String, Vec<[f64; 3]>)| {
            let mut d: Vec<f64> = px.iter().map(|p| lab_distance(mean, *p)).collect();
            let at = d.len() / 20;
            *d.select_nth_unstable_by(at, |a, b| a.partial_cmp(b).unwrap())
                .1
        };
        terrains.iter().map(p5_on).collect::<Vec<f64>>()
    });
    for ((file, level, pitch), p5s) in cases.iter().zip(all) {
        for ((name, _), p5) in terrains.iter().zip(p5s) {
            let e = lowest.entry(name.clone()).or_insert(f64::MAX);
            *e = e.min(p5);
            assert!(
                p5 >= MIN_TEXEL_DE,
                "{file} L{level} pitch {pitch:.2} on {name}: 5th percentile texel dE {p5:.1}"
            );
        }
    }
    for (name, p5) in &lowest {
        println!("{name}: lowest 5th percentile texel dE {p5:.1}");
    }
}

/// The player colours as the engine draws a team stripe (full strength, lit like a top face), the
/// standard four of `units.ron` and the colour-blind set, against every terrain.
#[test]
fn the_team_stripes_read_against_every_terrain() {
    let units = std::fs::read_to_string(assets().join("config/units.ron")).unwrap();
    let cvd = std::fs::read_to_string(assets().join("config/palette_colour_blind.ron")).unwrap();
    let mut colours: Vec<[u8; 3]> = Vec::new();
    for text in [&units, &cvd] {
        for t in text.split("srgb: (").skip(1).take(4) {
            let v: Vec<u8> = t
                .split(')')
                .next()
                .unwrap()
                .split(',')
                .map(|x| x.trim().parse().unwrap())
                .collect();
            colours.push([v[0], v[1], v[2]]);
        }
    }
    assert_eq!(
        colours.len(),
        8,
        "four standard and four colour-blind colours"
    );
    let grounds: Vec<(String, [f64; 3])> = terrains(&Lighting::default())
        .into_iter()
        .map(|(name, px)| (name, mean_px(&px)))
        .collect();
    for pc in colours {
        let stripe = render_srgb8(&Lighting::default(), pc);
        for (name, tm) in &grounds {
            let tm = *tm;
            let d = de(stripe, tm);
            assert!(
                d >= MIN_STRIPE_DE,
                "player colour {pc:?} on {name}: dE {d:.1}"
            );
        }
    }
}

/// How far the deck of a bridge must stay from rock. The other grounds are 15 dE apart. This is the one exception, for this pair
/// only: rock lies under no bridge and nobody crosses it, and a bridge is told by its planks, its beams and its place over water,
/// not by its colour. With 15 from rock as well as from the road, a search over the colours up to the lightness of the road found
/// none that keeps the men in a structure's shadow apart.
const DECK_FROM_ROCK_DE: f64 = 8.0;

/// WP11.18c4: the deck of a bridge as drawn is old timber: no lighter than the road that runs over it, so that a bridge is not the
/// brightest thing on the map, and no redder than it. It is at least 15 dE from the other grounds the game draws
/// (rock: [`DECK_FROM_ROCK_DE`]), and as far as a stripe from the red of the standard palette and the vermilion of the
/// colour-blind one: the red-brown deck of before had their hue.
#[test]
fn the_deck_keeps_away_from_the_team_reds_and_the_other_grounds() {
    let light = Lighting::default();
    let grounds = terrains(&light);
    let of = |name: &str| mean_px(&grounds.iter().find(|g| g.0 == name).unwrap().1);
    let deck = of("bridge_tile");
    // "water" is the flat look here (`--water off`); the moving water is held apart from the deck by `moving_water_is_no_ground`.
    for (name, least) in [
        ("grass", 15.0),
        ("road_tile", 15.0),
        ("rock_tile", DECK_FROM_ROCK_DE),
        ("water", 15.0),
        ("ore0_tile", 15.0),
        ("ore1_tile", 15.0),
        ("ore2_tile", 15.0),
        ("ore3_tile", 15.0),
    ] {
        let d = de(deck, of(name));
        println!("deck to {name}: {d:.1}");
        assert!(d >= least, "{name}: {d:.1}");
    }
    for red in [[214u8, 40, 40], [213, 94, 0]] {
        let d = de(deck, render_srgb8(&light, red));
        assert!(d >= MIN_STRIPE_DE, "{red:?}: {d:.1}");
    }
    let ([l, a, _], [road_l, road_a, _]) = (lab(deck), lab(of("road_tile")));
    println!("deck L {l:.1}, a {a:.1}; road L {road_l:.1}, a {road_a:.1}");
    assert!(
        l <= road_l,
        "a deck lighter than the road: {l:.1}, {road_l:.1}"
    );
    assert!(a <= road_a, "a red deck: {a:.1}, {road_a:.1}");
}

/// What the palette file says: the stored slot colours of the factions.
#[derive(serde::Deserialize)]
struct PaletteFile {
    factions: std::collections::BTreeMap<String, Slots>,
}

/// The paint slots of one faction (the other slots are not read).
#[derive(serde::Deserialize)]
struct Slots {
    paint: [u8; 3],
    paint_light: [u8; 3],
    paint2: [u8; 3],
    paint2_shade: [u8; 3],
}

/// No terrain colour (the ground, every ore level) is a unit paint: the paints of the model
/// palette, as a top face renders them, stay `MIN_PAINT_DE` from every ground colour as rendered.
/// Meridian's olive (`paint2`) is the closest relative of the grass.
#[test]
fn no_terrain_colour_is_a_unit_paint() {
    let text = std::fs::read_to_string(assets().join("config/model_palette.ron")).unwrap();
    let palette: PaletteFile = ron::from_str(&text).unwrap();
    let looks = TerrainLooks::embedded();
    let mut ground: Vec<(String, [f64; 3])> = Vec::new();
    for name in ["grass", "road", "water", "rock", "ore", "bridge"] {
        let l = looks.look_for(name);
        ground.push((name.to_owned(), render_srgb8(&Lighting::default(), l.color)));
    }
    for (i, level) in looks.resource().unwrap().levels.iter().enumerate() {
        ground.push((
            format!("ore level {i}"),
            render_srgb8(&Lighting::default(), level.color),
        ));
    }
    let mut closest = (1e9_f64, String::new());
    // The two factions of the game. The neutral and Network entries are left out on purpose: the
    // neutral supply truck's grey-green paint was already as near the rock before this WP (dE 6
    // against the old rock too) and is a gap listed in the PR, not a rule this test can hold.
    for (faction, slots) in palette
        .factions
        .iter()
        .filter(|(f, _)| ["meridian", "veyran"].contains(&f.as_str()))
    {
        let named = [
            ("paint", slots.paint),
            ("paint_light", slots.paint_light),
            ("paint2", slots.paint2),
            ("paint2_shade", slots.paint2_shade),
        ];
        for (slot, colour) in named {
            let paint = render_srgb8(&Lighting::default(), colour);
            for (name, g) in &ground {
                let d = de(paint, *g);
                if d < closest.0 {
                    closest = (d, format!("{faction} {slot} on {name}"));
                }
                assert!(
                    d >= MIN_PAINT_DE,
                    "{faction} {slot} {colour:?} is dE {d:.1} from the {name} colour"
                );
            }
        }
    }
    println!("closest paint to a ground colour: {closest:?}");
}

/// The grass is the dark olive of the approved reference shot (`#4F511B` and `#484E17`, used here
/// as numbers only): its mean as rendered is within `REFERENCE_DE` of both, so it is neither the
/// bright yellow-green of the old look nor so dark that it reads black.
#[test]
fn the_grass_is_the_dark_olive_of_the_reference() {
    let terrains = terrains(&Lighting::default());
    let grass = mean_px(&terrains[0].1);
    for reference in [[79u8, 81, 27], [72, 78, 23]] {
        let r = reference.map(|c| f64::from(c) / 255.0);
        let d = de(grass, r);
        assert!(
            d <= REFERENCE_DE,
            "grass {:?} is dE {d:.1} from the reference {reference:?}",
            grass.map(|c| (c * 255.0).round())
        );
    }
    // Not black: the lightness stays well above the darkest units.
    assert!(lab(grass)[0] >= 25.0, "grass reads black: {:?}", lab(grass));
}

/// Nothing neon: no terrain colour has a channel above 235, and none a saturation (HSV) above
/// 0.75 (the olive reference itself is 0.66).
///
/// The ore's stone has a limit of its own, 0.82: the owner wants the ore a warm, dense orange (23-12-2026), and an
/// orange this dark (no channel above 175) reads as rust and not as neon. A lighter stone has to be paler.
#[test]
fn nothing_in_the_terrain_is_neon() {
    let looks = TerrainLooks::embedded();
    let mut colours: Vec<(String, [u8; 3])> = Vec::new();
    for name in ["grass", "road", "water", "rock", "ore", "bridge"] {
        let l = looks.look_for(name);
        colours.push((name.to_owned(), l.color));
        if let Some(m) = l.minimap {
            colours.push((format!("{name} minimap"), m));
        }
        if let sf_render::terrain_look::Pattern::Flecks { color } = l.pattern {
            colours.push(("ore flecks".to_owned(), color));
        }
    }
    for (i, level) in looks.resource().unwrap().levels.iter().enumerate() {
        colours.push((format!("ore level {i}"), level.color));
        colours.push((format!("ore level {i} minimap"), level.minimap));
    }
    for (name, c) in colours {
        let (max, min) = (*c.iter().max().unwrap(), *c.iter().min().unwrap());
        assert!(max <= 235, "{name} {c:?} is too bright");
        let sat = f64::from(max - min) / f64::from(max);
        assert!(sat <= 0.75, "{name} {c:?} is too saturated ({sat:.2})");
    }
    let stone = looks.stone_color().expect("the ore has a stone colour");
    let (max, min) = (*stone.iter().max().unwrap(), *stone.iter().min().unwrap());
    assert!(max <= 175, "the ore stone {stone:?} is too bright");
    let sat = f64::from(max - min) / f64::from(max);
    assert!(
        sat <= 0.82,
        "the ore stone {stone:?} is too saturated ({sat:.2})"
    );
}

/// An sRGB byte colour as a lit top face (level ground) shows it, sRGB 0..1.
fn render_srgb8(light: &Lighting, c: [u8; 3]) -> [f64; 3] {
    shown(
        light,
        c.map(|v| srgb_to_lin(f64::from(v) / 255.0)),
        [0.0, 1.0, 0.0],
    )
}

// ---------------------------------------------------------------------------------------------
// WP11.11a / WP11.11b: the same measurement after the light and the war grade.
//
// The measurement is the one above on the colours `shown` and `ground` give, with the light of a
// preset of `light_look.ron` (hemisphere ambient, sun, muted team colour: `Lighting::from_params`, the
// code the game uses) and each colour then passed through `sf_render::grade::display` (the tone curve where the grade has one, then `grade`) with the grade
// that preset names (the function the GPU LUT is baked from; `the_gpu_lut_matches_the_cpu_grade_
// within_two_levels...` in `grade_gpu.rs` holds the GPU to it within 2/255). The vignette (at most
// 15 % darker at the very corner) and the grain (plus or minus 2.5 % of the range, zero on average)
// are left out: they differ from pixel to pixel and from frame to frame. A colour is rounded to 1/255
// before it is graded, so that the 2.6 million body faces share a few thousand grades (error under
// half a level on a mean of many faces). Texels of the terrain are taken every fourth.
// ---------------------------------------------------------------------------------------------

/// A rendered colour (sRGB 0..1) after the grade.
fn graded(look: &GradeParams, cache: &mut ColourMap<[f64; 3]>, c: [f64; 3]) -> [f64; 3] {
    let key = in_steps(c, 255.0);
    *cache
        .entry(packed(key))
        .or_insert_with(|| graded_step(look, key))
}

/// The grade of a colour in steps of 1/255.
fn graded_step(look: &GradeParams, key: [u16; 3]) -> [f64; 3] {
    let lin = key.map(|v| srgb_to_lin(f64::from(v) / 255.0) as f32);
    sf_render::grade::display(look, lin).map(|v| f64::from(sf_render::grade::srgb_encode(v)))
}

/// A player colour (sRGB bytes) as the engine draws a team stripe in the world: the world's mute of
/// the team colour (`Lighting::mute_team`, the same function as the shader), lit like a top face.
fn team_shown(light: &Lighting, c: [u8; 3]) -> [f64; 3] {
    let lin = c.map(|v| srgb_to_lin(f64::from(v) / 255.0) as f32);
    let muted = light
        .mute_team(Vec3::from_array(lin))
        .to_array()
        .map(f64::from);
    shown(light, muted, [0.0, 1.0, 0.0])
}

/// What a look leaves of the margins: the smallest of each, and the cases under the thresholds.
struct GradedMargins {
    /// Smallest mean body colour against terrain mean, dE.
    body_de: f64,
    /// Largest share of a body within `CLOSE_DE` of a terrain.
    close_share: f64,
    /// Smallest team stripe against terrain mean, dE.
    stripe_de: f64,
    /// Which stripe on which ground that is.
    stripe_case: String,
    /// The cases that miss a threshold: a description and the number of cases it stands for.
    failing: std::collections::BTreeMap<String, usize>,
    /// The worst value of each case in `failing`: the smallest dE of a body or stripe case, the largest share of a
    /// close-share case (WP11.11p fix round: the misses under dust are pinned by value).
    worst: std::collections::BTreeMap<String, f64>,
    /// The body and close-share cases of `failing` per unit file, with the worst value of each (WP11.13a: whose
    /// cases a pinned count stands for).
    failing_files: std::collections::BTreeMap<(String, String), (usize, f64)>,
    checked: usize,
    /// The smallest body mean dE of each unit file on each ground (over its levels and pitches).
    unit_body: std::collections::BTreeMap<(String, String), f64>,
    /// The graded mean colour (sRGB bytes) of the grass texture and its HSV saturation.
    grass: ([u8; 3], f64),
}

fn graded_margins(light: &Lighting, look: &GradeParams) -> Arc<GradedMargins> {
    graded_margins_hazed(light, look, None)
}

/// WP11.11k: the distance haze of a point, as the composite pass blends it into the picture before the grade:
/// `colour * (1 - amount) + haze * amount` in linear light (`sf_render::haze::blend`).
#[derive(Clone, Copy)]
struct Haze {
    /// The haze of the ground.
    amount: f64,
    /// WP11.11k-2: the haze of the unit's faces and stripe (the mask: `units.share` of the screen's haze); the ground
    /// round a unit takes `1 - units.clear_strength` of it inside the clear island.
    unit: f64,
    /// Linear RGB.
    colour: [f64; 3],
    /// WP11.11l: linear light the bloom adds to every channel after the haze (the same to the unit and to the
    /// ground behind it: a glow's halo is a veil over both); 0 = no bloom.
    add: f64,
}

impl Haze {
    /// What lies over the ground.
    fn on_ground(&self) -> Veil {
        Veil::new(self.amount, self.colour, self.add)
    }

    /// What lies over a unit (faces, stripe).
    fn on_unit(&self) -> Veil {
        Veil::new(self.unit, self.colour, self.add)
    }
}

/// One of the two sides of a [`Haze`]: light of `colour` mixed in by `amount`, and `add` on top.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Veil {
    amount: f64,
    colour: [f64; 3],
    add: f64,
}

impl Veil {
    const CLEAR: Self = Self {
        amount: 0.0,
        colour: [0.0; 3],
        add: 0.0,
    };

    /// With an amount of 0 the colour does nothing and is left out, so that such veils are the same [`Memo`] key.
    fn new(amount: f64, colour: [f64; 3], add: f64) -> Self {
        let colour = if amount == 0.0 { [0.0; 3] } else { colour };
        Self {
            amount,
            colour,
            add,
        }
    }

    /// A rendered colour (sRGB 0..1) under the veil.
    fn over(&self, c: [f64; 3]) -> [f64; 3] {
        if *self == Self::CLEAR {
            return c;
        }
        self.over_linear(c.map(|v| srgb_to_lin(v.max(0.0))))
    }

    /// The same of a colour in linear light.
    fn over_linear(&self, lin: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| {
            lin_to_srgb(lin[i] * (1.0 - self.amount) + self.colour[i] * self.amount + self.add)
        })
    }
}

/// Every body the limits are held for: each unit file, level of detail and pitch.
fn body_cases() -> Vec<(String, usize, f64)> {
    let units = units();
    let levels = par_map(&units, |file| load(file).levels.len());
    let mut out = Vec::new();
    for (file, levels) in units.into_iter().zip(levels) {
        for level in 0..levels {
            out.extend(pitches().map(|pitch| (file.clone(), level, pitch)));
        }
    }
    out
}

/// A body as the picture shows it (lit, veiled, graded), with all that the limits need of it.
struct GradedBody {
    mean: [f64; 3],
    total: f64,
    /// Its distinct colours, in L*a*b*, and the area of each.
    colours: Vec<([f64; 3], f64)>,
}

impl GradedBody {
    fn of(faces: &[Face], look: &GradeParams, veil: Veil) -> Self {
        let mut at: ColourMap<usize> = ColourMap::default();
        let mut colours: Vec<([f64; 3], f64)> = Vec::new();
        let (mut sum, mut total) = ([0.0; 3], 0.0);
        for f in faces {
            let key = in_steps(veil.over(f.colour), 255.0);
            let i = *at.entry(packed(key)).or_insert_with(|| {
                colours.push((graded_step(look, key), 0.0));
                colours.len() - 1
            });
            let (colour, area) = &mut colours[i];
            *area += f.area;
            total += f.area;
            for k in 0..3 {
                sum[k] += colour[k] * f.area;
            }
        }
        for (colour, _) in &mut colours {
            *colour = lab(*colour);
        }
        Self {
            mean: sum.map(|v| v / total),
            total,
            colours,
        }
    }

    /// The share of the body within `CLOSE_DE` of a ground (its mean in L*a*b*).
    fn close_share(&self, ground: [f64; 3]) -> f64 {
        self.colours
            .iter()
            .filter(|(c, _)| lab_distance(*c, ground) < CLOSE_DE)
            .map(|(_, area)| area)
            .sum::<f64>()
            / self.total
    }
}

/// The bodies of [`body_cases`] in a light, under a veil and a grade. The ground does not matter to them: a body is
/// the same in the light of its shade whatever light the ground keeps.
fn graded_bodies(light: &Lighting, look: &GradeParams, veil: Veil) -> Arc<Vec<GradedBody>> {
    static BODIES: Memo<Vec<GradedBody>> = Memo::new();
    BODIES.get(bits(&(light, look, veil)), || {
        par_map(&body_cases(), |(file, level, pitch)| {
            GradedBody::of(&body(light, load(file), *level, *pitch), look, veil)
        })
    })
}

/// The mean colour of every ground `which` takes, in a light, under a veil and a grade (every fourth texel).
fn graded_grounds(
    light: &Lighting,
    look: &GradeParams,
    veil: Veil,
    which: impl Fn(&str) -> bool,
) -> Vec<(String, [f64; 3])> {
    let texels: Vec<&(String, Vec<[f64; 3]>)> = terrain_texels()
        .iter()
        .filter(|(name, _)| which(name))
        .collect();
    par_map(&texels, |(name, px)| {
        let mut cache = ColourMap::default();
        let g: Vec<[f64; 3]> = px
            .iter()
            .step_by(4)
            .map(|p| {
                graded(
                    look,
                    &mut cache,
                    veil.over(shown(light, *p, [0.0, 1.0, 0.0])),
                )
            })
            .collect();
        (name.clone(), mean_px(&g))
    })
}

fn graded_margins_hazed(
    light: &Lighting,
    look: &GradeParams,
    haze: Option<Haze>,
) -> Arc<GradedMargins> {
    graded_margins_of(light, light, look, haze)
}

/// The measurement with a light on the units and one on the ground (WP11.18a: in a cast shadow the ground keeps less of
/// the sun than what stands on it). Both lights are in the key.
fn graded_margins_of(
    light: &Lighting,
    ground: &Lighting,
    look: &GradeParams,
    haze: Option<Haze>,
) -> Arc<GradedMargins> {
    static MARGINS: Memo<GradedMargins> = Memo::new();
    let (on_ground, on_unit) =
        haze.map_or((Veil::CLEAR, Veil::CLEAR), |h| (h.on_ground(), h.on_unit()));
    MARGINS.get(bits(&(light, ground, look, on_ground, on_unit)), || {
        measure_margins(light, ground, look, on_ground, on_unit, |_| true)
    })
}

/// The measurement itself, on the grounds `which` takes (the grass always: its colour is reported).
fn measure_margins(
    light: &Lighting,
    ground: &Lighting,
    look: &GradeParams,
    on_ground: Veil,
    on_unit: Veil,
    which: impl Fn(&str) -> bool,
) -> GradedMargins {
    let terrains: Vec<(String, [f64; 3], [f64; 3])> =
        graded_grounds(ground, look, on_ground, |n| n == "grass" || which(n))
            .into_iter()
            .map(|(name, mean)| (name, mean, lab(mean)))
            .collect();
    let grass_mean = terrains.iter().find(|t| t.0 == "grass").unwrap().1;
    let grass_hsv = sf_render::grade::rgb_to_hsv(grass_mean.map(|v| v as f32));
    let mut m = GradedMargins {
        body_de: f64::MAX,
        close_share: 0.0,
        stripe_de: f64::MAX,
        stripe_case: String::new(),
        failing: Default::default(),
        worst: Default::default(),
        failing_files: Default::default(),
        checked: 0,
        unit_body: Default::default(),
        grass: (
            grass_mean.map(|v| (v * 255.0).round() as u8),
            f64::from(grass_hsv.1),
        ),
    };
    let bodies = graded_bodies(light, look, on_unit);
    for ((file, _, _), body) in body_cases().iter().zip(bodies.iter()) {
        let mean = lab(body.mean);
        for (name, _, tm) in &terrains {
            let d = lab_distance(mean, *tm);
            m.body_de = m.body_de.min(d);
            let u = m
                .unit_body
                .entry((file.clone(), name.clone()))
                .or_insert(f64::MAX);
            *u = u.min(d);
            if d < MIN_MEAN_DE {
                let key = format!("body mean on {name}");
                let w = m.worst.entry(key.clone()).or_insert(f64::MAX);
                *w = w.min(d);
                let by = m
                    .failing_files
                    .entry((file.clone(), key.clone()))
                    .or_insert((0, f64::MAX));
                *by = (by.0 + 1, by.1.min(d));
                *m.failing.entry(key).or_default() += 1;
            }
            let close = body.close_share(*tm);
            m.close_share = m.close_share.max(close);
            if close > MAX_CLOSE_SHARE {
                let key = format!("close share on {name}");
                let w = m.worst.entry(key.clone()).or_insert(0.0);
                *w = w.max(close);
                let by = m
                    .failing_files
                    .entry((file.clone(), key.clone()))
                    .or_insert((0, 0.0));
                *by = (by.0 + 1, by.1.max(close));
                *m.failing.entry(key).or_default() += 1;
            }
            m.checked += 1;
        }
    }
    let units_ron = std::fs::read_to_string(assets().join("config/units.ron")).unwrap();
    let cvd = std::fs::read_to_string(assets().join("config/palette_colour_blind.ron")).unwrap();
    for text in [&units_ron, &cvd] {
        for t in text.split("srgb: (").skip(1).take(4) {
            let v: Vec<u8> = t
                .split(')')
                .next()
                .unwrap()
                .split(',')
                .map(|x| x.trim().parse().unwrap())
                .collect();
            let stripe = lab(graded_step(
                look,
                in_steps(on_unit.over(team_shown(light, [v[0], v[1], v[2]])), 255.0),
            ));
            for (name, _, tm) in &terrains {
                let d = lab_distance(stripe, *tm);
                if d < m.stripe_de {
                    m.stripe_de = d;
                    m.stripe_case = format!("stripe {:?} on {name}", [v[0], v[1], v[2]]);
                }
                if d < MIN_STRIPE_DE {
                    let key = format!("stripe {:?} on {name}", [v[0], v[1], v[2]]);
                    let w = m.worst.entry(key.clone()).or_insert(f64::MAX);
                    *w = w.min(d);
                    *m.failing.entry(key).or_default() += 1;
                }
                m.checked += 1;
            }
        }
    }
    m
}

/// The light and the grade of a shipped light preset.
fn shipped_pairs() -> Vec<(String, Lighting, GradeParams)> {
    let lights = LightLook::embedded();
    let grades = GradeLook::embedded();
    lights
        .presets
        .iter()
        .map(|p| {
            (
                p.name.clone(),
                Lighting::from_params(&p.light),
                *grades.preset(&p.grade).expect("checked by check_grades"),
            )
        })
        .collect()
}

fn print_margins(name: &str, m: &GradedMargins) {
    println!(
        "preset {name:9}: smallest body dE {:5.1} (limit {MIN_MEAN_DE}), largest close share {:.2} (limit {MAX_CLOSE_SHARE}), smallest stripe dE {:5.1} (limit {MIN_STRIPE_DE}); {} of {} cases under a limit; grass {:?} saturation {:.3}",
        m.body_de,
        m.close_share,
        m.stripe_de,
        m.failing.values().sum::<usize>(),
        m.checked,
        m.grass.0,
        m.grass.1
    );
    let body = m.unit_body.iter().min_by(|a, b| a.1.total_cmp(b.1));
    println!(
        "    smallest body: {body:?}, smallest stripe: {}",
        m.stripe_case
    );
    for (case, n) in &m.failing {
        println!("    {case}: {n} cases");
    }
    for ((unit, ground), d) in m.unit_body.iter().filter(|(_, d)| **d < MIN_MEAN_DE) {
        println!("        {unit} on {ground}: dE {d:.2}");
    }
}

/// The report: the margins of every shipped light with its grade, printed (run with `--nocapture`).
#[test]
fn graded_readability_report() {
    for (name, light, look) in shipped_pairs() {
        print_margins(&name, &graded_margins(&light, &look));
    }
}

/// WP11.18a: the HSV saturation of the graded grass in the looks of 2026, pinned. They take their mood from the light
/// and not from grey, so the rule that a look mutes the grass to 85 % of the neutral one is for the older looks only.
const GRASS_SATURATION: [(&str, f64); 3] = [
    ("clear_day", 0.556),
    ("low_dusk", 0.644),
    ("grey_day", 0.553),
];

/// WP11.11b: the three limits of the ungraded test (body mean dE 12, close share 0.5, team stripe dE
/// 30) hold for every shipped light preset together with the grade it names and the team colour as
/// that light mutes it, against every terrain, every unit model and level of detail: no case under a
/// limit and no exception list. The grass stays clearly less saturated than the neutral look's (at
/// most 85 % of its HSV saturation), so the look is the decolourised one and not the neutral look
/// under another name. A preset that mutes the team colour (every one but `neutral`) is measured
/// with the mute on: `the_shipped_presets_mute_the_team_colour` makes sure it is there to measure.
#[test]
fn every_shipped_light_with_its_grade_keeps_the_three_limits() {
    let pairs = shipped_pairs();
    let names: Vec<&str> = pairs.iter().map(|p| p.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "neutral",
            "day",
            "overcast",
            "dusk",
            "clear_day",
            "low_dusk",
            "grey_day"
        ]
    );
    let mut neutral_grass = 0.0;
    for (name, light, look) in &pairs {
        let m = graded_margins(light, look);
        print_margins(name, &m);
        // 27 unit models x 3 levels x 2 pitches x 25 grounds, plus 8 stripe colours x 25 grounds.
        assert_eq!(m.checked, 27 * 3 * 2 * 25 + 8 * 25, "{name}");
        assert!(m.failing.is_empty(), "{name}: {:?}", m.failing);
        assert!(
            m.body_de >= MIN_MEAN_DE && m.close_share <= MAX_CLOSE_SHARE,
            "{name}"
        );
        assert!(m.stripe_de >= MIN_STRIPE_DE, "{name}");
        if name == "neutral" {
            neutral_grass = m.grass.1;
        } else if let Some((_, want)) = GRASS_SATURATION.iter().find(|(n, _)| n == name) {
            assert!(
                (m.grass.1 - want).abs() < 0.02,
                "{name}: grass saturation {:.3}, pinned {want}",
                m.grass.1
            );
        } else {
            assert!(
                m.grass.1 <= 0.85 * neutral_grass,
                "{name}: grass saturation {:.3} is not clearly below the neutral {neutral_grass:.3}",
                m.grass.1
            );
        }
    }
}

/// The soldiers with a tone: the unit models with a marked vertex.
fn toned_men() -> Vec<String> {
    let men: Vec<String> = units()
        .into_iter()
        .filter(|f| {
            load(f).levels[0]
                .parts
                .iter()
                .any(|p| p.mesh.skin.iter().any(|s| s.joints[3] == TONED))
        })
        .collect();
    assert_eq!(men.len(), 13, "{men:?}");
    men
}

/// Each of them at every level and pitch, with every shipped tone: the file, the level, the pitch and which tone.
fn toned_cases(men: &[String]) -> Vec<(&String, usize, f64, usize)> {
    men.iter()
        .flat_map(|f| (0..3).map(move |l| (f, l)))
        .flat_map(|(f, l)| pitches().map(|p| (f, l, p)))
        .flat_map(|(f, l, p)| [0, 1, 2].map(|t| (f, l, p, t)))
        .collect()
}

/// WP11.13b-1: the lightest and the darkest man of a squad keep the body limit too, on every ground, in every shipped light
/// with its grade, plain and under the occlusion's floor. The tests above measure the man as painted (tone 0). In a
/// structure's shadow: `every_tone_of_a_man_in_a_structures_shadow_misses_the_limits_only_in_the_pinned_cases`.
#[test]
fn every_tone_of_a_man_keeps_the_body_limit() {
    let men = toned_men();
    let tones = sf_data::anim_look::AnimLook::embedded().tones;
    let mut worst = (f64::MAX, String::new());
    for (name, light, look) in shipped_pairs() {
        for light in [light, dimmed(&light, AO_MEAN_FLOOR)] {
            let grounds: Vec<(String, [f64; 3])> =
                graded_grounds(&light, &look, Veil::CLEAR, |_| true)
                    .into_iter()
                    .map(|(n, c)| (n, lab(c)))
                    .collect();
            let least = par_map(&toned_cases(&men), |(file, level, pitch, tone)| {
                let tone = f64::from(tones[*tone]);
                let faces = body_toned(&light, load(file), *level, *pitch, false, tone);
                let mean = lab(GradedBody::of(&faces, &look, Veil::CLEAR).mean);
                grounds
                    .iter()
                    .map(|(n, g)| (lab_distance(mean, *g), n))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(d, n)| (d, format!("{name}: {file} L{level} tone {tone} on {n}")))
                    .expect("grounds")
            });
            for l in least {
                if l.0 < worst.0 {
                    worst = l;
                }
            }
        }
    }
    println!("a man with a tone: worst {:.2}, {}", worst.0, worst.1);
    assert!(worst.0 >= MIN_MEAN_DE, "{worst:?}");
}

/// The worst body dE of a man in a structure's shadow before WP11.13b-1. No man of any tone may fall under it: if one
/// does, make the tones of `anim_look.ron` smaller.
const MEN_IN_SHADE_DE: f64 = 8.90;

/// WP11.18c4: the one exception to [`MEN_IN_SHADE_DE`], with a floor of its own: the technician on the bridge deck
/// (`bridge_tile`) in a structure's shadow. He is a neutral man without a weapon, and it is only so where a building's
/// shadow falls on a bridge. No deck colour within 8 units a channel helps him that is not green, or redder and too near
/// the road. Every other man and every other ground keeps 8.90.
const TECHNICIAN_ON_DECK_IN_SHADE_DE: f64 = 8.0;

/// WP11.13b-1: a squad in a structure's shadow, on ground in the same shadow: the measurement of
/// `every_shipped_light_in_a_structures_shadow_misses_the_limits_only_in_the_pinned_cases` for the thirteen painted men of a side with
/// each of the three tones. That test sees them as painted, and two men in three are not. The cases under the body limit
/// and over the close share are pinned per light and ground: how many for the dark, the plain and the light man (of 78
/// each) and the worst value.
#[test]
fn every_tone_of_a_man_in_a_structures_shadow_misses_the_limits_only_in_the_pinned_cases() {
    // Measured with the dark (-0.12), plain (0) and light (+0.08) tone. The untoned list of the test below counts every
    // figure, these men among them, so a plain count here is never higher than the count there.
    // WP11.18c2: the two lines on `rock_tile` (`neutral` 3, `clear_day` 1) are gone: between its seams the rock is drawn a
    // tenth lighter (`seams.lift`), further from the men. No other line moved.
    // WP11.13b-2: five men more. On water, where no man goes, the lines are those of the medic (his pale pack; worst 10.05).
    // On the empty ore field the sniper is the fifth Meridian man; the worst is as it was. On painted `ore0_photo` (the dev
    // switch) the combat engineer is a hair under.
    // WP11.18c4: the three lines on `bridge_tile` are new, the deck of old timber: 76 body cases and 2 close shares
    // in all, the worst 9.67. The deck of before had none, but it was redder than the road and near the team reds. No other line moved.
    let pinned: &[(&str, &str, [usize; 3], f64)] = &[
        ("neutral", "body mean on water", [4, 4, 4], 11.37),
        ("neutral", "body mean on bridge_tile", [4, 15, 22], 9.67),
        ("neutral", "close share on bridge_tile", [0, 0, 2], 0.59),
        ("day", "body mean on water", [4, 7, 8], 10.36),
        ("day", "body mean on ore0_photo", [1, 2, 0], 11.94),
        ("day", "body mean on ore0_tile", [10, 20, 26], 9.97),
        ("overcast", "body mean on water", [2, 3, 4], 11.29),
        ("overcast", "body mean on ore0_tile", [0, 0, 2], 11.90),
        ("dusk", "body mean on water", [2, 3, 4], 11.55),
        ("clear_day", "body mean on water", [5, 8, 9], 10.05),
        ("clear_day", "body mean on ore0_tile", [14, 25, 26], 10.43),
        ("clear_day", "body mean on bridge_tile", [2, 13, 20], 9.75),
        ("low_dusk", "body mean on water", [4, 4, 4], 11.07),
        ("grey_day", "body mean on water", [1, 0, 0], 11.98),
    ];
    let men = toned_men();
    let cases = toned_cases(&men);
    let tones = sf_data::anim_look::AnimLook::embedded().tones;
    let look = LightLook::embedded();
    let mut found: Vec<(String, String, [usize; 3], f64)> = Vec::new();
    let mut least = (f64::MAX, String::new());
    for (name, light, grade) in shipped_pairs() {
        let preset = look.preset(&name).unwrap();
        let sun = sf_render::sun_shadow::SunShadow::from_params(&preset.shadow, &look.shadow_map);
        let shade = sun.in_full_shadow(&light);
        let grounds = graded_grounds(
            &sun.ground_in_full_shadow(&light),
            &grade,
            Veil::CLEAR,
            |_| true,
        );
        let bodies = par_map(&cases, |(file, level, pitch, tone)| {
            let tone = f64::from(tones[*tone]);
            let faces = body_toned(&shade, load(file), *level, *pitch, false, tone);
            GradedBody::of(&faces, &grade, Veil::CLEAR)
        });
        for (ground, mean) in &grounds {
            let ground_lab = lab(*mean);
            let mut body = ([0; 3], f64::MAX);
            let mut close = ([0; 3], 0.0f64);
            // Per man and tone, for the printed lines.
            let mut by_man = std::collections::BTreeMap::<(&String, usize), (usize, f64)>::new();
            for ((file, level, pitch, tone), b) in cases.iter().zip(&bodies) {
                let d = lab_distance(lab(b.mean), ground_lab);
                if d < least.0 {
                    let tone = tones[*tone];
                    least = (
                        d,
                        format!("{name}: {file} L{level} pitch {pitch:.2} tone {tone} on {ground}"),
                    );
                }
                if d < MIN_MEAN_DE {
                    body.0[*tone] += 1;
                    body.1 = body.1.min(d);
                    let by = by_man.entry((*file, *tone)).or_insert((0, f64::MAX));
                    *by = (by.0 + 1, by.1.min(d));
                }
                let share = b.close_share(ground_lab);
                if share > MAX_CLOSE_SHARE {
                    close.0[*tone] += 1;
                    close.1 = close.1.max(share);
                }
            }
            for ((file, tone), (n, d)) in by_man {
                println!(
                    "    {name}: {file} tone {} on {ground}: {n}, worst {d:.2}",
                    tones[tone]
                );
            }
            for (what, (n, worst)) in [("body mean", body), ("close share", close)] {
                if n != [0; 3] {
                    println!("(\"{name}\", \"{what} on {ground}\", {n:?}, {worst:.2}),");
                    found.push((name.clone(), format!("{what} on {ground}"), n, worst));
                }
            }
        }
    }
    println!("a man in the shade: worst {:.2}, {}", least.0, least.1);
    assert!(least.0 >= MEN_IN_SHADE_DE, "{least:?}");
    let same = found.len() == pinned.len()
        && found.iter().zip(pinned).all(|(f, p)| {
            (f.0.as_str(), f.1.as_str(), f.2) == (p.0, p.1, p.2) && (f.3 - p.3).abs() < 0.01
        });
    assert!(same, "the men under a limit in shadow changed: {found:#?}");
}

/// WP11.13b-2: the two men of no side, who are in none of the lists of [`units`]: every tone, level and pitch on every
/// ground in every shipped light with its grade: in the sun, under the occlusion's floor and in a structure's shadow (as
/// the tests above measure the men of a side). Every case under the body limit is pinned: how many of the 18 of a man, and
/// the worst. In the sun and under the floor that is the dark coat of the civilian on the photo bridge (`bridge_photo`, on
/// the dev switch only) and the teal overall of the technician on water, where he cannot go. In a structure's shadow no
/// man may fall under [`MEN_IN_SHADE_DE`], but for one: the technician on the bridge deck
/// ([`TECHNICIAN_ON_DECK_IN_SHADE_DE`]).
#[test]
fn the_neutral_men_keep_the_body_limit_but_for_the_pinned_cases() {
    // The light, how it falls, the man, the ground, how many, the worst.
    type Case<'a> = (&'a str, &'a str, &'a str, &'a str, usize, f64);
    let pinned: &[Case<'_>] = &[
        ("neutral", "floor", "technician", "water", 2, 11.93),
        ("neutral", "shade", "technician", "water", 14, 10.03),
        ("neutral", "shade", "technician", "rock", 5, 9.86),
        ("neutral", "shade", "technician", "rock_photo", 3, 10.58),
        ("neutral", "shade", "civilian", "bridge_photo", 3, 11.79),
        ("neutral", "shade", "technician", "rock_tile", 1, 11.31),
        ("neutral", "shade", "technician", "bridge_tile", 5, 9.99),
        ("day", "floor", "technician", "water", 2, 11.95),
        ("day", "floor", "civilian", "bridge_photo", 13, 11.57),
        ("day", "shade", "technician", "water", 14, 9.70),
        ("day", "shade", "civilian", "bridge", 18, 11.16),
        ("day", "shade", "civilian", "bridge_photo", 18, 9.13),
        ("day", "shade", "technician", "bridge_tile", 5, 8.70),
        ("overcast", "sun", "civilian", "bridge_photo", 2, 11.97),
        ("overcast", "floor", "technician", "water", 5, 11.50),
        ("overcast", "floor", "civilian", "bridge_photo", 18, 11.28),
        ("overcast", "shade", "technician", "water", 11, 10.67),
        ("overcast", "shade", "civilian", "bridge_photo", 18, 10.60),
        ("overcast", "shade", "technician", "bridge_tile", 2, 10.93),
        ("dusk", "shade", "technician", "water", 9, 10.61),
        ("dusk", "shade", "civilian", "bridge_photo", 18, 10.57),
        ("clear_day", "floor", "technician", "water", 2, 11.89),
        ("clear_day", "shade", "technician", "water", 16, 9.16),
        ("clear_day", "shade", "technician", "rock", 5, 9.71),
        ("clear_day", "shade", "technician", "rock_photo", 3, 10.44),
        ("clear_day", "shade", "civilian", "bridge_photo", 18, 10.02),
        ("clear_day", "shade", "technician", "rock_tile", 2, 10.57),
        ("clear_day", "shade", "technician", "bridge_tile", 7, 8.16),
        ("low_dusk", "sun", "technician", "water", 3, 11.79),
        ("low_dusk", "floor", "technician", "water", 3, 11.42),
        ("low_dusk", "shade", "technician", "water", 15, 9.82),
        ("low_dusk", "shade", "civilian", "bridge_photo", 18, 10.84),
        ("grey_day", "shade", "technician", "water", 3, 11.60),
        ("grey_day", "shade", "civilian", "bridge_photo", 8, 11.44),
        ("grey_day", "shade", "technician", "bridge_tile", 5, 9.10),
    ];
    let men = ["civilian", "technician"].map(|r| format!("set_v6/neutral_{r}.glb"));
    let defs = std::fs::read_to_string(assets().join("config/unit_defs.ron")).unwrap();
    for file in &men {
        assert!(defs.contains(file.as_str()), "{file} is not in the game");
        let marked =
            |p: &sf_render::glb::LoadedPart| p.mesh.skin.iter().any(|s| s.joints[3] == TONED);
        assert!(load(file).levels[0].parts.iter().any(marked), "{file}");
    }
    let cases = toned_cases(&men);
    assert_eq!(cases.len(), 36);
    let tones = sf_data::anim_look::AnimLook::embedded().tones;
    let look = LightLook::embedded();
    let mut found = Vec::new();
    let mut least = [f64::MAX; 3];
    let mut on_deck = f64::MAX;
    for (name, light, grade) in shipped_pairs() {
        let preset = look.preset(&name).unwrap();
        let sun = sf_render::sun_shadow::SunShadow::from_params(&preset.shadow, &look.shadow_map);
        let floor = dimmed(&light, AO_MEAN_FLOOR);
        let shade = (
            sun.in_full_shadow(&light),
            sun.ground_in_full_shadow(&light),
        );
        let ways = [
            ("sun", light, light),
            ("floor", floor, floor),
            ("shade", shade.0, shade.1),
        ];
        for (i, (how, on_man, on_ground)) in ways.into_iter().enumerate() {
            let bodies = par_map(&cases, |(file, level, pitch, tone)| {
                let tone = f64::from(tones[*tone]);
                let faces = body_toned(&on_man, load(file), *level, *pitch, false, tone);
                lab(GradedBody::of(&faces, &grade, Veil::CLEAR).mean)
            });
            for (ground, mean) in graded_grounds(&on_ground, &grade, Veil::CLEAR, |_| true) {
                let ground_lab = lab(mean);
                for (man, bodies) in ["civilian", "technician"].iter().zip(bodies.chunks(18)) {
                    let all = bodies.iter().map(|b| lab_distance(*b, ground_lab));
                    let worst = all.clone().fold(f64::MAX, f64::min);
                    let n = all.filter(|d| *d < MIN_MEAN_DE).count();
                    if (how, *man, ground.as_str()) == ("shade", "technician", "bridge_tile") {
                        on_deck = on_deck.min(worst);
                    } else {
                        least[i] = least[i].min(worst);
                    }
                    if n > 0 {
                        println!(
                            "(\"{name}\", \"{how}\", \"{man}\", \"{ground}\", {n}, {worst:.2}),"
                        );
                        found.push((name.clone(), how, *man, ground.clone(), n, worst));
                    }
                }
            }
        }
    }
    println!(
        "the neutral men: worst in the sun, under the floor and in the shade {least:.2?}, the technician on a deck in the shade {on_deck:.2}"
    );
    assert!(least[2] >= MEN_IN_SHADE_DE, "{least:?}");
    assert!(on_deck >= TECHNICIAN_ON_DECK_IN_SHADE_DE, "{on_deck}");
    let same = found.len() == pinned.len()
        && found.iter().all(|f| {
            pinned.iter().any(|p| {
                (f.0.as_str(), f.1, f.2, f.3.as_str(), f.4) == (p.0, p.1, p.2, p.3, p.4)
                    && (f.5 - p.5).abs() < 0.01
            })
        });
    assert!(same, "the neutral men under the limit changed: {found:#?}");
}

/// The measurement above includes the mute of the team colour: every shipped preset except `neutral`
/// has one (so the stripes are measured muted, not at full strength).
#[test]
fn the_shipped_presets_mute_the_team_colour() {
    for (name, light, _) in shipped_pairs() {
        if name == "neutral" {
            assert_eq!((light.team_saturation, light.team_value), (1.0, 1.0));
        } else {
            assert!(
                light.team_saturation < 1.0 && light.team_value < 1.0,
                "{name}"
            );
        }
    }
}

/// WP11.11c: a unit standing in a structure's shadow, on ground in the same shadow. The light is
/// the preset's in full shadow (`SunShadow::in_full_shadow`, the CPU copy of the shaders' sun
/// visibility 0: the sun times `1 - strength`, the hemisphere ambient as it is), then the preset's
/// grade, the same measurement and the same three limits as
/// `every_shipped_light_with_its_grade_keeps_the_three_limits`. Shadow lies on the unit and on the
/// ground round it alike (a structure's shadow is metres wide, a unit's footprint is not).
///
/// The limits do NOT all hold in shadow: darker light pulls every colour towards black and the dE
/// between them shrinks. Measured (WP11.11c PR body): even a strength of 0.3 leaves 4 cases of the
/// day look under a limit, so no visible shadow keeps the list empty. The limits stay as they are;
/// the cases under them are this exception list, pinned exactly, so that a change of the light, the
/// grade, the models or the textures that adds (or removes) a case fails here and is looked at.
#[test]
fn every_shipped_light_in_a_structures_shadow_misses_the_limits_only_in_the_pinned_cases() {
    // Re-pinned in join J3b (17-12-2026) from the measurement by texture (J3) with the bridge deck at
    // (88, 40, 30): the generated bridge has no case left in shadow (with (70, 34, 26) it had 82 + 45 in day,
    // 31 neutral, 38 overcast, 49 dusk); every other line is the same with the old and the new deck.
    // Re-pinned in join J3c: with the gunboat's camo base at (158, 162, 170) (was (150, 162, 176)) the water lines
    // shrink, all of them the gunboat's: neutral 5 -> 0, day close share 2 -> 0, overcast 6 -> 2, dusk 4 -> 0.
    // Re-pinned in WP11.13a: the cases that left the list (day grass 14 -> 8 and grass_photo 15 -> 9, dusk 4 -> 3 each)
    // are exactly those of the dark set v3 Meridian rifleman; the painted one has none. The rest are other set v3 men.
    // Re-pinned in WP11.11j4a: the ground list has the ore tile of the game now (`ore0_tile` .. `ore3_tile`). Every new
    // line is one of those: an empty field is cracked earth (ground this test did not measure before), and the
    // vermilion of the colour-blind palette is near orange stone as it is near the painted ore. No old line moved.
    // Re-pinned in WP11.13a after the merge of WP11.11j4a: on the empty ore field (`ore0_tile`, cracked earth) the
    // painted Meridian rifleman misses in all its 6 cases in neutral and day and in 5 in overcast (worst dE 10.49,
    // 9.02, 10.49), where the set v3 one of `main` missed in 4, 4 and 3: neutral 10 -> 12, day 7 -> 9, overcast 3 -> 5.
    // Its sand tunic is nearer to that earth than the old dark figure. The files of before the ends were closed give
    // the same counts (day 9.01), so closing the ends is not the cause. Out of the shadow it keeps 12.52 or more.
    // Re-pinned in WP11.12h, only on `bridge_photo`, the brown photo bridge of the dev switch `--terrain-photo`: the
    // Meridian harvester (no other model changed) has an open bin now, so its bare brown floor and lining are seen:
    // overcast 2 -> 4 (worst 11.62), dusk 18 -> 21 (11.65), `low_dusk` 17 -> 20 (11.40). No line of a ground the game draws by default moved.
    // Re-pinned in WP11.18c1, only on the empty ore field: redder dust (`dust_tint` (1.19, 0.92, 0.84) to (1.24, 0.90, 0.73))
    // takes it from the drab men: 60 body cases and 1 close share to 39 and none (neutral 12 -> 7, day 9 -> 8, overcast 5 -> 4,
    // `clear_day` 23 -> 15, `low_dusk` 2 -> 0, `grey_day` 9 -> 5). (1.28, 0.90, 0.76) at 0.60 left fewer, but took the
    // vermilion stripe on `ore2_tile` under 30 in the sun of `dusk`. No other line moved.
    // Re-pinned in WP11.19a: the paler hull of the gunboat (camo base (186, 190, 218)) takes its cases off the water: `day` 13 -> 7,
    // `overcast` 5 -> 3, `clear_day` 14 -> 8, `low_dusk` 5 -> 4. No other line moved. "water" here is the flat look (`--water off`). On
    // the moving water of the game it got worse, not better:
    // `a_vessel_in_a_structures_shadow_on_moving_water_misses_the_limits_only_in_the_pinned_cases`.
    let pinned: &[(&str, &str, usize)] = &[
        // WP11.13b-2: the medic on water, where no man goes: this line is new, and the water lines of `day` (8 -> 13),
        // `overcast` (2 -> 5), `dusk` (none -> 3), `clear_day` (10 -> 14) and `low_dusk` (1 -> 5) are longer by him alone: he has
        // 25 cases on water, two of others are gone, so the water lines went from 21 to 44. The
        // grass lines of `day` and `clear_day` (2 each on `grass` and `grass_photo`), set v3 men, are gone.
        // WP11.18c4: the deck of old timber, no lighter and no redder than the road: soldiers of set v6, the worst the
        // Meridian engineer (10.26 here, 10.45 in `clear_day`). None in the other lights, and no other line moved.
        ("neutral", "body mean on bridge_tile", 15),
        ("neutral", "body mean on water", 4),
        ("day", "body mean on bridge_photo", 39),
        // WP11.13b-2: the combat engineer (11.95), on the painted ground of the dev switch only.
        ("day", "body mean on ore0_photo", 2),
        // WP11.13b-1: the painted soldiers of three more roles and a greyer brown for the Meridian cloth and trousers. The
        // engineers, scouts and rocket troopers of set v3 are gone from every list on grass, and `neutral`, `overcast` and
        // `grey_day` have no man under a limit any more. On the brown cracked earth the four Meridian men are the cases
        // left: engineer 5 (worst 10.18, where the worst was 8.90), rocket trooper 4, scout 6, rifleman 3.
        // This line is longer than it was (8 -> 18), and so is that of `clear_day` (15 -> 20). Accepted, because the whole
        // list went from 260 to 209 cases, grass is nearly free of them (`day` 8 -> 2, `clear_day` 8 -> 2, the other lights
        // none), and the worst man on this ground stands clearer than before; a kit further from cracked earth comes too
        // close to grass or to the pebbles (docs/rules/infantry_v6.md, "Readability"). The men with a tone:
        // `every_tone_of_a_man_in_a_structures_shadow_misses_the_limits_only_in_the_pinned_cases`.
        // WP11.13b-2: 18 -> 20, the sniper (11.87), a fifth Meridian man in the same cloth.
        ("day", "body mean on ore0_tile", 20),
        ("day", "body mean on water", 7),
        ("day", "close share on bridge_photo", 2),
        ("day", "stripe [0, 114, 178] on water", 1),
        ("day", "stripe [204, 121, 167] on rock", 1),
        ("day", "stripe [204, 121, 167] on rock_photo", 1),
        ("day", "stripe [213, 94, 0] on ore", 1),
        // WP11.11j4a: vermilion on a third orange stone; in the shade the sun no longer lifts the stripe over it.
        ("day", "stripe [213, 94, 0] on ore1_tile", 1),
        // WP11.11j4a: the same with two thirds stone.
        ("day", "stripe [213, 94, 0] on ore2_tile", 1),
        ("day", "stripe [213, 94, 0] on ore3", 1),
        ("day", "stripe [213, 94, 0] on ore3_photo", 1),
        // WP11.11j4a: the same on the full field, as on the painted "ore" and "ore3" above.
        ("day", "stripe [213, 94, 0] on ore3_tile", 1),
        ("day", "stripe [213, 94, 0] on road", 1),
        ("day", "stripe [213, 94, 0] on road_photo", 1),
        ("overcast", "body mean on bridge_photo", 4),
        ("overcast", "body mean on water", 3),
        // WP11.11j4a: vermilion on the full field: 31.1 with the occlusion alone, 29.6 in shade.
        ("overcast", "stripe [213, 94, 0] on ore3_tile", 1),
        ("dusk", "body mean on bridge_photo", 21),
        ("dusk", "body mean on water", 3),
        // WP11.18a: the ground keeps 0.28 of the sun and a unit 0.34. 85 + 3 + 10 cases against 73 + 4 + 11 in `day`: drab
        // men and hulls on dark ground, and the two colour-blind stripes of `day`. The grass is as muted as in `day`.
        ("clear_day", "body mean on bridge_photo", 33),
        ("clear_day", "body mean on bridge_tile", 13),
        // The Meridian men in the shade on empty ore ground: rifleman 5 (worst 11.05), engineer 4 (10.56), rocket trooper 6,
        // scout 6, and of WP11.13b-2 the sniper 4 (11.47): 25 in all, was 20 (the rifleman 4: his ankles are thinner now).
        ("clear_day", "body mean on ore0_tile", 25),
        ("clear_day", "body mean on water", 8),
        ("clear_day", "stripe [204, 121, 167] on ore0", 1),
        ("clear_day", "stripe [204, 121, 167] on ore0_photo", 1),
        ("clear_day", "stripe [204, 121, 167] on ore1_photo", 1),
        ("clear_day", "stripe [204, 121, 167] on rock", 1),
        ("clear_day", "stripe [204, 121, 167] on rock_photo", 1),
        ("clear_day", "stripe [213, 94, 0] on ore", 1),
        ("clear_day", "stripe [213, 94, 0] on ore2_tile", 1),
        ("clear_day", "stripe [213, 94, 0] on ore3", 1),
        ("clear_day", "stripe [213, 94, 0] on ore3_photo", 1),
        ("clear_day", "stripe [213, 94, 0] on ore3_tile", 1),
        // WP11.18a: units 0.52, ground 0.56. The plan's 0.60 and 0.70 gave 94 + 9 + 2, and a lower strength on the units
        // alone gives more cases, not fewer (0.45 and 0.70: 149 + 8 + 1): the ground's strength is what counts.
        ("low_dusk", "body mean on bridge_photo", 20),
        ("low_dusk", "body mean on water", 4),
        ("low_dusk", "stripe [0, 114, 178] on water", 1),
    ];
    let look = LightLook::embedded();
    let mut found = Vec::new();
    for (name, light, grade) in shipped_pairs() {
        let preset = look.preset(&name).unwrap();
        let sun = sf_render::sun_shadow::SunShadow::from_params(&preset.shadow, &look.shadow_map);
        let shade = sun.in_full_shadow(&light);
        // WP11.18a: the ground has a shadow of its own in the newer looks; in the older ones it is the same.
        let ground = sun.ground_in_full_shadow(&light);
        assert!(
            shade.color.max_element() < light.color.max_element(),
            "{name}"
        );
        let m = graded_margins_of(&shade, &ground, &grade, None);
        print_margins(&format!("{name}/shade"), &m);
        assert_eq!(m.checked, 27 * 3 * 2 * 25 + 8 * 25, "{name}");
        for ((file, case), (n, worst)) in &m.failing_files {
            println!("    shade {name}: {file}: {case}: {n}, worst {worst:.2}");
        }
        for (case, n) in &m.failing {
            found.push((name.clone(), case.clone(), *n));
        }
    }
    // WP0.114g: the light of the ground counts by itself, for the measurement and for what it remembers: the same unit
    // light over the ground in the unit's own light gives other margins.
    let (_, light, grade) = shipped_pairs()
        .into_iter()
        .find(|p| p.0 == "clear_day")
        .unwrap();
    let sun = sf_render::sun_shadow::SunShadow::from_params(
        &look.preset("clear_day").unwrap().shadow,
        &look.shadow_map,
    );
    let (unit, ground) = (
        sun.in_full_shadow(&light),
        sun.ground_in_full_shadow(&light),
    );
    let [own, same] = [ground, unit].map(|g| graded_margins_of(&unit, &g, &grade, None).body_de);
    assert!(own != same, "the light of the ground does nothing: {own}");
    let want: Vec<(String, String, usize)> = pinned
        .iter()
        .map(|(p, c, n)| (p.to_string(), c.to_string(), *n))
        .collect();
    assert_eq!(found, want, "the cases under a limit in shadow changed");
}

/// A probe for WP11.18a: the margins in the sun and under the occlusion's floor and the misses in a structure's shadow for
/// other numbers, without a rebuild. `SF_SHADE_PROBE="low_dusk:0.60,0.70;clear_day:0.66,0.78,-8,0.7,0.95"`: the light, the
/// shadow strength on units and on the ground, and (optional) the greens' hue shift, their saturation and the global
/// saturation, then the toe and the slope, then the exposure, the greens' centre and the bleach; `SF_SHADE_ONLY=1` leaves the first two out. Prints the body, close-share and stripe cases and those on other grounds than the photo tiles. Run by hand.
#[test]
#[ignore = "a probe, run by hand"]
fn probe_the_shade() {
    let Ok(spec) = std::env::var("SF_SHADE_PROBE") else {
        return;
    };
    let look = LightLook::embedded();
    for case in spec.split(';') {
        let (name, v) = case.split_once(':').unwrap();
        let v: Vec<f32> = v.split(',').map(|x| x.parse().unwrap()).collect();
        let (_, light, mut grade) = shipped_pairs()
            .into_iter()
            .find(|p| p.0 == name)
            .expect("a light");
        let mut sun = sf_render::sun_shadow::SunShadow::from_params(
            &look.preset(name).unwrap().shadow,
            &look.shadow_map,
        );
        sun.strength = v[0];
        if let Some(g) = &mut sun.ground {
            g.strength = v[1];
        }
        if let [_, _, shift, green, all, ..] = v[..] {
            grade.green_hue_shift = shift;
            grade.green_saturation = green;
            grade.saturation = all;
        }
        if let [_, _, _, _, _, toe, slope, ..] = v[..] {
            (grade.toe, grade.slope) = (toe, slope);
        }
        if let [.., exposure, centre, bleach] = v[..]
            && v.len() == 10
        {
            (grade.exposure, grade.green_centre, grade.bleach) = (exposure, centre, bleach);
        }
        let ao = dimmed(&light, AO_MEAN_FLOOR);
        for (tag, unit, ground) in [
            ("sun", light, light),
            ("ao 0.85", ao, ao),
            (
                "shade",
                sun.in_full_shadow(&light),
                sun.ground_in_full_shadow(&light),
            ),
        ] {
            if tag != "shade" && std::env::var_os("SF_SHADE_ONLY").is_some() {
                continue;
            }
            let m = graded_margins_of(&unit, &ground, &grade, None);
            let count = |start: &str, photo: bool| -> usize {
                m.failing
                    .iter()
                    .filter(|(k, _)| k.starts_with(start) && (photo || !k.ends_with("_photo")))
                    .map(|(_, n)| n)
                    .sum()
            };
            let [all, own] =
                [true, false].map(|p| ["body", "close", "stripe"].map(|k| count(k, p)));
            println!(
                "{case} {tag}: misses {all:?}, without the photo tiles {own:?}; body {:.2}, close {:.2}, stripe {:.1}; grass {:?} {:.3}",
                m.body_de, m.close_share, m.stripe_de, m.grass.0, m.grass.1
            );
            if !m.failing.is_empty() {
                println!("    {:?}", m.failing);
            }
        }
    }
}

/// WP11.18a: the low dusk is not the clear day with a yellow cast: the sunlit road and the sunlit rock differ by at
/// least 9 dE between the two pictures.
#[test]
fn the_sunlit_road_and_rock_of_the_low_dusk_are_not_those_of_the_clear_day() {
    let pairs = shipped_pairs();
    let ground = |light: &str, ground: &str| {
        let (_, light, look) = pairs.iter().find(|p| p.0 == light).unwrap();
        graded_grounds(light, look, Veil::CLEAR, |n| n == ground)[0].1
    };
    for name in ["road", "rock"] {
        let d = de(ground("clear_day", name), ground("low_dusk", name));
        println!("sunlit {name}: clear_day against low_dusk dE {d:.1}");
        assert!(d >= 9.0, "{name}: dE {d:.1}");
    }
}

/// The lowest thresholds of the scene bloom the ground and the units leave room for (WP11.18a). No shipped light uses the
/// scene bloom yet; a light that turns it on must stay at or above these.
const SCENE_BLOOM_FLOOR: [(&str, f32); 2] = [("clear_day", 1.6), ("low_dusk", 2.2)];

/// WP11.18a: the bloom of the scene's own light is for glints and pale walls: no texel of the level ground and no face of
/// a unit in the full sun reaches the threshold of a light. The halo rule of "no limit within 128 px of a glow" then never
/// excuses a unit. The plan's 1.3 for the dusk fails here: the sunlit side of a rifleman reaches 2.12. The photo tiles of
/// the dev switch `--terrain-photo` are left out: under 0.1 % of the texels of their ore, the edges of crystals, reach 3.0.
#[test]
fn no_ground_and_no_body_reaches_the_threshold_of_the_scene_bloom() {
    let look = LightLook::embedded();
    let top = |c: &[f64; 3]| c.iter().map(|v| srgb_to_lin(*v)).fold(0.0, f64::max);
    for (name, light, _) in shipped_pairs() {
        let scene = look.preset(&name).unwrap().bloom.scene;
        let floor = SCENE_BLOOM_FLOOR.iter().find(|(n, _)| *n == name);
        let limit = match (scene.share > 0.0, floor) {
            (true, _) => f64::from(scene.threshold),
            (false, Some((_, t))) => f64::from(*t),
            (false, None) => continue,
        };
        let mut worst = (0.0, String::new());
        for (ground, px) in terrains(&light) {
            if ground.ends_with("_photo") {
                continue;
            }
            let m = px.iter().map(top).fold(0.0, f64::max);
            if m > worst.0 {
                worst = (m, ground);
            }
        }
        let files = units();
        let tops = par_map(&files, |file| {
            pitches()
                .into_iter()
                .flat_map(|p| body(&light, load(file), 0, p))
                .map(|f| top(&f.colour))
                .fold(0.0, f64::max)
        });
        for (file, m) in files.into_iter().zip(tops) {
            if m > worst.0 {
                worst = (m, file);
            }
        }
        println!(
            "{name}: the brightest ground or body is {:.3} ({}), threshold {limit}",
            worst.0, worst.1
        );
        assert!(worst.0 < limit, "{name}: {worst:?} against {limit}");
    }
}

/// Join J3c: the gunboat's smallest body dE on every ground in every shipped light, plain and at the occlusion mean,
/// printed (run with `--nocapture`); its paint was moved until every case is at least 12.5.
#[test]
fn the_gunboat_keeps_half_a_unit_over_the_body_limit_on_every_ground() {
    let mut low = Vec::new();
    for (name, light, look) in shipped_pairs() {
        for (tag, l) in [("plain", light), ("ao", dimmed(&light, AO_MEAN_FLOOR))] {
            let m = graded_margins(&l, &look);
            for ((unit, ground), d) in &m.unit_body {
                if unit.contains("veyran_gunboat") {
                    println!("{name:9} {tag:5} {ground:14} {d:6.2}");
                    if *d < 12.5 {
                        low.push(format!("{name} {tag} {ground} {d:.2}"));
                    }
                }
            }
        }
    }
    assert!(low.is_empty(), "{low:?}");
}

/// A harvester with a full bin keeps the two body limits in every shipped light, plain and under the mean occlusion, on
/// every ground of the list below, which the game draws by default (the `mud` layer is not in it, nor a structure's
/// shadow, haze or dust). The orange ore pulls the mean toward brown, so on the brown photo bridge
/// of the dev switch `--terrain-photo` a full Meridian harvester is under the limit; those tiles are left out here and
/// the gap is written down in `docs/rules/vehicle_look.md`.
#[test]
fn a_full_harvester_keeps_the_body_limits_on_every_ground_of_the_game() {
    let mut low = Vec::new();
    let mut smallest = (f64::MAX, String::new());
    for (name, light, look) in shipped_pairs() {
        for (tag, l) in [("plain", light), ("ao", dimmed(&light, AO_MEAN_FLOOR))] {
            let grounds: Vec<(String, [f64; 3])> =
                graded_grounds(&l, &look, Veil::CLEAR, |n| !n.ends_with("_photo"))
                    .into_iter()
                    .map(|(n, mean)| (n, lab(mean)))
                    .collect();
            assert!(grounds.len() >= 10, "{}", grounds.len());
            for file in units().iter().filter(|f| f.contains("harvester")) {
                let model = load(file);
                assert!(model.levels[0].parts.iter().any(|p| p.name == "load"));
                for (level, pitch) in
                    (0..model.levels.len()).flat_map(|v| pitches().map(|p| (v, p)))
                {
                    let faces = body_with(&l, model, level, pitch, true);
                    let body = GradedBody::of(&faces, &look, Veil::CLEAR);
                    let mean = lab(body.mean);
                    for (ground, tm) in &grounds {
                        let d = lab_distance(mean, *tm);
                        let close = body.close_share(*tm);
                        let case = format!("{name} {tag} {file} L{level} on {ground}");
                        if d < smallest.0 {
                            smallest = (d, case.clone());
                        }
                        if d < MIN_MEAN_DE || close > MAX_CLOSE_SHARE {
                            low.push(format!("{case}: dE {d:.2}, close {close:.2}"));
                        }
                    }
                }
            }
        }
    }
    println!("full harvester: {smallest:?}");
    assert!(low.is_empty(), "{low:?}");
}

/// The light of `light` with the sun and both ambients times `factor`: what the picture looks like where the
/// ambient occlusion (WP11.11i, `dst * ao`) darkens everything by `factor`, the unit and the ground alike.
fn dimmed(light: &Lighting, factor: f32) -> Lighting {
    Lighting {
        color: light.color * factor,
        ambient: light.ambient * factor,
        ambient_ground: light.ambient_ground * factor,
        ..*light
    }
}

/// WP11.11i: the mean of the occlusion over a unit and the ground round it, as the GPU test
/// `ao_gpu::the_mean_occlusion_over_a_unit_and_its_ground_stays_above_the_readability_floor` holds it (the
/// value it asserts is the same 0.85). The occlusion multiplies the picture (`dst * ao`), so a dimming of the
/// sun and both ambients by this factor is the unit and the ground at that mean.
const AO_MEAN_FLOOR: f32 = 0.85;

/// The three limits hold for every shipped light with its grade when the ambient occlusion dims the unit and the
/// ground alike by `AO_MEAN_FLOOR` (no case under a limit and no exception list, as without it). Measured with
/// the shipped numbers (the report of the PR): the day look's smallest body dE goes from 12.6 to 12.1 against the
/// limit of 12, the smallest stripe from 31.6 to 31.2 against 30; at 0.8 the day body dE is 12.0 (on the limit) and
/// at 0.7 seven cases fail: the floor 0.85 is the margin this test holds the occlusion to. The occlusion at the
/// deepest corner (the foot of a box) is darker than this, over an area of a fraction of a unit; the mean is what
/// the limits (colours of the whole body against the mean ground) measure.
#[test]
fn every_shipped_light_keeps_the_three_limits_under_the_ambient_occlusion_at_its_measured_mean() {
    // Every light is measured before anything is asserted (join J3c), so one failing light hides no other.
    let mut failing = Vec::new();
    for (name, light, look) in shipped_pairs() {
        let m = graded_margins(&dimmed(&light, AO_MEAN_FLOOR), &look);
        print_margins(&format!("{name}/ao {AO_MEAN_FLOOR}"), &m);
        assert_eq!(m.checked, 27 * 3 * 2 * 25 + 8 * 25, "{name}");
        for ((unit, ground), d) in &m.unit_body {
            if *d < MIN_MEAN_DE {
                failing.push(format!("{name}: {unit} on {ground} body dE {d:.2}"));
            }
        }
        for (case, n) in &m.failing {
            failing.push(format!("{name}: {case} ({n})"));
        }
        if m.close_share > MAX_CLOSE_SHARE || m.stripe_de < MIN_STRIPE_DE {
            failing.push(format!(
                "{name}: close share {:.2}, stripe dE {:.1}",
                m.close_share, m.stripe_de
            ));
        }
    }
    assert!(failing.is_empty(), "{failing:#?}");
    // The dimming does what it should: it darkens (the unit's light is less than without).
    let (_, light, _) = &shipped_pairs()[1];
    assert!(
        dimmed(light, AO_MEAN_FLOOR).lit(Vec3::Y).max_element() < light.lit(Vec3::Y).max_element()
    );
}

// ---------------------------------------------------------------------------------------------
// WP11.11k: the same limits with the distance haze on.
//
// The haze takes both the unit and the ground behind it towards one colour (`colour * (1 - h) + haze * h` in
// linear light, before the grade), so the difference between them shrinks by about `1 - h`. Since WP11.11k-2 a unit
// writes "clear" into the haze mask and one ground quad per unit (the clear island) clears the ground round it:
// a unit against the ground it stands on and directly round it takes `units.share` and `1 - units.clear_strength` of
// the screen's haze (both 0 as shipped). The measurement puts the unit and its ground under those amounts of the
// worst haze of the screen (the top corner at the nearest zoom, 16:9 and 21:9), plain, under the occlusion's
// measured mean (`AO_MEASURED_MEAN`, 0.966) and its floor (`AO_MEAN_FLOOR`, 0.85). No limit is lowered. A unit
// against hazed ground farther away is held by the tiers (`the_readability_tiers_hold_behind_the_silhouette`, WP11.11t).

/// The mean of the occlusion over a unit and the ground round it as `ao_gpu.rs` measures it (0.966 over a unit
/// and a 0.7 m ring); the floor it is held to is `AO_MEAN_FLOOR`.
const AO_MEASURED_MEAN: f32 = 0.966;

/// The haze at the top corner of the screen of the game camera at `zoom`: its amount (the CPU copy
/// `sf_render::haze::amount`, ground at height 0) and the distance in focus distances.
/// `size` is the screen in pixels (the game's 16:9 is 1920 x 1080, 21:9 is 2560 x 1080).
fn top_corner_haze_at(
    haze: &sf_data::haze_look::HazeLook,
    zoom: f64,
    size: (u32, u32),
) -> (f32, f32) {
    let cfg = sf_render::zoom::CameraSettings::embedded()
        .camera_config(sf_render::glam::DVec2::new(256.0, 256.0));
    let mut cam = sf_render::Camera::new(cfg, size.0, size.1);
    cam.set_zoom(zoom);
    cam.set_focus(sf_render::glam::DVec2::new(128.0, 128.0));
    let vp = cam.view_proj();
    let inv = vp.inverse();
    let eye = sf_render::surface::eye_from_view_proj(vp);
    // Flat ground at height 0 (the camera's pivot is on it).
    let ground_y = 0.0_f32;
    let mut worst: (f32, f32) = (0.0, 0.0);
    for x in [-1.0_f32, 0.0, 1.0] {
        let p = inv * sf_render::glam::Vec4::new(x, 1.0, 1.0, 1.0);
        let dir = (p.truncate() / p.w - eye).normalize();
        let t = (ground_y - eye.y) / dir.y;
        let d = if t > 0.0 { t } else { 1.0e6 };
        let focus = cam.distance() as f32;
        let a = sf_render::haze::amount(haze, d, focus, 0.0);
        if a > worst.0 {
            worst = (a, d / focus);
        }
    }
    worst
}

/// The worst haze over the game camera's zooms (the nearest, the two the readability test stands for) with the fixed
/// test look (WP11.18b), not the shipped one: the amounts the limits and the tiers are held at.
fn worst_screen_haze() -> (f32, f32) {
    worst_screen_haze_at((1920, 1080))
}

fn worst_screen_haze_at(size: (u32, u32)) -> (f32, f32) {
    [0.0, 0.12, 0.30]
        .into_iter()
        .map(|z| top_corner_haze_at(&sf_data::haze_look::HazeLook::test_look(), z, size))
        .fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a })
}

/// The haze of a preset for the measurement: its two colours (away from the sun, towards it).
fn haze_cases(name: &str, amount: f32) -> Vec<(String, Haze)> {
    let c = LightLook::embedded().preset(name).unwrap().haze;
    [("colour", c.colour), ("sun_tint", c.sun_tint)]
        .into_iter()
        .map(|(tag, rgb)| {
            (
                format!("{name}/{tag}"),
                Haze {
                    amount: f64::from(amount),
                    unit: f64::from(amount),
                    colour: rgb.map(f64::from),
                    add: 0.0,
                },
            )
        })
        .collect()
}

/// WP11.11k-2: the haze a unit and the ground it stands on take where the screen's haze is `worst`: the ground inside
/// the clear island `worst * (1 - units.clear_strength)`, the unit `worst * units.share` (both 0 as shipped: the
/// picture there is the one without haze, `haze_gpu.rs::the_island_keeps_a_unit_and_its_ground_clear_bit_for_bit`).
/// Read from the shipped `haze_look.ron`, so the limits below bite the moment either number moves.
fn island_cases(name: &str, worst: f32) -> Vec<(String, Haze)> {
    let units = sf_data::haze_look::HazeLook::embedded().units;
    haze_cases(name, worst)
        .into_iter()
        .map(|(case, h)| {
            (
                case,
                Haze {
                    amount: f64::from(worst * (1.0 - units.clear_strength)),
                    unit: f64::from(worst * units.share),
                    ..h
                },
            )
        })
        .collect()
}

/// The three limits for every shipped light at the worst haze of a screen of `size`, plain, under the occlusion's
/// measured mean and under its floor, with the haze a unit and its ground take inside the clear island. Returns
/// the failures.
fn limits_in_the_island(size: (u32, u32)) -> Vec<String> {
    let (worst, u) = worst_screen_haze_at(size);
    println!("{size:?}: worst haze on the screen {worst:.4} at {u:.3} focus distances");
    let mut failing = Vec::new();
    for (name, light, look) in shipped_pairs() {
        for (tag, l) in [
            ("plain", light),
            ("ao 0.966", dimmed(&light, AO_MEASURED_MEAN)),
            ("ao 0.85", dimmed(&light, AO_MEAN_FLOOR)),
        ] {
            for (case, haze) in island_cases(&name, worst) {
                let m = graded_margins_hazed(&l, &look, Some(haze));
                print_margins(&format!("{size:?} {case}/{tag}/island"), &m);
                assert_eq!(m.checked, 27 * 3 * 2 * 25 + 8 * 25, "{case}");
                for ((unit, ground), d) in &m.unit_body {
                    if *d < MIN_MEAN_DE {
                        failing.push(format!("{case}/{tag}: {unit} on {ground} body dE {d:.2}"));
                    }
                }
                for (c, n) in &m.failing {
                    failing.push(format!("{case}/{tag}: {c} ({n})"));
                }
                if m.close_share > MAX_CLOSE_SHARE || m.stripe_de < MIN_STRIPE_DE {
                    failing.push(format!(
                        "{case}/{tag}: close share {:.2}, stripe dE {:.1}",
                        m.close_share, m.stripe_de
                    ));
                }
            }
        }
    }
    failing
}

/// Every shipped light with its grade keeps the three limits (unchanged: body dE 12, close share 0.5, stripe dE 30) on
/// a 16:9 screen (1920 x 1080) where the haze is worst, alone, under the occlusion's measured mean and under its
/// floor: a unit against the ground it stands on, inside its clear island (WP11.11k-2). The haze there, of the fixed
/// test look (WP11.18b: the shipped one is 0 on every screen of the game, a unit under a low camera takes any), is
/// pinned: 0.2561 at 2.235 focus distances (the top corner of the nearest zoom), so the haze really is on the units'
/// part of the screen. With the shipped `clear_strength` 1.0 and `share` 0.0 the unit and its ground are evaluated
/// at haze 0 (hence the name): the haze colours, `near` and `far` cannot fail this test, only the pin above. The
/// check of the haze outside the island is `the_readability_tiers_hold_behind_the_silhouette`.
#[test]
fn every_shipped_light_keeps_the_three_limits_inside_the_island_at_haze_0() {
    let (worst, u) = worst_screen_haze();
    assert!((worst - 0.2561).abs() < 2e-3, "{worst}");
    assert!((u - 2.235).abs() < 5e-3, "{u}");
    assert!(worst >= 0.22, "the haze reaches the unit's ground: {worst}");
    let failing = limits_in_the_island((1920, 1080));
    assert!(failing.is_empty(), "{failing:#?}");
}

/// WP11.18b: on every screen of the game the shipped haze is exactly 0, so the far ground is the ground without haze
/// (`every_shipped_light_with_its_grade_keeps_the_three_limits`). The farthest level ground, at the nearest zoom, is
/// 2.235 focus distances away at 16:9, 2.495 at 21:9 and 3.12 at 32:9; the shipped haze starts at 3.2.
#[test]
fn the_shipped_haze_is_0_on_every_screen_of_the_game() {
    let shipped = sf_data::haze_look::HazeLook::embedded();
    let near = sf_data::haze_look::HazeLook::test_look();
    for (size, farthest) in [
        ((1920, 1080), 2.235),
        ((2560, 1080), 2.495),
        ((3840, 1080), 3.12),
    ] {
        for zoom in [0.0, 0.12, 0.30, 0.50, 1.0] {
            let (_, u) = top_corner_haze_at(&near, zoom, size);
            assert!(u < farthest + 5e-3, "{size:?} zoom {zoom}: {u}");
            assert_eq!(
                top_corner_haze_at(&shipped, zoom, size).0,
                0.0,
                "{size:?} {zoom}"
            );
        }
        let (_, u) = top_corner_haze_at(&near, 0.0, size);
        assert!((u - farthest).abs() < 5e-3, "{size:?}: {u}");
    }
}

/// The same on a 21:9 screen (2560 x 1080), whose top corner is farther: the screen's haze there is pinned (0.3016
/// at 2.495 focus distances); all three limits hold, alone and under the occlusion's mean and floor.
#[test]
fn every_shipped_light_keeps_the_three_limits_inside_the_island_at_haze_0_at_21_to_9() {
    let (wide, u) = worst_screen_haze_at((2560, 1080));
    assert!((wide - 0.3016).abs() < 2e-3, "{wide}");
    assert!((u - 2.495).abs() < 5e-3, "{u}");
    assert!(wide > worst_screen_haze().0);
    let failing = limits_in_the_island((2560, 1080));
    assert!(failing.is_empty(), "{failing:#?}");
}

/// The smallest body dE of a unit (unhazed) against ground with the full haze of the test look (WP11.18b: what a low
/// camera sees; the shipped haze is as strong at 6.1 and 6.9 focus distances), per light, plain, over the
/// eight amounts and both screen ratios of `tier_amounts` (WP11.11t; was 7.26 / 7.38 / 6.74 / 10.68 at the worst
/// haze of 16:9 alone: dE is not monotone in the amount). Reported, not a tier: no silhouette lies on that ground
/// (`the_readability_tiers_hold_behind_the_silhouette`).
/// WP11.13b-1: mostly the Meridian scout on the bridge now, whose hat and drab cloth lie near its planks. Six of the seven
/// fell, the grey day rose: neutral was 6.24, day 6.10, overcast 6.12, dusk 10.24, `clear_day` 6.53, `low_dusk` 8.12,
/// `grey_day` 4.12.
/// WP11.13b-2: overcast 5.76 -> 5.63, the combat engineer on the bridge. The others stand within the tolerance.
const FAR_GROUND_BODY_DE: [(&str, f64); 7] = [
    ("neutral", 4.87),
    ("day", 4.93),
    ("overcast", 5.63),
    ("dusk", 7.23),
    // The looks of WP11.18a.
    ("clear_day", 5.44),
    ("low_dusk", 5.48),
    ("grey_day", 5.63),
];

// ---------------------------------------------------------------------------------------------
// WP11.11t steps 7 and 8: the owner's readability tiers (18-12-2026).
//
// A unit takes `units.share` of the screen's haze `w` (the mask), the ground inside its island's flat part
// `w * (1 - clear_strength)`, the ground in the island's fade ring something between that and `w`, and the ground
// past the island `w`. Which ground lies behind a unit's silhouette on the screen depends on its height, the pitch
// and the heading; the tiers below are asserted for every ground amount from the island's to the screen's, so
// whatever ground lies behind the silhouette is covered:
//
// * (a) the body mean against the ground of its own island: dE at least 12 (`MIN_MEAN_DE`);
// * (b) the body mean against ground in the fade ring and past it: dE at least `RING_BODY_DE` (10.5);
// * (c) no limit within 128 px of a glow (the halo test keeps its own budget there).
//
// For speed the body faces and the ground texels are put in histograms of their rendered colour rounded to 1/1023
// (an error far under one grade level of 1/255) and the body mean is taken per model, level and pitch as above.
// ---------------------------------------------------------------------------------------------

/// The owner's tier (b): a unit against ground in its island's fade ring or past it.
const RING_BODY_DE: f64 = 10.5;

/// Rendered colours (sRGB 0..1), rounded to 1/1023, each with the same colour in linear light and its summed weight.
type Hist = Vec<([f64; 3], [f64; 3], f64)>;

fn hist_of(items: impl Iterator<Item = ([f64; 3], f64)>) -> Hist {
    let mut m: ColourMap<f64> = ColourMap::default();
    for (c, w) in items {
        *m.entry(packed(in_steps(c, 1023.0))).or_default() += w;
    }
    let mut m: Vec<(u64, f64)> = m.into_iter().collect();
    // In the order of the colours, so that the sums over a histogram do not depend on the hash.
    m.sort_unstable_by_key(|(k, _)| *k);
    m.into_iter()
        .map(|(k, w)| {
            let k = [(k >> 32) as u16, (k >> 16) as u16, k as u16];
            let c = k.map(|v| f64::from(v) / 1023.0);
            (c, c.map(srgb_to_lin), w)
        })
        .collect()
}

/// Every unit body (model, level, pitch) and every ground of one light, as histograms.
struct TierScene {
    bodies: Vec<(String, Hist)>,
    /// Per body: the smallest island value behind its silhouette (`behind_silhouette`).
    behind: Vec<f32>,
    grounds: Vec<(String, Hist)>,
    /// What [`hazed_means`] gave for the bodies and for the grounds, per grade and veil.
    body_means: Memo<Vec<[f64; 3]>>,
    ground_means: Memo<Vec<[f64; 3]>>,
}

impl TierScene {
    fn body_means(&self, look: &GradeParams, veil: Veil) -> Arc<Vec<[f64; 3]>> {
        self.body_means.get(bits(&(look, veil)), || {
            hazed_means(look, &self.bodies, veil)
        })
    }

    fn ground_means(&self, look: &GradeParams, veil: Veil) -> Arc<Vec<[f64; 3]>> {
        self.ground_means.get(bits(&(look, veil)), || {
            hazed_means(look, &self.grounds, veil)
        })
    }
}

fn tier_scene(light: &Lighting, haze: &sf_data::haze_look::HazeLook) -> TierScene {
    let bodies = par_map(&body_cases(), |(file, level, pitch)| {
        let faces = body(light, load(file), *level, *pitch);
        (
            format!("{file} lod{level} pitch {:.1}", pitch.to_degrees()),
            hist_of(faces.iter().map(|f| (f.colour, f.area))),
        )
    });
    let behind = behind_silhouettes(haze).to_vec();
    let grounds = par_map(terrain_texels(), |(name, px)| {
        let lit = px
            .iter()
            .step_by(4)
            .map(|p| (shown(light, *p, [0.0, 1.0, 0.0]), 1.0));
        (name.clone(), hist_of(lit))
    });
    TierScene {
        bodies,
        behind,
        grounds,
        body_means: Memo::new(),
        ground_means: Memo::new(),
    }
}

/// [`behind_silhouette`] of every body of [`body_cases`]. No light changes it, so it is measured once per island.
fn behind_silhouettes(haze: &sf_data::haze_look::HazeLook) -> Arc<Vec<f32>> {
    static BEHIND: Memo<Vec<f32>> = Memo::new();
    BEHIND.get(bits(haze), || {
        let classes = unit_classes();
        par_map(&body_cases(), |(file, level, pitch)| {
            let at = pitches().iter().position(|p| p == pitch).unwrap();
            let k = model_scales()[at];
            behind_silhouette(load(file), classes[file], *level, *pitch, k, haze)
        })
    })
}

/// The shadow class of every unit file of `units()` (by the category in `unit_defs.ron`), as the game gives it.
fn unit_classes() -> std::collections::BTreeMap<String, sf_render::shadow::ShadowClass> {
    use sf_render::shadow::ShadowClass;
    let text = std::fs::read_to_string(assets().join("config/unit_defs.ron")).unwrap();
    let mut out = std::collections::BTreeMap::new();
    for record in text.split("kind:").skip(1) {
        let Some(cat) = record.split("category:").nth(1) else {
            continue;
        };
        let cat = cat.trim_start();
        let class = if cat.starts_with("Infantry") {
            ShadowClass::Infantry
        } else if cat.starts_with("Vessel") {
            ShadowClass::Vessel
        } else if cat.starts_with("Vehicle") {
            ShadowClass::Vehicle
        } else {
            continue;
        };
        for g in record.split("Glb(\"").skip(1) {
            out.entry(g.split('"').next().unwrap().to_owned())
                .or_insert(class);
        }
    }
    out
}

/// The zooms the readability test stands for (0.30 and 0.12, the order of `pitches()`) and the factor the models
/// are drawn larger by there (`camera.ron`).
fn model_scales() -> [f32; 2] {
    let bands = sf_render::zoom::CameraSettings::embedded().zoom;
    [0.30, 0.12].map(|z| bands.model_scale(z))
}

/// WP11.11t step 7: the smallest island value (0 to 1, as a share of `clear_strength`) of the ground the camera sees
/// right behind the silhouette of `model` at `level`, `pitch` and model scale `k`, over the eight headings of
/// `body()`. Each vertex of the level (in the unit's frame, the part's rest transforms applied) is pushed down
/// the camera's ray to the ground: `height / tan(pitch)` away from the camera. The island is the one the game
/// draws: the contact shadow's half extents of the drawn box (`shadow::half_extents` of the class, bounds times
/// `k`), centred on the box's middle (`haze_mask::island_value`, the CPU copy of `haze_island.wgsl`).
fn behind_silhouette(
    model: &LoadedModel,
    class: sf_render::shadow::ShadowClass,
    level: usize,
    pitch: f64,
    k: f32,
    haze: &sf_data::haze_look::HazeLook,
) -> f32 {
    let b = glb::bounds_of(model);
    let footprint = [(b.max.x - b.min.x) * k, (b.max.z - b.min.z) * k];
    let mid = [0.5 * (b.min.x + b.max.x) * k, 0.5 * (b.min.z + b.max.z) * k];
    let shadow = sf_data::shadow_look::ShadowLook::embedded();
    let half = sf_render::shadow::half_extents(&shadow, class, footprint);
    let parts = &model.levels[level].parts;
    let to_unit = |i: usize| {
        let mut m = parts[i].rest;
        let mut p = parts[i].parent;
        while let Some(q) = p {
            m = parts[q].rest * m;
            p = parts[q].parent;
        }
        m
    };
    let back = 1.0 / pitch.tan() as f32;
    let strength = haze.units.clear_strength.max(1e-6);
    let mut least: f32 = 1.0;
    for h in 0..HEADINGS {
        // The camera looks along -z of the world; in the unit's frame turned by the heading that is this way.
        let (sn, cs) = (std::f32::consts::TAU * h as f32 / HEADINGS as f32).sin_cos();
        let away = [sn, -cs];
        for (i, part) in parts.iter().enumerate() {
            let m = to_unit(i);
            for v in &part.mesh.vertices {
                let p = m.transform_point3(Vec3::from_array(v.position)) * k;
                let ground = [
                    p.x + away[0] * p.y.max(0.0) * back - mid[0],
                    p.z + away[1] * p.y.max(0.0) * back - mid[1],
                ];
                let v = sf_render::haze_mask::island_value(haze, half, ground) / strength;
                least = least.min(v);
            }
        }
    }
    least
}

/// The graded mean of each histogram under `veil`, in L*a*b*.
fn hazed_means(look: &GradeParams, hists: &[(String, Hist)], veil: Veil) -> Vec<[f64; 3]> {
    par_map(hists, |(_, h)| {
        let mut cache = ColourMap::default();
        let total: f64 = h.iter().map(|(_, _, w)| w).sum();
        let mut sum = [0.0; 3];
        for (c, lin, w) in h {
            let shown = if veil == Veil::CLEAR {
                *c
            } else {
                veil.over_linear(*lin)
            };
            let g = graded(look, &mut cache, shown);
            for k in 0..3 {
                sum[k] += g[k] * w;
            }
        }
        lab(sum.map(|v| v / total))
    })
}

/// The smallest body dE of `scene` with the unit under `unit` and the ground under `ground` of the haze `colour`, over
/// the bodies `which` takes, and the case.
fn smallest_body_de(
    scene: &TierScene,
    look: &GradeParams,
    colour: [f64; 3],
    unit: f64,
    ground: f64,
    which: impl Fn(usize) -> bool,
) -> (f64, String) {
    let bodies = scene.body_means(look, Veil::new(unit, colour, 0.0));
    let grounds = scene.ground_means(look, Veil::new(ground, colour, 0.0));
    let mut worst = (f64::MAX, None);
    for (i, bm) in bodies.iter().enumerate() {
        if !which(i) {
            continue;
        }
        for (j, gm) in grounds.iter().enumerate() {
            let d = lab_distance(*bm, *gm);
            if d < worst.0 {
                worst = (d, Some((i, j)));
            }
        }
    }
    let case = worst.1.map_or(String::new(), |(i, j)| {
        format!("{} on {}", scene.bodies[i].0, scene.grounds[j].0)
    });
    (worst.0, case)
}

/// The hazes the tiers are read at: eight amounts from an eighth of the test look's worst on a screen to the worst, at
/// 16:9 and 21:9 (a unit stands anywhere on the screen, so at any haze up to the worst).
fn tier_amounts() -> Vec<(String, f64)> {
    let mut out = Vec::new();
    for (tag, size) in [("16:9", (1920, 1080)), ("21:9", (2560, 1080))] {
        let (w, _) = worst_screen_haze_at(size);
        for k in 1..=8 {
            out.push((format!("{tag} {k}/8"), f64::from(w) * f64::from(k) / 8.0));
        }
    }
    out
}

/// The smallest body dE of each tier per light over every case (plain, occlusion mean and floor; both haze colours;
/// the amounts of `tier_amounts`), with the shipped `haze_look.ron`, the cases under a tier, and the reports.
#[derive(Default)]
struct Tiers {
    /// (a) a unit against the ground of its island's flat part.
    island: std::collections::BTreeMap<String, (f64, String)>,
    /// (b) a unit against the ground behind its silhouette where that lies in the fade ring or past the island.
    ring: std::collections::BTreeMap<String, (f64, String)>,
    /// How many bodies (model, level, pitch) have ground of the ring behind their silhouette, of how many.
    in_ring: (usize, usize),
    /// The smallest island value behind a silhouette, and whose.
    least_behind: (f32, String),
    /// Reported, not a tier: a unit against ground with the screen's full haze (ground no unit stands against
    /// once (b) is vacuous).
    far: std::collections::BTreeMap<String, (f64, String)>,
    /// Reported (WP11.13a): the same minima of (a) and (b) for the painted rifleman of each faction alone, keyed
    /// `<light> <tier> <stem>`. No ring entry means no silhouette of it has ring ground behind it.
    riflemen: std::collections::BTreeMap<String, (f64, String)>,
    failing: Vec<String>,
}

fn keep_least(
    map: &mut std::collections::BTreeMap<String, (f64, String)>,
    name: &str,
    d: f64,
    why: String,
) {
    let e = map
        .entry(name.to_owned())
        .or_insert((f64::MAX, String::new()));
    if d < e.0 {
        *e = (d, why);
    }
}

fn tiers() -> Tiers {
    tiers_with(&sf_data::haze_look::HazeLook::embedded())
}

fn tiers_with(haze: &sf_data::haze_look::HazeLook) -> Tiers {
    let haze = *haze;
    let units = haze.units;
    let mut t = Tiers {
        least_behind: (1.0, String::new()),
        ..Tiers::default()
    };
    let amounts = tier_amounts();
    for (name, light, look) in shipped_pairs() {
        let colours = LightLook::embedded().preset(&name).unwrap().haze;
        for (tag, l) in [
            ("plain", light),
            ("ao 0.966", dimmed(&light, AO_MEASURED_MEAN)),
            ("ao 0.85", dimmed(&light, AO_MEAN_FLOOR)),
        ] {
            let scene = tier_scene(&l, &haze);
            if tag == "plain" && name == "neutral" {
                t.in_ring = (
                    scene.behind.iter().filter(|v| **v < 1.0).count(),
                    scene.behind.len(),
                );
                for (i, v) in scene.behind.iter().enumerate() {
                    if *v < t.least_behind.0 {
                        t.least_behind = (*v, scene.bodies[i].0.clone());
                    }
                }
            }
            // The island values behind the silhouettes, rounded down to 1/64 (more haze: the stricter side).
            let mut steps: Vec<u32> = scene
                .behind
                .iter()
                .filter(|v| **v < 1.0)
                .map(|v| (v * 64.0).floor() as u32)
                .collect();
            steps.sort_unstable();
            steps.dedup();
            for (ctag, colour) in [("colour", colours.colour), ("sun_tint", colours.sun_tint)] {
                let colour = colour.map(f64::from);
                for (atag, w) in &amounts {
                    let unit = w * f64::from(units.share);
                    let strength = f64::from(units.clear_strength);
                    let island = w * (1.0 - strength);
                    let case = format!("{name}/{ctag}/{tag}/{atag}");
                    let (d, why) = smallest_body_de(&scene, &look, colour, unit, island, |_| true);
                    keep_least(&mut t.island, &name, d, format!("{case}: {why}"));
                    if d < MIN_MEAN_DE {
                        t.failing.push(format!("(a) {case}: {why} {d:.2}"));
                    }
                    for stem in ["meridian_rifleman", "veyran_rifleman"] {
                        let own = |i: usize| scene.bodies[i].0.contains(stem);
                        let (d, why) = smallest_body_de(&scene, &look, colour, unit, island, own);
                        if d < f64::MAX {
                            let key = format!("{name:9} (a) island {stem}");
                            keep_least(&mut t.riflemen, &key, d, format!("{case}: {why}"));
                        }
                    }
                    for step in &steps {
                        let v = f64::from(*step) / 64.0;
                        let g = w * (1.0 - v * strength);
                        let (d, why) = smallest_body_de(&scene, &look, colour, unit, g, |i| {
                            scene.behind[i] < 1.0
                                && (scene.behind[i] * 64.0).floor() as u32 == *step
                        });
                        keep_least(
                            &mut t.ring,
                            &name,
                            d,
                            format!("{case}/ground {g:.3}: {why}"),
                        );
                        if d < RING_BODY_DE {
                            t.failing
                                .push(format!("(b) {case}/ground {g:.3}: {why} {d:.2}"));
                        }
                        for stem in ["meridian_rifleman", "veyran_rifleman"] {
                            let own = |i: usize| {
                                scene.bodies[i].0.contains(stem)
                                    && scene.behind[i] < 1.0
                                    && (scene.behind[i] * 64.0).floor() as u32 == *step
                            };
                            let (d, why) = smallest_body_de(&scene, &look, colour, unit, g, own);
                            if d < f64::MAX {
                                let key = format!("{name:9} (b) ring   {stem}");
                                keep_least(&mut t.riflemen, &key, d, format!("{case}: {why}"));
                            }
                        }
                    }
                    if tag == "plain" {
                        let (d, why) = smallest_body_de(&scene, &look, colour, unit, *w, |_| true);
                        keep_least(&mut t.far, &name, d, format!("{case}: {why}"));
                    }
                }
            }
        }
    }
    t
}

/// WP11.11t steps 7 and 8, the owner's tiers (18-12-2026): (a) the body mean against the ground of its own island
/// at least dE 12, (b) against the ground behind its silhouette where that lies in the island's fade ring or past
/// it at least 10.5, at every haze a unit can stand in (eight amounts up to the screen's worst, 16:9 and 21:9),
/// every shipped light with its grade, both haze colours, plain and under the occlusion's mean and floor, every
/// unit model, level, both pitches, eight headings. (c), no limit within 128 px of a glow, is the halo test's.
/// The far-ground minimum (a unit against ground with the screen's full haze, plain) is reported and pinned
/// within 0.1 per light (`FAR_GROUND_BODY_DE`).
#[test]
fn the_readability_tiers_hold_behind_the_silhouette() {
    let t = tiers();
    println!(
        "bodies with ring ground behind the silhouette: {} of {}; least island value behind one {:.3} ({})",
        t.in_ring.0, t.in_ring.1, t.least_behind.0, t.least_behind.1
    );
    for (tier, m) in [
        ("(a) island", &t.island),
        ("(b) ring", &t.ring),
        ("far ground", &t.far),
    ] {
        for (name, (d, why)) in m {
            println!("{tier:10} {name:9}: {d:6.2}  {why}");
        }
    }
    for (key, (d, why)) in &t.riflemen {
        println!("rifleman   {key}: {d:6.2}  {why}");
    }
    assert!(t.failing.is_empty(), "{:#?}", t.failing);
    for (name, pinned) in FAR_GROUND_BODY_DE {
        let got = t.far[name].0;
        assert!(
            (got - pinned).abs() < 0.1,
            "far ground {name}: {got:.2} against {pinned}"
        );
    }
}

/// A probe for step 8: the island values behind the silhouettes for other island edges, and with `SF_TIERS=1` the
/// tiers. `SF_ISLAND_PROBE="1.25,1.0,2.5,2.0;1.0,0.5,1.5,1.0"` (flat radii, flat plus_m, outer radii, outer
/// plus_m). Run by hand.
#[test]
#[ignore = "a probe, run by hand"]
fn probe_the_island() {
    let Ok(spec) = std::env::var("SF_ISLAND_PROBE") else {
        return;
    };
    let classes = unit_classes();
    for case in spec.split(';') {
        let v: Vec<f32> = case.split(',').map(|x| x.parse().unwrap()).collect();
        let mut haze = sf_data::haze_look::HazeLook::embedded();
        haze.units.clear_flat.radii = v[0];
        haze.units.clear_flat.plus_m = v[1];
        haze.units.clear_outer.radii = v[2];
        haze.units.clear_outer.plus_m = v[3];
        let mut least = std::collections::BTreeMap::new();
        let mut in_ring = 0;
        let mut n = 0;
        for file in units() {
            let model = load(&file);
            for level in 0..model.levels.len() {
                for (pitch, k) in pitches().into_iter().zip(model_scales()) {
                    let b = behind_silhouette(model, classes[&file], level, pitch, k, &haze);
                    n += 1;
                    if b < 1.0 {
                        in_ring += 1;
                    }
                    let e = least
                        .entry(format!("{:?}", classes[&file]))
                        .or_insert((1.0_f32, String::new()));
                    if b < e.0 {
                        *e = (
                            b,
                            format!("{file} lod{level} pitch {:.1}", pitch.to_degrees()),
                        );
                    }
                }
            }
        }
        println!("{case}: {in_ring} of {n} in the ring; least {least:?}");
        if std::env::var_os("SF_TIERS").is_some() {
            let t = tiers_with(&haze);
            for (tier, m) in [("(a) island", &t.island), ("(b) ring", &t.ring)] {
                for (name, (d, why)) in m {
                    println!("    {tier:10} {name:9}: {d:6.2}  {why}");
                }
            }
            println!(
                "    {} cases under a tier: {:#?}",
                t.failing.len(),
                t.failing.iter().take(6).collect::<Vec<_>>()
            );
        }
    }
}

/// The haze colours of a preset, or those `SF_HAZE_COLOURS="day:0.2,0.24,0.3;overcast:0.28,0.29,0.31"` names in place
/// of its `colour` (linear RGB; for the probes: a candidate without a rebuild).
fn haze_colours_of(name: &str) -> sf_data::light_look::HazeColours {
    let mut c = LightLook::embedded().preset(name).unwrap().haze;
    if let Ok(spec) = std::env::var("SF_HAZE_COLOURS") {
        for case in spec.split(';') {
            let (preset, rgb) = case.split_once(':').unwrap();
            if preset == name {
                let v: Vec<f32> = rgb.split(',').map(|x| x.parse().unwrap()).collect();
                c.colour = [v[0], v[1], v[2]];
            }
        }
    }
    c
}

/// WP11.11k3a step 2: the far column of every shipped light (plain): the smallest body dE of a unit at haze 0 against
/// ground at the screen's haze, at the full haze of each screen ratio and over the eight amounts of `tier_amounts`.
fn print_far_column() {
    let haze = sf_data::haze_look::HazeLook::embedded();
    println!(
        "units.share {} (the far column holds the unit at 0 only while it is 0); tier (b) is {RING_BODY_DE}",
        haze.units.share
    );
    let amounts = tier_amounts();
    for (name, light, look) in shipped_pairs() {
        let colours = haze_colours_of(&name);
        let scene = tier_scene(&light, &haze);
        let (mut all, mut full) = ((f64::MAX, String::new()), (f64::MAX, String::new()));
        for (ctag, colour) in [("colour", colours.colour), ("sun_tint", colours.sun_tint)] {
            for (atag, w) in &amounts {
                let (d, why) =
                    smallest_body_de(&scene, &look, colour.map(f64::from), 0.0, *w, |_| true);
                let case = format!("{ctag}/{atag} (haze {w:.3}): {why}");
                if d < all.0 {
                    all = (d, case.clone());
                }
                if atag.ends_with("8/8") && d < full.0 {
                    full = (d, case);
                }
            }
        }
        let verdict = if all.0 >= RING_BODY_DE {
            "reaches"
        } else {
            "misses"
        };
        println!(
            "far column {name:9}: full haze {:6.2} ({}); any amount {:6.2} ({}); {verdict} {RING_BODY_DE}",
            full.0, full.1, all.0, all.1
        );
    }
}

/// A probe for WP11.11k3a step 1: the step at the edge of a unit's clear island, by calculation. The ground inside
/// (haze 0) against the ground just outside (haze `a`) as the game draws and grades it, per light and terrain: the
/// sRGB bytes, dE and dL. `SF_DISC_PROBE="0.05,0.11,0.2"` (the amounts a), with `SF_HAZE_COLOURS` as above. Run by hand.
#[test]
#[ignore = "a probe, run by hand"]
fn probe_the_disc() {
    let Ok(spec) = std::env::var("SF_DISC_PROBE") else {
        return;
    };
    let amounts: Vec<f64> = spec.split(',').map(|v| v.parse().unwrap()).collect();
    for (name, light, look) in shipped_pairs() {
        let colours = haze_colours_of(&name);
        let mut cache = ColourMap::default();
        for (tname, px) in terrains(&light) {
            if !tname.starts_with("grass") {
                continue;
            }
            let inside = mean_px(
                &px.iter()
                    .step_by(4)
                    .map(|p| graded(&look, &mut cache, *p))
                    .collect::<Vec<_>>(),
            );
            for a in &amounts {
                let h = Haze {
                    amount: *a,
                    unit: *a,
                    colour: colours.colour.map(f64::from),
                    add: 0.0,
                };
                let outside = mean_px(
                    &px.iter()
                        .step_by(4)
                        .map(|p| graded(&look, &mut cache, h.on_ground().over(*p)))
                        .collect::<Vec<_>>(),
                );
                let (li, lo) = (lab(inside), lab(outside));
                let b = |c: [f64; 3]| c.map(|v| (v * 255.0).round() as i32);
                println!(
                    "{name:9} {tname:12} haze {a:.2}: inside {:?} outside {:?}  dE {:5.2} dL {:5.2}",
                    b(inside),
                    b(outside),
                    de(inside, outside),
                    lo[0] - li[0]
                );
            }
        }
    }
}

/// A probe for step 8: the smallest body dE with the unit and the ground under fixed haze amounts, per light, plain
/// and under the occlusion's floor. `SF_TIER_PROBE="0,0;0,0.256;0.02,0.256"` (unit amount, ground amount). Run by
/// hand.
#[test]
#[ignore = "a probe, run by hand"]
fn probe_the_tiers() {
    let Ok(spec) = std::env::var("SF_TIER_PROBE") else {
        return;
    };
    // WP11.11k3a: `SF_TIER_PROBE=far` prints the far column, the unit at 0 (`units.share` 0) and the ground at the
    // screen's full haze, per light, over both haze colours, at every amount of `tier_amounts` and at the full
    // haze alone, plain, and says whether the column reaches `RING_BODY_DE`. It decides nothing; the rim package
    // reads it.
    if spec == "far" {
        print_far_column();
        return;
    }
    let pairs: Vec<(f64, f64)> = spec
        .split(';')
        .map(|p| {
            let v: Vec<f64> = p.split(',').map(|x| x.parse().unwrap()).collect();
            (v[0], v[1])
        })
        .collect();
    for (name, light, look) in shipped_pairs() {
        let colours = haze_colours_of(&name);
        for (tag, l) in [("plain", light), ("ao 0.85", dimmed(&light, AO_MEAN_FLOOR))] {
            let scene = tier_scene(&l, &sf_data::haze_look::HazeLook::embedded());
            for (ctag, colour) in [("colour", colours.colour), ("sun_tint", colours.sun_tint)] {
                for (u, g) in &pairs {
                    let (d, why) =
                        smallest_body_de(&scene, &look, colour.map(f64::from), *u, *g, |_| true);
                    println!("{name:9} {tag:8} {ctag:8} unit {u:.3} ground {g:.3}: {d:6.2} {why}");
                }
            }
        }
    }
}

/// How much haze each shipped light takes before a limit is missed (bisection on the haze amount, plain and
/// under the occlusion's mean): the margin the shipped numbers are chosen inside. Run by hand with
/// `cargo test -p sf_render --test terrain_readability the_haze_a_light_takes -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, minutes in a debug build; the numbers are in docs/rules/haze_look.md"]
fn the_haze_a_light_takes_before_a_limit_is_missed() {
    for (name, light, look) in shipped_pairs() {
        for (tag, l) in [("plain", light), ("ao", dimmed(&light, AO_MEAN_FLOOR))] {
            let mut allowed = f32::MAX;
            for (case, _) in haze_cases(&name, 0.0) {
                let (mut lo, mut hi) = (0.0_f32, 0.3_f32);
                for _ in 0..7 {
                    let mid = (lo + hi) * 0.5;
                    let haze = haze_cases(&name, mid)
                        .into_iter()
                        .find(|(c, _)| *c == case)
                        .unwrap()
                        .1;
                    let m = graded_margins_hazed(&l, &look, Some(haze));
                    let ok = m.failing.is_empty()
                        && m.close_share <= MAX_CLOSE_SHARE
                        && m.stripe_de >= MIN_STRIPE_DE;
                    if ok {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                println!("{case:20} {tag:5}: limits hold up to a haze of {lo:.3}");
                allowed = allowed.min(lo);
            }
            println!("{name:9} {tag:5}: {allowed:.3}");
        }
    }
}

// WP11.11l: the same limits with the bloom's halo over the haze.
//
// The bloom adds light, equal for a unit and the ground behind it, round a glow source (`docs/rules/bloom_look.md`):
// where no glow source is in reach it adds exactly 0 (`bloom_gpu.rs`), so a scene without glow keeps the margins
// above. Near a glow the halo is a veil, and a veil lowers the dE between a unit and its ground like the haze does.
// `HALO_BUDGET` is the halo (linear light, every channel, after the worst haze of the screen, no occlusion) that
// every shipped light still holds the three limits under (the bisection gave neutral 0.0072, day 0.00039, overcast
// 0.00059, dusk 0.0086, but the full test at 0.0003 missed the body limit in day/colour by 0.08 dE, so 0.0002); `bloom_gpu.rs`'s `the_halo_beyond_its_reach_is_inside_the_readability_budget` holds the bloom to it
// beyond 128 px from a glow. Under the occlusion's mean day and overcast have NO room left for a halo (0.0), the
// haze has used it: a gap, see `docs/rules/bloom_look.md`.

/// The halo the limits are measured under, linear light per channel: `sf_render::bloom::HALO_BUDGET`, the one the
/// GPU test holds the bloom to.
const HALO_BUDGET: f64 = sf_render::bloom::HALO_BUDGET as f64;

/// Every shipped light with its grade keeps the three limits under the worst haze of the screen and the budget
/// halo of the bloom (plain: under the occlusion's mean there is no room, see above). Prints the smallest margins.
#[test]
fn every_shipped_light_keeps_the_three_limits_under_the_haze_and_the_bloom_halo() {
    let (amount, _) = worst_screen_haze();
    let mut failing = Vec::new();
    let mut smallest = (f64::MAX, String::new());
    for (name, light, look) in shipped_pairs() {
        // WP11.11k-2: the unit and its ground in the clear island; under the occlusion's mean too now.
        for (tag, l) in [
            ("plain", light),
            ("ao 0.966", dimmed(&light, AO_MEASURED_MEAN)),
        ] {
            for (case, mut haze) in island_cases(&name, amount) {
                haze.add = HALO_BUDGET;
                let m = graded_margins_hazed(&l, &look, Some(haze));
                print_margins(
                    &format!("{case}/{tag}/haze {amount:.3}/halo {HALO_BUDGET}"),
                    &m,
                );
                if m.body_de < smallest.0 {
                    smallest = (m.body_de, format!("{case}/{tag}"));
                }
                if !m.failing.is_empty()
                    || m.close_share > MAX_CLOSE_SHARE
                    || m.stripe_de < MIN_STRIPE_DE
                {
                    failing.push(format!("{case}/{tag}: {:?}", m.failing));
                }
            }
        }
    }
    println!(
        "smallest body dE under haze and halo: {:.2} ({})",
        smallest.0, smallest.1
    );
    assert!(failing.is_empty(), "{failing:#?}");
}

/// How much halo each shipped light takes after the worst haze before a limit is missed (bisection on the halo,
/// plain and under the occlusion's mean). Run by hand with
/// `cargo test -p sf_render --test terrain_readability the_halo_a_light_takes -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, minutes in a debug build; the numbers are in docs/rules/bloom_look.md"]
fn the_halo_a_light_takes_before_a_limit_is_missed() {
    let (amount, _) = worst_screen_haze();
    for (name, light, look) in shipped_pairs() {
        for (tag, l) in [
            ("plain", light),
            ("ao 0.966", dimmed(&light, AO_MEASURED_MEAN)),
        ] {
            let mut allowed = f64::MAX;
            for (case, haze) in island_cases(&name, amount) {
                let (mut lo, mut hi) = (0.0_f64, 0.05_f64);
                for _ in 0..8 {
                    let mid = (lo + hi) * 0.5;
                    let m = graded_margins_hazed(&l, &look, Some(Haze { add: mid, ..haze }));
                    let ok = m.failing.is_empty()
                        && m.close_share <= MAX_CLOSE_SHARE
                        && m.stripe_de >= MIN_STRIPE_DE;
                    if ok {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                println!("{case:20} {tag:8}: limits hold up to a halo of {lo:.5}");
                allowed = allowed.min(lo);
            }
            println!("{name:9} {tag:8}: {allowed:.5}");
        }
    }
}

/// A probe for choosing haze colours: `SF_HAZE_PROBE="day:0.02:0.14,0.16,0.19;dusk:..."` (preset, amount, linear
/// colour), printing the margins plain and under the occlusion's measured mean. Run by hand.
#[test]
#[ignore = "a probe, run by hand"]
fn probe_a_haze() {
    let Ok(spec) = std::env::var("SF_HAZE_PROBE") else {
        return;
    };
    for case in spec.split(';') {
        let parts: Vec<&str> = case.split(':').collect();
        let colour: Vec<f64> = parts[2].split(',').map(|v| v.parse().unwrap()).collect();
        let amount: f64 = parts[1].parse().unwrap();
        let haze = Haze {
            amount,
            unit: amount,
            colour: [colour[0], colour[1], colour[2]],
            add: parts.get(3).map_or(0.0, |v| v.parse().unwrap()),
        };
        let (_, light, look) = shipped_pairs()
            .into_iter()
            .find(|(n, _, _)| n == parts[0])
            .unwrap();
        for (tag, l) in [("plain", light), ("ao 0.966", dimmed(&light, 0.966))] {
            let m = graded_margins_hazed(&l, &look, Some(haze));
            print_margins(&format!("{case} {tag}"), &m);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// WP11.11p: the dust behind moving vehicles (docs/rules/dust.md).
//
// The dust is drawn on the ground before the models, so a unit is never under it (`gpu::haze_gpu::
// a_unit_is_never_under_the_dust`: the unit's pixels are bit for bit the ones without dust). What the dust changes
// is the ground the unit is read against: at an opacity `g` the ground is `ground * (1 - g) + dust * g`, the dust
// being the ground's own colour paled (`effects.ron` `dust`, `Dust::puff_colour`) and lit like level ground (the
// game multiplies the disc's colour by `Lighting::lit` of straight up). The owner's tier for a unit in its own
// and its neighbours' dust is the body limit (dE 12 against the ground it stands on): it is held here for every
// opacity up to 1, a ground that is all dust, which is more than any column can make. The other two limits
// (close share, stripe) are held under the dust except for the measured misses of `DUST_MISSES` (all at dusk, all
// the yellow stripes), each pinned by its value: a new miss, a miss gone or a value moved fails.
// ---------------------------------------------------------------------------------------------

/// The opacities of dust on the ground the test reads at: thin to a ground that is all dust.
const DUST_OPACITIES: [f64; 5] = [0.1, 0.25, 0.45, 0.7, 1.0];

/// The stripe and close-share cases under dust that miss their limit, measured (WP11.11p fix round; re-pinned in
/// WP11.11t round 2 after the road's dust was made paler: two cases at opacity 0.7 are gone), with the
/// stripe's dE (a stripe case is pinned within 0.2 dE, a close-share case within 0.02). For X1's budget table
/// (`wp/11.11s-readability-sum`): the road's dust is pale yellow at dusk, near the yellow team colours.
const DUST_MISSES: &[(&str, f64)] = &[
    ("dusk, opacity 0.1: stripe [240, 228, 66] on road", 29.10),
    (
        "dusk, opacity 0.1: stripe [240, 228, 66] on road_photo",
        29.10,
    ),
    ("dusk, opacity 0.25: stripe [240, 228, 66] on road", 26.53),
    (
        "dusk, opacity 0.25: stripe [240, 228, 66] on road_photo",
        26.56,
    ),
    ("dusk, opacity 0.45: stripe [240, 228, 66] on road", 24.03),
    (
        "dusk, opacity 0.45: stripe [240, 228, 66] on road_photo",
        24.15,
    ),
    ("dusk, opacity 0.45: stripe [245, 205, 40] on road", 29.27),
    (
        "dusk, opacity 0.45: stripe [245, 205, 40] on road_photo",
        29.38,
    ),
    ("dusk, opacity 0.7: stripe [240, 228, 66] on road", 24.23),
    (
        "dusk, opacity 0.7: stripe [240, 228, 66] on road_photo",
        24.27,
    ),
    ("dusk, opacity 1: stripe [240, 228, 66] on grass", 28.99),
    (
        "dusk, opacity 1: stripe [240, 228, 66] on grass_photo",
        28.99,
    ),
    ("dusk, opacity 1: stripe [240, 228, 66] on road", 28.21),
    (
        "dusk, opacity 1: stripe [240, 228, 66] on road_photo",
        28.21,
    ),
];

/// The measurement with the ground of `terrain` under its own dust at opacity `g` (the unit clear): the smallest
/// body dE of any unit on that ground (its plain and its photo look), the cases of it under the body limit, and
/// the cases under the other two limits with their worst value (dE of a stripe, share of a close-share case).
fn under_ground_dust(
    light: &Lighting,
    look: &GradeParams,
    dust: &sf_data::effects::Dust,
    terrain: &str,
    g: f64,
) -> (f64, Vec<String>, Vec<(String, f64)>) {
    let looks = TerrainLooks::embedded();
    let puff = dust
        .puff_colour(terrain, looks.look_for(terrain).color)
        .unwrap();
    let colour = render_srgb8(light, [puff.0, puff.1, puff.2]).map(srgb_to_lin);
    // Only this ground is under this dust, and a unit is never under it.
    let here = |name: &str| name == terrain || name.strip_suffix("_photo") == Some(terrain);
    let m = measure_margins(
        light,
        light,
        look,
        Veil::new(g, colour, 0.0),
        Veil::CLEAR,
        here,
    );
    let on_here = |key: &str| key.rsplit_once(" on ").is_some_and(|(_, name)| here(name));
    let body = m
        .unit_body
        .iter()
        .filter(|((_, name), _)| here(name))
        .map(|(_, d)| *d)
        .fold(f64::MAX, f64::min);
    let (under_body, under_other): (Vec<String>, Vec<String>) = m
        .failing
        .keys()
        .filter(|k| on_here(k))
        .cloned()
        .partition(|k| k.starts_with("body mean"));
    let under_other = under_other
        .into_iter()
        .map(|k| {
            let v = m.worst[&k];
            (k, v)
        })
        .collect();
    (body, under_body, under_other)
}

#[test]
fn every_unit_keeps_the_body_limit_on_ground_under_any_amount_of_its_dust() {
    let dust = sf_data::effects::Effects::embedded().dust;
    let mut worst = (f64::MAX, String::new());
    let mut others = std::collections::BTreeMap::new();
    let mut grounds = 0;
    let mut missed = Vec::new();
    for (name, light, look) in shipped_pairs() {
        for (terrain, entry) in &dust.by_terrain {
            if entry.amount <= 0.0 {
                continue;
            }
            grounds += 1;
            for g in DUST_OPACITIES {
                let (body, under_body, under_other) =
                    under_ground_dust(&light, &look, &dust, terrain, g);
                if !under_body.is_empty() || body < MIN_MEAN_DE {
                    missed.push(format!(
                        "preset {name}, {terrain} under dust at {g}: body dE {body:.2}, {under_body:?}"
                    ));
                }
                if body < worst.0 {
                    worst = (body, format!("{name}, {terrain}, opacity {g}"));
                }
                for (k, v) in under_other {
                    others.insert(format!("{name}, opacity {g}: {k}"), v);
                }
            }
        }
    }
    assert!(
        grounds >= 12,
        "every light, at least three dusty grounds: {grounds}"
    );
    println!(
        "ground dust: smallest body dE {:.2} ({}), limit {MIN_MEAN_DE}",
        worst.0, worst.1
    );
    println!(
        "ground dust: cases under the close-share or stripe limit: {}",
        others.len()
    );
    for (k, v) in &others {
        println!("  (\"{k}\", {v:.2}),");
    }
    assert!(missed.is_empty(), "the body limit under dust: {missed:#?}");
    let pinned: std::collections::BTreeMap<String, f64> = DUST_MISSES
        .iter()
        .map(|(k, v)| (k.to_string(), *v))
        .collect();
    let new: Vec<_> = others.keys().filter(|k| !pinned.contains_key(*k)).collect();
    let gone: Vec<_> = pinned.keys().filter(|k| !others.contains_key(*k)).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "the stripe and close-share misses under dust: new {new:#?}, gone {gone:#?}"
    );
    for (k, v) in &others {
        let tolerance = if k.contains("close share") { 0.02 } else { 0.2 };
        assert!(
            (v - pinned[k]).abs() <= tolerance,
            "{k}: {v:.3} against the pinned {}",
            pinned[k]
        );
    }
}

/// WP11.11j1: confirms the per-map far-mean bound of `docs/rules/terrain.md` — the linear-light
/// blend of the splat layers' `far_mean`s over each map's grass cells lies within 20 RGB of the
/// grass minimap colour (81, 84, 27) and at least 40 RGB from every other type's minimap colour
/// and every ore fill level.
#[test]
fn splat_far_mean_of_grass_areas_stays_within_bounds() {
    use sf_data::terrain::TerrainTypes;
    use sf_data::terrain_weights::{TerrainWeights, generate};
    use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet, srgb_to_linear};

    let lin_to_srgb_u8 = |l: f32| -> f64 {
        let l = l.clamp(0.0, 1.0);
        let c = if l <= 0.003_130_8 {
            12.92 * l
        } else {
            1.055 * l.powf(1.0 / 2.4) - 0.055
        };
        f64::from(c) * 255.0
    };
    let rgb_dist = |a: [f64; 3], b: [u8; 3]| -> f64 {
        ((a[0] - f64::from(b[0])).powi(2)
            + (a[1] - f64::from(b[1])).powi(2)
            + (a[2] - f64::from(b[2])).powi(2))
        .sqrt()
    };

    let set = SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).expect("splat set");
    let types = TerrainTypes::embedded();
    let looks = TerrainLooks::embedded();
    let rules = TerrainWeights::embedded();
    let grass_id = types.id_of("grass").expect("grass id");
    let grass_rgb = looks.look_for("grass").minimap_color();

    let mut others: Vec<(String, [u8; 3])> = Vec::new();
    for t in types.iter() {
        if t.name != "grass" {
            others.push((t.name.clone(), looks.look_for(&t.name).minimap_color()));
        }
    }
    if let Some(res) = looks.resource() {
        for (i, lvl) in res.levels.iter().enumerate() {
            others.push((format!("ore_level_{i}"), lvl.minimap));
        }
    }

    let maps = [
        (
            "m1",
            sf_data::map::Map::load(&assets().join("maps/m1")).unwrap(),
        ),
        (
            "m2",
            sf_data::map::Map::load(&assets().join("maps/m2")).unwrap(),
        ),
        (
            "gen64_seed1",
            sf_data::map::generate::generate_cells(64, 64, 1),
        ),
    ];
    for (label, map) in &maps {
        let mask = generate(map, &types, &rules);
        let terrain = map.terrain().expect("terrain layer");
        let mut sums = [0.0f64; 5];
        let mut count = 0u64;
        for z in 0..map.height() {
            for x in 0..map.width() {
                if terrain.get(x / 4, z / 4) != Some(grass_id) {
                    continue;
                }
                let [dry, earth, mud, stone] = mask.texel(x, z);
                let green = mask.green(x, z);
                sums[0] += f64::from(green) / 255.0;
                sums[1] += f64::from(dry) / 255.0;
                sums[2] += f64::from(earth) / 255.0;
                sums[3] += f64::from(mud) / 255.0;
                sums[4] += f64::from(stone) / 255.0;
                count += 1;
            }
        }
        assert!(count > 0, "{label}: no grass texels");
        let mut lin = [0.0f32; 3];
        for (i, s) in sums.iter().enumerate() {
            let w = (*s / count as f64) as f32;
            let fm = set.layers[i].far_mean_srgb;
            lin[0] += w * srgb_to_linear(fm[0]);
            lin[1] += w * srgb_to_linear(fm[1]);
            lin[2] += w * srgb_to_linear(fm[2]);
        }
        let srgb = lin.map(lin_to_srgb_u8);
        let d_grass = rgb_dist(srgb, grass_rgb);
        println!(
            "splat far mean {label}: sRGB ({:.1}, {:.1}, {:.1}), dist to grass = {d_grass:.1}",
            srgb[0], srgb[1], srgb[2]
        );
        assert!(
            d_grass <= 20.0,
            "{label}: grass far mean {srgb:?} is {d_grass:.1} RGB from grass {grass_rgb:?} (limit 20)"
        );
        for (other_name, other_rgb) in &others {
            let d = rgb_dist(srgb, *other_rgb);
            assert!(
                d >= 40.0,
                "{label}: grass far mean {srgb:?} is only {d:.1} RGB from {other_name} {other_rgb:?} (limit 40)"
            );
        }
    }
}

/// A picture of the tuft atlas on the ground it stands on (WP11.11j2), as rendered in `light`.
struct Tufted {
    /// The splat layer and the picture.
    name: String,
    /// The ground bare, the tuft itself, and the two mixed by how much of the screen the tufts cover.
    bare: [f64; 3],
    tuft: [f64; 3],
    mixed: [f64; 3],
    /// The tuft in the tone farthest from the ground that a tuft of the scatter can have: the mean over the
    /// whole tuft. Its tip alone is lighter and is not measured.
    farthest: [f64; 3],
}

/// Every pair of ground layer and tuft that the scatter makes, with the shipped numbers.
fn tufted_grounds(light: &Lighting) -> Vec<Tufted> {
    tufted_grounds_with(
        light,
        TerrainLooks::embedded().tufts().expect("the shipped tufts"),
    )
}

/// [`tufted_grounds`] with the tuft numbers `look`. The share of the screen is an upper bound at the flattest
/// pitch of the readability views: every card at its largest size, none behind another, one card turned to
/// the eye (a card square to the line of sight and leaned back covers at most `1 / sin(pitch)` of its
/// ground area on the screen).
fn tufted_grounds_with(light: &Lighting, look: &sf_render::terrain_look::TuftLook) -> Vec<Tufted> {
    use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatManifest};

    let text = std::fs::read_to_string(assets().join(SPLAT_MANIFEST_PATH)).unwrap();
    let splat = SplatManifest::from_ron(&text).unwrap();
    let set = sf_render::tufts::TuftSet::load(&assets(), &look.manifest).unwrap();
    let d = look.density;
    let up = [0.0, 1.0, 0.0];
    let mut out = Vec::new();
    for (layer, cells, density) in [
        (0, 0..3, d.green),
        (0, 5..6, d.green),
        (1, 3..5, d.dry),
        (2, 6..8, d.stones_on_earth),
        (4, 6..8, d.stones_on_stone),
    ] {
        let far = splat.layers[layer]
            .far_mean
            .map(|c| srgb_to_lin(f64::from(c) / 255.0));
        for cell in &set.cells[cells] {
            // The mean of the opaque texels, in linear light, darker at the foot and lighter at the tip, each
            // pulled to the ground as the shader does at its height (`own` is the part that is not the ground).
            let [u0, v0, u1, v1] = cell.uv.map(f64::from);
            let mut sum = [0.0; 3];
            let mut n = 0.0;
            let mut own = 0.0;
            for (i, p) in cell.picture.rgba().chunks_exact(4).enumerate() {
                if p[3] < 128 {
                    continue;
                }
                let v = ((i / 256) as f64 + 0.5) / 256.0;
                let height = (v1 - v) / (v1 - v0);
                let shade = 1.0 + f64::from(look.height_light) * (2.0 * height - 1.0);
                let keep = 1.0 - f64::from(sf_render::tufts::ground_pull(look, height as f32));
                for k in 0..3 {
                    sum[k] += srgb_to_lin(f64::from(p[k]) / 255.0) * shade * keep;
                }
                own += keep;
                n += 1.0;
            }
            let card = (u1 - u0) * (v1 - v0) * 65536.0;
            let tuft = std::array::from_fn(|k| sum[k] / n + far[k] * (1.0 - own / n));
            let share = f64::from(look.per_m2 * density * look.scale_max * look.scale_max)
                * f64::from(cell.size_m[0] * cell.size_m[1])
                * (n / card)
                / pitches().into_iter().fold(f64::MAX, f64::min).sin();
            // Every tone that differs in the two bytes the hash gives, a step apart.
            let farthest = (0..4096u32)
                .map(|i| {
                    let tone = sf_render::tufts::tone(look, (i * 4093) << 3);
                    let own = std::array::from_fn(|k| {
                        sum[k] / n * f64::from(tone[k]) + far[k] * (1.0 - own / n)
                    });
                    shown(light, own, up)
                })
                .max_by(|a, b| {
                    let bare = shown(light, far, up);
                    de(*a, bare).total_cmp(&de(*b, bare))
                })
                .expect("tones");
            let mixed = std::array::from_fn(|k| far[k] + (tuft[k] - far[k]) * share.min(1.0));
            out.push(Tufted {
                name: format!("{} on {}", cell.name, splat.layers[layer].name),
                bare: shown(light, far, up),
                tuft: shown(light, tuft, up),
                mixed: shown(light, mixed, up),
                farthest,
            });
        }
    }
    out
}

/// The most a grass tuft may differ from its ground.
const MAX_TUFT_DE: f64 = 8.0;

/// The measured dE of every grass tuft to its bare ground at the shipped numbers (WP11.11j2b), by name.
const TUFT_DE: [(&str, f64); 6] = [
    ("green_a on grass_green", 4.39),
    ("green_b on grass_green", 4.45),
    ("green_c on grass_green", 4.18),
    ("mixed on grass_green", 4.85),
    ("dry_a on grass_dry", 4.51),
    ("dry_b on grass_dry", 4.34),
];

/// WP11.11j2: a tuft belongs to its ground, so that grassland reads as one surface. The stone clusters are
/// things on the ground, not the ground, and are only printed. WP11.11j2b: the six values are pinned, and each
/// is at least 0.3 nearer to the ground than the same tuft with no pull to it (`ground_blend` 0).
#[test]
fn a_tuft_is_close_to_the_ground_it_stands_on() {
    let light = Lighting::default();
    let mut unpulled = TerrainLooks::embedded().tufts().unwrap().clone();
    unpulled.ground_blend = 0.0;
    unpulled.foot_blend = 0.0;
    let loose = tufted_grounds_with(&light, &unpulled);
    let mut grass = 0;
    for (t, free) in tufted_grounds(&light).into_iter().zip(loose) {
        let (d, d0) = (de(t.tuft, t.bare), de(free.tuft, free.bare));
        println!(
            "{}: dE {d:.2} (no pull {d0:.2}), mixed {:.2}, farthest tone {:.2}",
            t.name,
            de(t.mixed, t.bare),
            de(t.farthest, t.bare)
        );
        if !t.name.starts_with("stones") {
            assert!(d <= MAX_TUFT_DE, "{}: dE {d:.2}", t.name);
            let far = de(t.farthest, t.bare);
            assert!(far <= MAX_TUFT_DE, "{}: farthest tone {far:.2}", t.name);
            let want = TUFT_DE.iter().find(|w| w.0 == t.name).expect(&t.name).1;
            assert!(
                (d - want).abs() <= 0.1,
                "{}: dE {d:.2}, pinned {want}",
                t.name
            );
            assert!(
                d + 0.3 <= d0,
                "{}: {d:.2} against {d0:.2} with no pull",
                t.name
            );
            assert!(de(t.mixed, t.bare) <= 2.5, "{}: mixed", t.name);
            grass += 1;
        }
    }
    assert_eq!(grass, 6);
}

/// WP11.11j2: tufts do not take the body of a unit under the limit on the ground it had it on. WP11.11j1b: that
/// holds on every ground that carries tufts, the bare cracked earth included (the three pinned misses of j1 are gone).
#[test]
fn tufted_grass_keeps_the_body_limit_of_12() {
    let light = Lighting::default();
    let grounds = tufted_grounds(&light);
    for file in units() {
        let model = load(&file);
        for (level, (at, pitch)) in (0..model.levels.len())
            .flat_map(|l| pitches().into_iter().enumerate().map(move |p| (l, p)))
        {
            let mean = mean_of(&body(&light, model, level, pitch));
            for t in &grounds {
                let (bare, mixed) = (de(mean, t.bare), de(mean, t.mixed));
                let what = format!(
                    "{file} L{level} pitch {at}, {}: {bare:.2} to {mixed:.2}",
                    t.name
                );
                assert!(bare >= MIN_MEAN_DE && mixed >= MIN_MEAN_DE, "{what}");
            }
        }
    }
}

/// WP11.11j1b: the Meridian rifleman, the unit nearest to the bare cracked earth, keeps room over the limit of 12
/// on it at every level of detail and pitch (measured 12.85 at the worst for the painted rifleman of set v6, at level 0
/// from zoom 0.30, with the earth's mean at (114, 91, 62); the test prints the level and pitch of the worst case and
/// holds it to 12.7).
#[test]
fn the_rifleman_has_room_on_cracked_earth() {
    let light = Lighting::default();
    let earth = tufted_grounds(&light)
        .into_iter()
        .find(|t| t.name.ends_with("earth_cracked"))
        .expect("a tuft on the earth");
    let file = units()
        .into_iter()
        .find(|f| f.ends_with("meridian_rifleman.glb"))
        .expect("the Meridian rifleman is a unit");
    let model = load(&file);
    let (mut worst, mut at) = (f64::MAX, (0, 0));
    for level in 0..model.levels.len() {
        for (i, pitch) in pitches().into_iter().enumerate() {
            let mean = mean_of(&body(&light, model, level, pitch));
            let d = de(mean, earth.bare);
            if d < worst {
                (worst, at) = (d, (level, i));
            }
        }
    }
    println!("worst {worst:.2} at L{} pitch {}", at.0, at.1);
    assert!(
        worst >= 12.7,
        "worst {worst:.2}: the earth or the body moved"
    );
}

/// The colour factors of the slow fields of the splat (WP11.18c1, `terrain.wgsl` `eval_splat`): none, and the two ends
/// of the noise, which the ground comes near in few places. Only grass takes them (WP11.18c3).
fn field_ends(layer: &str) -> [(&'static str, [f64; 3]); 3] {
    let looks = TerrainLooks::embedded();
    let r = looks.splat().expect("splat settings").repeat;
    let grass = layer.starts_with("grass");
    let amount = if grass { f64::from(r.vary_amount) } else { 0.0 };
    let end = |tint: [f32; 3]| tint.map(|c| 1.0 + amount * (f64::from(c) - 1.0));
    [
        ("plain", [1.0; 3]),
        ("cool", end(r.vary_cool)),
        ("warm", end(r.vary_warm)),
    ]
}

/// The smallest body dE of every unit on one splat layer's `far_mean`, at one end of the fields.
struct LayerMargin {
    light: String,
    layer: String,
    end: &'static str,
    de: f64,
    who: String,
}

/// [`LayerMargin`]s under the default light and under every shipped light with its grade (the body mean is graded as one
/// colour, which differs from the mean of the graded faces by under a level).
fn layer_margins() -> Vec<LayerMargin> {
    use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatManifest};
    let text = std::fs::read_to_string(assets().join(SPLAT_MANIFEST_PATH)).unwrap();
    let splat = SplatManifest::from_ron(&text).unwrap();
    let mut cases: Vec<(String, Lighting, Option<GradeParams>)> =
        vec![("default".to_owned(), Lighting::default(), None)];
    for (name, light, grade) in shipped_pairs() {
        cases.push((name, light, Some(grade)));
    }
    let mut out = Vec::new();
    for (name, light, grade) in &cases {
        let mut cache = ColourMap::default();
        let mut seen = |c: [f64; 3]| match grade {
            Some(look) => graded(look, &mut cache, c),
            None => c,
        };
        let mut bodies = Vec::new();
        for file in units() {
            let model = load(&file);
            for level in 0..model.levels.len() {
                for (at, pitch) in pitches().into_iter().enumerate() {
                    let mean = seen(mean_of(&body(light, model, level, pitch)));
                    bodies.push((mean, format!("{file} L{level} p{at}")));
                }
            }
        }
        for layer in &splat.layers {
            for (end, field) in field_ends(&layer.name) {
                let mut far = layer.far_mean.map(|c| srgb_to_lin(f64::from(c) / 255.0));
                for (c, f) in far.iter_mut().zip(field) {
                    *c *= f;
                }
                let ground = seen(shown(light, far, [0.0, 1.0, 0.0]));
                let (de, who) = bodies
                    .iter()
                    .map(|(mean, who)| (de(*mean, ground), who))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .expect("units");
                out.push(LayerMargin {
                    light: name.clone(),
                    layer: layer.name.clone(),
                    end,
                    de,
                    who: who.clone(),
                });
            }
        }
    }
    out
}

/// The stripes of both palettes in the world, lit and graded.
fn player_stripes(light: &Lighting, look: &GradeParams) -> Vec<[f64; 3]> {
    let palette = |file: &str| {
        let text = std::fs::read_to_string(assets().join(file)).unwrap();
        text.split("srgb: (")
            .skip(1)
            .take(4)
            .map(|t| {
                let v: Vec<u8> = t
                    .split(')')
                    .next()
                    .unwrap()
                    .split(',')
                    .map(|x| x.trim().parse().unwrap())
                    .collect();
                [v[0], v[1], v[2]]
            })
            .collect::<Vec<_>>()
    };
    let mut cache = ColourMap::default();
    let mut colours = palette("config/units.ron");
    colours.extend(palette("config/palette_colour_blind.ron"));
    colours
        .into_iter()
        .map(|c| graded(look, &mut cache, team_shown(light, c)))
        .collect()
}

/// The smallest dE of a player's stripe and of a unit's body on every ground at both ends of its slow noise, `name end`, in one
/// light: the grass family's fields, and the light and dark of ore, road and rock (`vary_amount`).
fn end_margins(light: &Lighting, look: &GradeParams) -> Vec<(String, f64, f64)> {
    use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatManifest};
    let text = std::fs::read_to_string(assets().join(SPLAT_MANIFEST_PATH)).unwrap();
    let mut grounds: Vec<(String, Vec<[f64; 3]>)> = Vec::new();
    for layer in SplatManifest::from_ron(&text).unwrap().layers {
        let far = layer.far_mean.map(|c| srgb_to_lin(f64::from(c) / 255.0));
        for (end, field) in field_ends(&layer.name) {
            if layer.name != "mud" && (end != "cool" || layer.name == "grass_green") {
                let c = std::array::from_fn(|k| far[k] * field[k]);
                grounds.push((format!("{} {end}", layer.name), vec![c]));
            }
        }
    }
    let looks = TerrainLooks::embedded();
    for (name, texels) in terrain_texels() {
        let vary = match name.as_str() {
            "road_tile" => looks.road().unwrap().ground.vary_amount,
            "rock_tile" => looks.rock().unwrap().ground.vary_amount,
            n if n.starts_with("ore") && n.ends_with("_tile") => {
                looks.resource().unwrap().ground.vary_amount
            }
            _ => continue,
        };
        for (end, f) in [("plain", 0.0), ("dark", -1.0), ("light", 1.0)] {
            let k = 1.0 + f * f64::from(vary);
            let px = texels.iter().step_by(4).map(|c| c.map(|v| v * k));
            grounds.push((format!("{name} {end}"), px.collect()));
        }
    }
    let mut cache = ColourMap::default();
    let stripes = player_stripes(light, look);
    let bodies = graded_bodies(light, look, Veil::CLEAR);
    grounds
        .into_iter()
        .map(|(name, px)| {
            // The mean of the graded texels, as in `graded_grounds`.
            let seen: Vec<[f64; 3]> = px
                .iter()
                .map(|c| graded(look, &mut cache, shown(light, *c, [0.0, 1.0, 0.0])))
                .collect();
            let ground = mean_px(&seen);
            let least = |m: &mut dyn Iterator<Item = [f64; 3]>| {
                m.map(|c| de(c, ground)).fold(f64::MAX, f64::min)
            };
            let stripe = least(&mut stripes.iter().copied());
            let body = least(&mut bodies.iter().map(|b| b.mean));
            (name, stripe, body)
        })
        .collect()
}

/// Print only (WP11.11j1b): every number of [`layer_margins`]. Run with `--ignored --nocapture`.
#[test]
#[ignore = "report, prints only"]
fn splat_layer_margins_report() {
    for m in layer_margins() {
        println!(
            "{:9} {:13} {:5} {:6.2} ({})",
            m.light, m.layer, m.end, m.de, m.who
        );
    }
}

/// WP11.18c1: the slow fields take no unit under the body limit of 12, in any shipped light: green grass at both ends,
/// every other ground at the warm one (the shader gives only green grass the cool one). Mud has no body limit, with or
/// without the fields (its share of the maps is small, `sf_data` pins it), but the warm end is never nearer than mud is.
/// WP11.18c2: the team stripes too, and the same for the light and dark of the four levels of ore, the road and the rock.
#[test]
fn the_ends_of_the_fields_keep_the_body_limit() {
    let margins = layer_margins();
    let mut worst = (f64::MAX, String::new());
    for m in &margins {
        let what = format!("{} {} {}: {:.2} ({})", m.light, m.layer, m.end, m.de, m.who);
        if m.layer == "mud" {
            let plain = margins
                .iter()
                .find(|p| (&p.light, &p.layer, p.end) == (&m.light, &m.layer, "plain"))
                .unwrap();
            assert!(m.end == "cool" || m.de >= plain.de, "{what}");
            continue;
        }
        if m.end == "warm" || (m.end == "cool" && m.layer == "grass_green") {
            assert!(m.de >= MIN_MEAN_DE, "{what}");
            if m.de < worst.0 {
                worst = (m.de, what);
            }
        }
    }
    println!("worst: {}", worst.1);
    // The stripes of the players there, and on the grounds with a light and dark of their own the bodies as well (those on the
    // layers are above). The light end of the ore was never measured before WP11.18c2 and is unchanged by it: under `dusk` the vermilion
    // stripe is up to 1.7 under the limit there. The noise comes near its end in few places. Never worse than this.
    const LIGHT_ORE_AT_DUSK: f64 = 28.3;
    let mut wrong = Vec::new();
    for (light, lighting, grade) in shipped_pairs() {
        for (ground, stripe, body) in end_margins(&lighting, &grade) {
            println!("{light:9} {ground:20} stripe {stripe:5.1} body {body:5.1}");
            let light_ore =
                light == "dusk" && ground.starts_with("ore") && ground.ends_with("light");
            let least = if light_ore {
                LIGHT_ORE_AT_DUSK
            } else {
                MIN_STRIPE_DE
            };
            if stripe < least || (ground.contains("_tile") && body < MIN_MEAN_DE) {
                wrong.push(format!("{light} {ground}: {stripe:.2}, {body:.2}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// WP11.20c: what a crater shows of the earth it is dug in, linear and lit: every fourth texel of a shipped picture inside
/// `reach` radii of its rim, with the tones, the normal and the lost sky light of `decal.wgsl` (its rim shadow is left
/// out: that is the shade the pinned test above is about).
fn crater_texels(light: &Lighting, earth: [f64; 3], open: bool, reach: f64) -> Vec<[f64; 3]> {
    use sf_render::decal::{DecalAtlas, ReliefParams};
    let look = sf_data::decal_look::DecalLook::embedded();
    let atlas = DecalAtlas::load(&look, &assets()).0;
    let r = atlas.craters.expect("the shipped relief");
    let p = ReliefParams::new(&r);
    // Open ground is greyer under a red sun, as in the shader.
    let grey = if open {
        let warm = ((0.75 - f64::from(light.color.z / light.color.x)) / 0.75).clamp(0.0, 1.0);
        warm * f64::from(p.edge[1])
    } else {
        0.0
    };
    let luma = 0.2126 * earth[0] + 0.7152 * earth[1] + 0.0722 * earth[2];
    let earth = earth.map(|c| c + (luma - c) * grey);
    let [x0, y0, w, h] = r.entries[2].1;
    let smooth = |v: f64| {
        let v = v.clamp(0.0, 1.0);
        v * v * (3.0 - 2.0 * v)
    };
    let mut out = Vec::new();
    for y in (0..h).step_by(2) {
        for x in (0..w).step_by(2) {
            let i = 4 * ((y0 + y) * r.width + x0 + x) as usize;
            let t = [0, 1, 2, 3].map(|k| f64::from(r.rgba[i + k]));
            let off = |v: u32, n: u32| (f64::from(v) + 0.5) / f64::from(n) * 2.0 - 1.0;
            let far = off(x, w).hypot(off(y, h)) * f64::from(r.spread);
            if far > reach || t[3] < 128.0 {
                continue;
            }
            let z = (t[2] / 255.0 - f64::from(p.shape[0])) * f64::from(p.shape[1]);
            let deep = smooth(-z / f64::from(p.shade[2]));
            let high = (z / f64::from(p.shade[3])).clamp(0.0, 1.0);
            let tone = (1.0 + (f64::from(p.tone[0]) - 1.0) * deep)
                * (1.0 + (f64::from(p.tone[1]) - 1.0) * high);
            let (nx, nz) = ((t[0] - 128.0) / 127.0, (t[1] - 128.0) / 127.0);
            let up = (1.0 - nx * nx - nz * nz).max(0.05).sqrt();
            let sky = 1.0 - f64::from(p.shade[1]) * deep;
            let dim = Lighting {
                ambient: light.ambient * sky as f32,
                ambient_ground: light.ambient_ground * sky as f32,
                ..*light
            };
            out.push(shown(&dim, earth.map(|c| c * tone), [nx, up, nz]));
        }
    }
    out
}

/// WP11.20c: a unit in a crater keeps the three limits: against the mean colour of the whole crater (not of its bowl alone, see
/// `docs/rules/decal_look.md`), in every earth it can be dug in and in
/// every shipped light with its grade. On mud the bodies are under the limit without any crater; there the crater takes
/// next to nothing from them, and the stripes keep theirs. (body mean dE, stripe dE, close share) of the worst are printed.
#[test]
fn no_unit_loses_against_a_crater() {
    let look = sf_data::decal_look::DecalLook::embedded().relief;
    let text =
        std::fs::read_to_string(assets().join(sf_render::terrain_splat::SPLAT_MANIFEST_PATH));
    let splat = sf_render::terrain_splat::SplatManifest::from_ron(&text.unwrap()).unwrap();
    let lin = |c: [u8; 3], k: f32| c.map(|v| srgb_to_lin(f64::from(v) / 255.0) * f64::from(k));
    let mut earths: Vec<(String, [f64; 3])> = [
        ("soil", look.soil),
        ("road", look.road),
        ("rock", look.rock),
        ("ore", look.ore),
    ]
    .map(|(n, c)| (n.to_owned(), lin([c.0, c.1, c.2], 1.0)))
    .to_vec();
    for l in splat.layers.iter().skip(2) {
        earths.push((l.name.clone(), lin(l.far_mean, look.own)));
    }
    let (mut missed, mut checked) = (Vec::new(), 0);
    for (name, light, grade) in shipped_pairs() {
        let bodies = graded_bodies(&light, &grade, Veil::CLEAR);
        let stripes = player_stripes(&light, &grade);
        for (earth, colour) in &earths {
            let mut cache = ColourMap::default();
            let open = !["road", "rock", "ore"].contains(&earth.as_str());
            let px: Vec<[f64; 3]> = crater_texels(&light, *colour, open, 1.6)
                .into_iter()
                .map(|c| graded(&grade, &mut cache, c))
                .collect();
            let ground = mean_px(&px);
            let (mut body, mut close) = (f64::MAX, 0.0f64);
            let mut who = String::new();
            for (b, case) in bodies.iter().zip(body_cases()) {
                let d = de(b.mean, ground);
                if d < body {
                    (body, who) = (d, case.0);
                }
                close = close.max(b.close_share(lab(ground)));
                checked += 1;
            }
            let stripe = stripes
                .iter()
                .map(|s| de(*s, ground))
                .fold(f64::MAX, f64::min);
            let line = format!(
                "{name:9} {earth:12} body {body:5.1} ({who}) stripe {stripe:5.1} close {close:.2} ground {:?}",
                ground.map(|v| (v * 255.0).round() as u8)
            );
            println!("{line}");
            let low = if earth == "mud" {
                // The same mud, not dug.
                let bare = shown(
                    &light,
                    colour.map(|c| c / f64::from(look.own)),
                    [0.0, 1.0, 0.0],
                );
                let bare = graded(&grade, &mut cache, bare);
                let of = |b: &GradedBody| de(b.mean, bare);
                let bare = bodies.iter().map(of).fold(f64::MAX, f64::min);
                assert!(
                    bare < MIN_MEAN_DE,
                    "{name}: mud has room now, hold the limit on it"
                );
                body < bare - 0.3
            } else {
                body < MIN_MEAN_DE || close > MAX_CLOSE_SHARE
            };
            if low || stripe < MIN_STRIPE_DE {
                missed.push(line);
            }
        }
    }
    assert_eq!(checked, 7 * earths.len() * body_cases().len());
    assert!(missed.is_empty(), "{missed:#?}");
}

/// The mean colour of moving water (WP11.19a) as the game camera sees it `from_shore` metres out, graded: the sun is out, so its
/// glitter is in the mean.
fn graded_water(light: &Lighting, look: &GradeParams, pitch: f64, from_shore: f32) -> [f64; 3] {
    let looks = TerrainLooks::embedded();
    water_mean(looks.water().unwrap(), light, look, pitch, from_shore)
}

/// [`graded_water`] of any look of the water.
fn water_mean(
    water: &sf_render::water::WaterLook,
    light: &Lighting,
    look: &GradeParams,
    pitch: f64,
    from_shore: f32,
) -> [f64; 3] {
    let to_eye = Vec3::new(0.0, pitch.sin() as f32, pitch.cos() as f32);
    let mut cache = ColourMap::default();
    let px: Vec<[f64; 3]> = sf_render::water::open_water(water, light, to_eye, from_shore, 4)
        .into_iter()
        .map(|c| {
            graded(
                look,
                &mut cache,
                c.to_array().map(|v| lin_to_srgb(f64::from(v))),
            )
        })
        .collect();
    mean_px(&px)
}

/// Every shipped light, plain and under the mean occlusion, with its grade.
fn lights_with_ao() -> Vec<(String, Lighting, GradeParams)> {
    shipped_pairs()
        .into_iter()
        .flat_map(|(name, light, look)| {
            [
                (format!("{name} plain"), light, look),
                (format!("{name} ao"), dimmed(&light, AO_MEAN_FLOOR), look),
            ]
        })
        .collect()
}

/// WP11.19a: the least distance of moving water from a type of ground. Under the 15 dE of two types of ground, because the mean
/// colour does not carry it alone: water moves, glints and has a dark bank (`docs/rules/water_look.md`).
const WATER_FROM_GROUND_DE: f64 = 10.0;
/// From the deck of a bridge: it is told by its planks, its beams and its place over the water, as for [`DECK_FROM_ROCK_DE`].
const WATER_FROM_DECK_DE: f64 = 6.0;
/// From mud and the wet bank, which lie beside it.
const WATER_FROM_BANK_DE: f64 = 10.0;
/// The shallows, 1.5 m out, from dry grass, cracked earth and pebbles: 7.02, 8.00 and 8.91 at the least. The dark wet bank, 23 from
/// the shallows, lies between them and the water; 12 m out they keep [`WATER_FROM_GROUND_DE`].
const SHALLOWS_FROM_DRY_LAYER_DE: f64 = 7.0;

/// WP11.19a: open water and the shallows by the shore are [`WATER_FROM_GROUND_DE`] from road, rock, ore and every layer of open ground,
/// at the ends of the slow fields it can have, [`WATER_FROM_DECK_DE`] from the deck, [`WATER_FROM_BANK_DE`] from mud and the wet
/// bank, and the shallows [`SHALLOWS_FROM_DRY_LAYER_DE`] from three dry layers, in every shipped light. The painted `grass` is not
/// among them: with moving water the splat is on, and open ground is its layers.
#[test]
fn moving_water_is_no_ground() {
    use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatManifest};
    let looks = TerrainLooks::embedded();
    let bank = looks.edge.bank.unwrap().color.map(f64::from);
    let text = std::fs::read_to_string(assets().join(SPLAT_MANIFEST_PATH)).unwrap();
    let mut flat = vec![("wet bank".to_owned(), bank, WATER_FROM_BANK_DE)];
    for layer in SplatManifest::from_ron(&text).unwrap().layers {
        let far = layer.far_mean.map(|c| srgb_to_lin(f64::from(c) / 255.0));
        let least = if layer.name == "mud" {
            WATER_FROM_BANK_DE
        } else {
            WATER_FROM_GROUND_DE
        };
        for (end, field) in field_ends(&layer.name) {
            // The shader gives only green grass the cool end, and only grass the warm one.
            let drawn = match end {
                "plain" => true,
                "cool" => layer.name == "grass_green",
                _ => layer.name.starts_with("grass"),
            };
            if drawn {
                let c = std::array::from_fn(|k| far[k] * field[k]);
                flat.push((format!("{} {end}", layer.name), c, least));
            }
        }
    }
    assert_eq!(flat.len(), 9, "the bank, five layers and three ends");
    let mut low = Vec::new();
    let mut nearest: BTreeMap<String, f64> = BTreeMap::new();
    for (name, light, look) in lights_with_ao() {
        let mut grounds: Vec<(String, [f64; 3], f64)> =
            graded_grounds(&light, &look, Veil::CLEAR, |n| n.ends_with("_tile"))
                .into_iter()
                .map(|(n, mean)| {
                    let least = if n == "bridge_tile" {
                        WATER_FROM_DECK_DE
                    } else {
                        WATER_FROM_GROUND_DE
                    };
                    (n, mean, least)
                })
                .collect();
        assert_eq!(grounds.len(), 7, "road, rock, deck and four of ore");
        for (n, c, least) in &flat {
            let shown = shown(&light, *c, [0.0, 1.0, 0.0]);
            grounds.push((
                n.clone(),
                graded(&look, &mut ColourMap::default(), shown),
                *least,
            ));
        }
        for (pitch, out) in pitches().into_iter().flat_map(|p| [(p, 1.5), (p, 12.0)]) {
            let water = graded_water(&light, &look, pitch, out);
            for (ground, mean, least) in &grounds {
                let dry = ["grass_dry", "earth_cracked", "stone_pebbles"];
                let least = if out < 2.0 && dry.iter().any(|l| ground.starts_with(l)) {
                    SHALLOWS_FROM_DRY_LAYER_DE
                } else {
                    *least
                };
                let d = de(water, *mean);
                let n = nearest
                    .entry(format!("{ground}, {out} m out"))
                    .or_insert(f64::MAX);
                *n = n.min(d);
                if d < least {
                    low.push(format!("{name}, {out} m out, {ground}: {d:.2}"));
                }
            }
        }
    }
    println!("smallest dE of moving water: {nearest:#.2?}");
    assert!(low.is_empty(), "{low:#?}");
}

/// The models of the units whose movement class has a speed on "water" in `unit_classes.ron` (not Impassable): vessels, hovering
/// and amphibious ones. Read from the data, not from a list of names; what stands on a bridge deck is judged on the deck.
fn water_going_models() -> Vec<String> {
    let classes = std::fs::read_to_string(assets().join("config/unit_classes.ron")).unwrap();
    let mut going: Vec<String> = Vec::new();
    for rec in classes.split("(kind:").skip(1) {
        let (Some(name), Some(cost)) = (
            rec.split("name: \"").nth(1),
            rec.split("(\"water\",").nth(1),
        ) else {
            continue;
        };
        if cost.trim_start().starts_with("Speed(") {
            going.push(name.split('"').next().unwrap().to_owned());
        }
    }
    let text = std::fs::read_to_string(assets().join("config/unit_defs.ron")).unwrap();
    let mut out: Vec<String> = Vec::new();
    for rec in text.split("kind:").skip(1) {
        let Some(class) = rec
            .split("movement: \"")
            .nth(1)
            .map(|m| m.split('"').next().unwrap())
        else {
            continue;
        };
        if !going.iter().any(|g| g == class) {
            continue;
        }
        for g in rec.split("Glb(\"").skip(1) {
            out.push(g.split('"').next().unwrap().to_owned());
        }
    }
    out
}

/// The four player colours of `units.ron` and those of the colour-blind palette.
const PLAYER_COLOURS: [[u8; 3]; 8] = [
    [214, 40, 40],
    [40, 100, 235],
    [245, 205, 40],
    [200, 60, 210],
    [213, 94, 0],
    [0, 114, 178],
    [240, 228, 66],
    [204, 121, 167],
];

/// Every model that can be on water, at each level of detail and pitch.
fn vessel_cases() -> Vec<(String, usize, f64)> {
    let mut out = Vec::new();
    for file in water_going_models() {
        for level in 0..load(&file).levels.len() {
            out.extend(pitches().map(|pitch| (file.clone(), level, pitch)));
        }
    }
    out
}

/// The neutral ferry on moving water: the one model under the body limit of 12 there in the sun, pinned. A large vessel with a clear
/// outline and a deck of its own, never a target to be picked out of a group; it was 24.3 from the flat water.
const FERRY: &str = "set_v6/neutral_ferry.glb";
const GUNBOAT: &str = "set_v6/veyran_gunboat.glb";
const TRANSPORT: &str = "set_v6/meridian_amphibious_transport.glb";
const FERRY_ON_WATER_DE: f64 = 11.76;

/// WP11.19a: every unit that can be on water keeps the body limit against moving water, and the gunboat its half a unit over it, in
/// every shipped light, plain and under the mean occlusion. The limits are those of the flat water; the stripes keep theirs too. One
/// exception, pinned: [`FERRY_ON_WATER_DE`].
#[test]
fn every_unit_reads_against_moving_water() {
    let cases = vessel_cases();
    for file in [FERRY, GUNBOAT, TRANSPORT] {
        assert!(cases.iter().any(|c| c.0 == file), "{file}: {cases:?}");
    }
    let mut low = Vec::new();
    let mut worst: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    for (name, light, look) in lights_with_ao() {
        let waters: Vec<(f32, f64, [f64; 3])> = pitches()
            .into_iter()
            .flat_map(|p| [(1.5, p), (12.0, p)])
            .map(|(out, p)| (out, p, lab(graded_water(&light, &look, p, out))))
            .collect();
        let bodies = par_map(&cases, |(file, level, pitch)| {
            GradedBody::of(
                &body(&light, load(file), *level, *pitch),
                &look,
                Veil::CLEAR,
            )
        });
        for ((file, level, pitch), body) in cases.iter().zip(&bodies) {
            let mean = lab(body.mean);
            let least = match file.as_str() {
                FERRY => FERRY_ON_WATER_DE - 0.01,
                GUNBOAT => 12.5,
                _ => MIN_MEAN_DE,
            };
            for (out, _, water) in waters.iter().filter(|w| w.1 == *pitch) {
                let d = lab_distance(mean, *water);
                let close = body.close_share(*water);
                let w = worst.entry(file.clone()).or_insert((f64::MAX, 0.0));
                *w = (w.0.min(d), w.1.max(close));
                if d < least || close > MAX_CLOSE_SHARE {
                    low.push(format!(
                        "{name}, {out} m out, {file} L{level}: dE {d:.2}, close {close:.2}"
                    ));
                }
            }
        }
        for c in PLAYER_COLOURS {
            let stripe = lab(graded_step(&look, in_steps(team_shown(&light, c), 255.0)));
            for (out, _, water) in &waters {
                let d = lab_distance(stripe, *water);
                if d < MIN_STRIPE_DE {
                    low.push(format!("{name}, {out} m out, stripe {c:?}: {d:.1}"));
                }
            }
        }
    }
    println!("smallest dE and largest close share on moving water: {worst:#.2?}");
    assert!(low.is_empty(), "{} cases: {low:#?}", low.len());
    let ferry = worst[FERRY].0;
    assert!((ferry - FERRY_ON_WATER_DE).abs() < 0.01, "{ferry:.2}");
}

/// No vessel of a player in shade is nearer to the water than this. The neutral ferry comes to 9.96 under `clear_day`: named here for
/// the reason of [`FERRY_ON_WATER_DE`], and not repainted.
const VESSEL_IN_SHADE_DE: f64 = 10.0;
const FERRY_IN_SHADE_DE: f64 = 9.95;

/// WP11.19a: a vessel in a structure's shadow on moving water in the same shadow, the light of
/// `every_shipped_light_in_a_structures_shadow_misses_the_limits_only_in_the_pinned_cases`, whose "water" is the flat look. Darker
/// light pulls the colours together, so not all of the body limits hold: the cases under them are pinned, with their count and the
/// worst of them, and none is under [`VESSEL_IN_SHADE_DE`] ([`FERRY_IN_SHADE_DE`]).
#[test]
fn a_vessel_in_a_structures_shadow_on_moving_water_misses_the_limits_only_in_the_pinned_cases() {
    // Light, model, how many of its 12 cases (level, pitch, 1.5 m or 12 m out) have a mean under 12, the worst of them, and how many
    // have over half of the body close to the water. On flat water the gunboat has 1 case in all of these lights.
    let pinned: &[(&str, &str, usize, f64, usize)] = &[
        ("neutral", FERRY, 2, 11.60, 0),
        ("day", FERRY, 6, 10.55, 0),
        ("day", GUNBOAT, 6, 10.40, 1),
        ("dusk", FERRY, 6, 10.96, 0),
        ("dusk", GUNBOAT, 1, 11.56, 0),
        ("clear_day", TRANSPORT, 1, 11.81, 0),
        ("clear_day", FERRY, 6, 9.96, 0),
        ("clear_day", GUNBOAT, 5, 10.51, 1),
        ("low_dusk", TRANSPORT, 1, 11.88, 0),
        ("low_dusk", FERRY, 6, 10.83, 0),
        ("low_dusk", GUNBOAT, 1, 11.58, 0),
    ];
    let cases = vessel_cases();
    let looks = LightLook::embedded();
    let mut water_look = TerrainLooks::embedded().water().unwrap().clone();
    let (strength, max) = (water_look.glint.strength, water_look.glint.max);
    let mut found = Vec::new();
    for (name, light, grade) in shipped_pairs() {
        let preset = looks.preset(&name).unwrap();
        let sun = sf_render::sun_shadow::SunShadow::from_params(&preset.shadow, &looks.shadow_map);
        let (on_unit, on_water) = (
            sun.in_full_shadow(&light),
            sun.ground_in_full_shadow(&light),
        );
        // The shader measures the sun on the ripples by the light out of the shade.
        let k = on_water.color.max_element().max(1.0) / light.color.max_element().max(1.0);
        (water_look.glint.strength, water_look.glint.max) = (strength * k, max * k);
        let bodies = par_map(&cases, |(file, level, pitch)| {
            GradedBody::of(
                &body(&on_unit, load(file), *level, *pitch),
                &grade,
                Veil::CLEAR,
            )
        });
        let mut missed: BTreeMap<&str, (usize, f64, usize)> = BTreeMap::new();
        for (out, pitch) in [1.5, 12.0]
            .into_iter()
            .flat_map(|o| pitches().map(|p| (o, p)))
        {
            let water = lab(water_mean(&water_look, &on_water, &grade, pitch, out));
            for ((file, _, _), body) in cases.iter().zip(&bodies).filter(|(c, _)| c.2 == pitch) {
                let d = lab_distance(lab(body.mean), water);
                let close = body.close_share(water) > MAX_CLOSE_SHARE;
                if d < MIN_MEAN_DE || close {
                    let m = missed.entry(file).or_insert((0, f64::MAX, 0));
                    m.0 += usize::from(d < MIN_MEAN_DE);
                    m.1 = m.1.min(d);
                    m.2 += usize::from(close);
                }
            }
        }
        for (file, (n, worst, close)) in missed {
            println!("(\"{name}\", \"{file}\", {n}, {worst:.2}, {close}),");
            found.push((name.clone(), file.to_owned(), n, worst, close));
        }
    }
    for f in &found {
        let least = if f.1 == FERRY {
            FERRY_IN_SHADE_DE
        } else {
            VESSEL_IN_SHADE_DE
        };
        assert!(f.3 >= least, "{f:?}");
    }
    let same = found.len() == pinned.len()
        && found.iter().zip(pinned).all(|(f, p)| {
            (f.0.as_str(), f.1.as_str(), f.2, f.4) == (p.0, p.1, p.2, p.4)
                && (f.3 - p.3).abs() < 0.01
        });
    assert!(
        same,
        "the vessels under a limit in shade changed: {found:#?}"
    );
}

/// WP11.19a: the pale gunboat stays a ship of its own: a body limit from the two other vessels and a stripe's distance from the
/// player colours, its own stripes among them, in every shipped light, plain and under the mean occlusion.
#[test]
fn the_gunboat_keeps_apart_from_the_other_vessels_and_the_player_colours() {
    let mut low = Vec::new();
    let mut least = [f64::MAX; 2];
    for (name, light, look) in lights_with_ao() {
        for (level, pitch) in (0..3).flat_map(|v| pitches().map(|p| (v, p))) {
            let body = |file: &str| {
                let faces = body_with(&light, load(file), level, pitch, true);
                lab(GradedBody::of(&faces, &look, Veil::CLEAR).mean)
            };
            let gunboat = body("set_v6/veyran_gunboat.glb");
            for other in [
                "set_v6/neutral_ferry.glb",
                "set_v6/meridian_amphibious_transport.glb",
            ] {
                let d = lab_distance(gunboat, body(other));
                least[0] = least[0].min(d);
                if d < MIN_MEAN_DE {
                    low.push(format!("{name} L{level} {other}: {d:.1}"));
                }
            }
            for c in PLAYER_COLOURS {
                let stripe = lab(graded_step(&look, in_steps(team_shown(&light, c), 255.0)));
                let d = lab_distance(gunboat, stripe);
                least[1] = least[1].min(d);
                if d < MIN_STRIPE_DE {
                    low.push(format!("{name} L{level} stripe {c:?}: {d:.1}"));
                }
            }
        }
    }
    println!("least dE to a vessel and to a player colour: {least:.1?}");
    assert!(low.is_empty(), "{low:#?}");
}
