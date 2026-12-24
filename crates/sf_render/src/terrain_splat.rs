//! Terrain splat tile loader, exact `_nr` mip builder, rectangular linear mask mips,
//! and CPU mirrors of the shader's Mishkinis height blend (WP11.11j1).
//!
//! # Normal sign convention (CRITICAL)
//! Splat `_nr.png` images (`assets/terrain/splat/README.md`) store world-space XZ slopes:
//! - `R = +X` (texel columns right), encoded as `128 + 127 * n`
//! - `G = +Z` (texel rows downward), encoded as `128 + 127 * n`
//! - `B = roughness` (`0..255` = `0..1`)
//! - `A = metal` (`0`); in the ore ground (WP11.11j4a) the rank of a stone, averaged plainly like metal
//!
//! This is opposite to 11.11h's model detail image (`G` up, `2 * v / 255 - 1`).
//! Never run splat `_nr` through `detail::decode_normal` or `DetailTexture::mip_chain`;
//! use [`decode_nr_normal`] and [`nr_mip_chain`] (which reuses `detail::toksvig_roughness`).

use std::path::{Component, Path};
use std::sync::Arc;

use serde::Deserialize;

use crate::detail::{DetailTexture, toksvig_roughness};
use crate::texture::{BaseTexture, MAX_TEXTURE_SIDE, MipLevel};

/// Default manifest path relative to the asset root.
pub const SPLAT_MANIFEST_PATH: &str = "terrain/splat/splat_manifest.ron";

/// Number of grass-family splat sublayers (must match `sf_data::terrain_weights::Layer`).
pub const SPLAT_LAYERS: usize = 5;

/// Sublayer names in exact j0 `Layer` order.
pub const LAYER_NAMES: [&str; SPLAT_LAYERS] = [
    "grass_green",
    "grass_dry",
    "earth_cracked",
    "mud",
    "stone_pebbles",
];

/// The layer the ore lies on: `earth_cracked`.
const EARTH_LAYER: usize = 2;

/// Minimum sublayer weight before it participates in the height blend (mirrors `terrain.wgsl`).
pub const WEIGHT_EPS: f32 = 0.02;

/// Weight at which the height-blend ramp reaches full height contribution (mirrors `terrain.wgsl`).
pub const RAMP_TOP: f32 = 0.08;

/// One layer entry in `splat_manifest.ron`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestLayer {
    pub name: String,
    pub albedo: String,
    pub nr: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub mean: Option<[u8; 3]>,
    pub far_mean: [u8; 3],
    pub height_mean: u8,
    #[serde(default)]
    #[allow(dead_code)]
    pub check_mix_pct: Option<u32>,
}

/// A ground of `splat_manifest.ron` (the ore of WP11.11j4a, the road and the rock of WP11.18c3): packed like a layer, but A of `nr` is the rank of a stone.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestGround {
    pub name: String,
    pub albedo: String,
    pub nr: String,
    pub mean: [u8; 3],
    pub far_mean: [u8; 3],
    pub height_mean: u8,
    /// Mean colour of the orange stones alone and their share of the tile, percent.
    pub stone_mean: [u8; 3],
    pub stone_pct: u32,
    pub relief_mm: u32,
}

/// The deck of a bridge in `splat_manifest.ron` (WP11.18c4): packed like a layer, but A of `nr` is the middle of the plank across the tile.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestDeck {
    pub name: String,
    pub albedo: String,
    pub nr: String,
    pub mean: [u8; 3],
    pub far_mean: [u8; 3],
    pub height_mean: u8,
}

/// The names of the grounds that lie over the grass family, in the order of their numbers in `terrain.wgsl`: the ore
/// (WP11.11j4a), the road and the rock (WP11.18c3).
pub const GROUND_NAMES: [&str; GROUNDS] = ["ore", "road", "rock"];

/// How many of those grounds there are.
pub const GROUNDS: usize = 3;

/// Parsed `assets/terrain/splat/splat_manifest.ron`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplatManifest {
    pub side: u32,
    pub tile_mm: u32,
    pub layers: Vec<ManifestLayer>,
    /// Without it the ore is drawn from its painted look.
    #[serde(default)]
    pub ore: Option<ManifestGround>,
    /// Without them road and rock are drawn from their painted looks.
    #[serde(default)]
    pub road: Option<ManifestGround>,
    #[serde(default)]
    pub rock: Option<ManifestGround>,
    /// Without it a bridge is drawn from its painted look.
    #[serde(default)]
    pub deck: Option<ManifestDeck>,
}

impl SplatManifest {
    /// The grounds in the order of [`GROUND_NAMES`].
    fn grounds(&self) -> [Option<&ManifestGround>; GROUNDS] {
        [&self.ore, &self.road, &self.rock].map(Option::as_ref)
    }

    /// Parse and validate a manifest RON string.
    pub fn from_ron(text: &str) -> Result<Self, String> {
        let m: Self = ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str(text)
            .map_err(|e| format!("splat manifest: {e}"))?;
        m.validate()?;
        Ok(m)
    }

    fn validate(&self) -> Result<(), String> {
        if self.layers.len() != SPLAT_LAYERS {
            return Err(format!(
                "splat manifest: expected {SPLAT_LAYERS} layers, got {}",
                self.layers.len()
            ));
        }
        for (i, (layer, &want)) in self.layers.iter().zip(LAYER_NAMES.iter()).enumerate() {
            if layer.name != want {
                return Err(format!(
                    "splat manifest: layer {i} must be '{want}', got '{}'",
                    layer.name
                ));
            }
            check_rel_path(&layer.albedo, &format!("layer {i} albedo"))?;
            check_rel_path(&layer.nr, &format!("layer {i} nr"))?;
        }
        for (g, want) in self.grounds().into_iter().zip(GROUND_NAMES) {
            let Some(g) = g else { continue };
            if g.name != want {
                return Err(format!(
                    "splat manifest: the {want} ground must be named '{want}', got '{}'",
                    g.name
                ));
            }
            check_rel_path(&g.albedo, &format!("{want} albedo"))?;
            check_rel_path(&g.nr, &format!("{want} nr"))?;
        }
        if let Some(d) = &self.deck {
            if d.name != "deck" {
                return Err(format!(
                    "splat manifest: the deck must be named 'deck', got '{}'",
                    d.name
                ));
            }
            check_rel_path(&d.albedo, "deck albedo")?;
            check_rel_path(&d.nr, "deck nr")?;
        }
        if !self.side.is_power_of_two() || !(2..=MAX_TEXTURE_SIDE).contains(&self.side) {
            return Err(format!(
                "splat manifest: side must be a power of two in 2..={MAX_TEXTURE_SIDE}, got {}",
                self.side
            ));
        }
        if self.tile_mm == 0 {
            return Err("splat manifest: tile_mm must be > 0".into());
        }
        Ok(())
    }
}

fn check_rel_path(path: &str, label: &str) -> Result<(), String> {
    if path.is_empty()
        || !Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(format!(
            "splat manifest: {label} path '{path}' must be relative with normal components only"
        ));
    }
    Ok(())
}

/// One loaded splat sublayer: sRGB albedo (height in A) and linear `_nr` (world XZ normal, roughness, metal).
#[derive(Clone, Debug)]
pub struct SplatLayer {
    pub name: String,
    pub albedo: Arc<BaseTexture>,
    pub nr: Arc<DetailTexture>,
    pub far_mean_srgb: [u8; 3],
    pub height_mean: u8,
}

/// The five validated splat layers ready for GPU upload.
#[derive(Clone, Debug)]
pub struct SplatSet {
    pub side: u32,
    pub tile_m: f32,
    pub layers: [SplatLayer; SPLAT_LAYERS],
    /// Per-layer linear `far_mean` in `.xyz` and `height_mean / 255.0` in `.w`.
    pub far_mean_linear: [[f32; 4]; SPLAT_LAYERS],
    /// The ore ground (WP11.11j4a), layer [`SPLAT_LAYERS`] of the arrays; `nr` holds the rank in A.
    pub ore: Option<SplatLayer>,
    /// The packed earth of a road and the slabs of rock (WP11.18c3), the layers after it.
    pub road: Option<SplatLayer>,
    pub rock: Option<SplatLayer>,
    /// The planks of a bridge (WP11.18c4), the last layer.
    pub deck: Option<SplatLayer>,
}

impl SplatSet {
    /// Load `manifest_rel` (relative to `asset_root`) and all 10 PNGs beside it.
    pub fn load(asset_root: &Path, manifest_rel: &str) -> Result<Self, String> {
        check_rel_path(manifest_rel, "manifest")?;
        let manifest_path = asset_root.join(manifest_rel);
        let dir = manifest_path.parent().unwrap_or(asset_root);
        let text =
            std::fs::read_to_string(&manifest_path).map_err(|e| format!("{manifest_rel}: {e}"))?;
        let manifest = SplatManifest::from_ron(&text)?;
        Self::from_parts(&manifest, |file| {
            std::fs::read(dir.join(file)).map_err(|e| format!("{file}: {e}"))
        })
    }

    /// Build a splat set from a parsed manifest and a byte reader (for tests).
    pub fn from_parts(
        manifest: &SplatManifest,
        read: impl Fn(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Self, String> {
        manifest.validate()?;
        let side = manifest.side;
        let mut layers_vec = Vec::with_capacity(SPLAT_LAYERS);
        let mut far_mean_linear = [[0.0f32; 4]; SPLAT_LAYERS];

        let images = |albedo_file: &str, nr_file: &str| {
            let albedo_bytes = read(albedo_file)?;
            let albedo = BaseTexture::decode(&albedo_bytes, Some("image/png"))
                .map_err(|e| format!("{albedo_file}: {e}"))?;
            if albedo.width() != side || albedo.height() != side {
                return Err(format!(
                    "{albedo_file}: expected {side}x{side}, got {}x{}",
                    albedo.width(),
                    albedo.height()
                ));
            }
            let nr_bytes = read(nr_file)?;
            let nr = DetailTexture::decode(&nr_bytes, Some("image/png"))
                .map_err(|e| format!("{nr_file}: {e}"))?;
            if nr.width() != side || nr.height() != side {
                return Err(format!(
                    "{nr_file}: expected {side}x{side}, got {}x{}",
                    nr.width(),
                    nr.height()
                ));
            }
            Ok((Arc::new(albedo), Arc::new(nr)))
        };
        for (i, spec) in manifest.layers.iter().enumerate() {
            let (albedo, nr) = images(&spec.albedo, &spec.nr)?;
            far_mean_linear[i] = [
                srgb_to_linear(spec.far_mean[0]),
                srgb_to_linear(spec.far_mean[1]),
                srgb_to_linear(spec.far_mean[2]),
                f32::from(spec.height_mean) / 255.0,
            ];
            layers_vec.push(SplatLayer {
                name: spec.name.clone(),
                albedo,
                nr,
                far_mean_srgb: spec.far_mean,
                height_mean: spec.height_mean,
            });
        }

        let mut grounds = Vec::with_capacity(GROUNDS);
        for g in manifest.grounds() {
            grounds.push(match g {
                Some(g) => {
                    let (albedo, nr) = images(&g.albedo, &g.nr)?;
                    Some(SplatLayer {
                        name: g.name.clone(),
                        albedo,
                        nr,
                        far_mean_srgb: g.far_mean,
                        height_mean: g.height_mean,
                    })
                }
                None => None,
            });
        }
        let deck = match &manifest.deck {
            Some(d) => {
                let (albedo, nr) = images(&d.albedo, &d.nr)?;
                Some(SplatLayer {
                    name: d.name.clone(),
                    albedo,
                    nr,
                    far_mean_srgb: d.far_mean,
                    height_mean: d.height_mean,
                })
            }
            None => None,
        };
        let [ore, road, rock]: [Option<SplatLayer>; GROUNDS] = grounds
            .try_into()
            .map_err(|_| "splat set: wrong ground count".to_owned())?;
        let layers: [SplatLayer; SPLAT_LAYERS] = layers_vec
            .try_into()
            .map_err(|_| "splat set: wrong layer count".to_owned())?;
        Ok(Self {
            side,
            tile_m: manifest.tile_mm as f32 / 1000.0,
            layers,
            far_mean_linear,
            ore,
            road,
            rock,
            deck,
        })
    }

    /// Build a splat set directly from in-memory textures (for GPU unit tests).
    pub fn from_textures(
        side: u32,
        tile_m: f32,
        layers: [SplatLayer; SPLAT_LAYERS],
        far_mean_linear: [[f32; 4]; SPLAT_LAYERS],
    ) -> Result<Self, String> {
        if !side.is_power_of_two() || !(2..=MAX_TEXTURE_SIDE).contains(&side) {
            return Err(format!("splat set: invalid side {side}"));
        }
        if !(tile_m.is_finite() && tile_m > 0.0) {
            return Err(format!("splat set: invalid tile_m {tile_m}"));
        }
        for l in &layers {
            if l.albedo.width() != side
                || l.albedo.height() != side
                || l.nr.width() != side
                || l.nr.height() != side
            {
                return Err(format!("splat set: layer '{}' size mismatch", l.name));
            }
        }
        Ok(Self {
            side,
            tile_m,
            layers,
            far_mean_linear,
            ore: None,
            road: None,
            rock: None,
            deck: None,
        })
    }

    /// The grounds in the order of [`GROUND_NAMES`].
    pub fn grounds(&self) -> [Option<&SplatLayer>; GROUNDS] {
        [&self.ore, &self.road, &self.rock].map(Option::as_ref)
    }

    /// The layers of the texture arrays in order: the grass family, then the grounds there are, then the deck.
    pub fn array_layers(&self) -> impl Iterator<Item = &SplatLayer> {
        self.layers
            .iter()
            .chain(self.grounds().into_iter().flatten())
            .chain(&self.deck)
    }

    /// The layer of the texture arrays that holds the deck.
    pub fn deck_layer(&self) -> Option<usize> {
        self.deck.as_ref()?;
        Some(SPLAT_LAYERS + self.grounds().iter().flatten().count())
    }

    /// What the deck of a bridge shows close by between its side beams, in linear light and before any light: the tile with
    /// one lane laid over its width, the wheel bands at their full strength with half of the most dirt in them, the mean of its
    /// noise (`lay_deck` of `terrain.wgsl`, away from the damp of its sides and from its ends; the tone of the planks has the
    /// mean 1). The planks lie across the bridge, so a lane runs down the rows.
    pub fn deck_texels(
        &self,
        deck: &crate::terrain_look::DeckLook,
        lanes: &crate::terrain_look::Lanes,
    ) -> Option<Vec<[f32; 3]>> {
        let tile = self.deck.as_ref()?;
        let side = self.side as usize;
        let texels = tile.albedo.rgba().chunks_exact(4).enumerate();
        Some(
            texels
                .map(|(i, t)| {
                    let lane = (((i % side) as f32 + 0.5) / side as f32 - 0.5).abs() * lanes.lane_m;
                    let off = (lane - lanes.gauge_m / 2.0).abs() - lanes.band_m / 2.0;
                    let rim = (off / lanes.rim_m).clamp(0.0, 1.0);
                    let band = 1.0 - rim * rim * (3.0 - 2.0 * rim);
                    std::array::from_fn(|k| {
                        let dirt = 1.0 + (lanes.mud_tint[k] - 1.0) * 0.5 * deck.dirt * band;
                        let worn = 1.0 + (deck.worn_tint[k] - 1.0) * band;
                        srgb_to_linear(t[k]) * deck.lift * worn * dirt
                    })
                })
                .collect(),
        )
    }

    /// The layer of the texture arrays that holds the ground `g`.
    pub fn ground_layer(&self, g: usize) -> Option<usize> {
        let grounds = self.grounds();
        grounds[g]?;
        Some(SPLAT_LAYERS + grounds[..g].iter().flatten().count())
    }

    /// What the middle of a road shows close by: [`SplatSet::ground_texels`] with one lane laid over the width of the
    /// tile, its wheel bands and damp middle at their full strength (`wear_lanes` of `terrain.wgsl` without noises, on a
    /// dry stretch clear of the mud of its sides).
    pub fn road_texels(&self, road: &crate::terrain_look::RoadGround) -> Option<Vec<[f32; 3]>> {
        let mut px = self.ground_texels(1, &road.ground, 1.15)?;
        let l = &road.lanes;
        let smooth = |x: f32| {
            let t = x.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let side = self.side as usize;
        for (i, c) in px.iter_mut().enumerate() {
            let lane = (((i % side) as f32 + 0.5) / side as f32 - 0.5).abs() * l.lane_m;
            let off = (lane - l.gauge_m / 2.0).abs() - l.band_m / 2.0;
            let band = 1.0 - smooth(off / l.rim_m);
            let half = l.damp_m / 2.0;
            let damp = 1.0 - smooth((lane - 0.3 * half) / (0.7 * half));
            for (k, v) in c.iter_mut().enumerate() {
                *v *= l.lift
                    * (1.0 + (l.worn_tint[k] - 1.0) * band)
                    * (1.0 + (l.damp_tint[k] - 1.0) * damp);
            }
        }
        Some(px)
    }

    /// What rock shows close by away from its seams: [`SplatSet::ground_texels`], as much lighter as the seams make up for.
    pub fn rock_texels(&self, rock: &crate::terrain_look::RockGround) -> Option<Vec<[f32; 3]>> {
        let mut px = self.ground_texels(2, &rock.ground, 1.15)?;
        px.iter_mut().flatten().for_each(|v| *v *= rock.seams.lift);
        Some(px)
    }

    /// What the middle of a cell of the ground `g` ([`GROUND_NAMES`]) shows close by, texel for texel in linear light
    /// and before any light: the stones of its tile under `fill` on the dusty earth (the CPU copy of that part of
    /// `terrain.wgsl` without its repeat break). `None` without that tile.
    pub fn ground_texels(
        &self,
        g: usize,
        ground: &crate::terrain_look::GroundLay,
        fill: f32,
    ) -> Option<Vec<[f32; 3]>> {
        let tile = self.grounds()[g]?;
        let earth = &self.layers[EARTH_LAYER];
        let smooth = |a: f32, b: f32, x: f32| {
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let g = ground;
        let lies = smooth(0.0, 0.06, fill);
        let texels = tile.albedo.rgba().chunks_exact(4);
        Some(
            texels
                .zip(tile.nr.rgba().chunks_exact(4))
                .zip(earth.albedo.rgba().chunks_exact(4))
                .map(|((o, nr), e)| {
                    let [rank, height] = [nr[3], o[3]].map(|v| f32::from(v) / 255.0);
                    let cover = lies
                        * smooth(
                            -g.soft_near,
                            g.soft_near,
                            fill - rank + g.height_pull * (height - 0.45),
                        )
                        .max(smooth(1.0, 1.1, fill));
                    std::array::from_fn(|k| {
                        let dusty = 1.0 + (g.dust_tint[k] - 1.0) * g.dust_amount;
                        let e = srgb_to_linear(e[k]) * dusty;
                        e + (srgb_to_linear(o[k]) - e) * cover
                    })
                })
                .collect(),
        )
    }

    /// Number of mip levels in each texture array.
    pub fn mip_count(&self) -> u32 {
        self.side.ilog2() + 1
    }

    /// Total GPU bytes of the albedo and `_nr` texture arrays (all layers, all mips).
    pub fn gpu_bytes(&self) -> u64 {
        let mut s = u64::from(self.side);
        let mut per_layer = 0u64;
        loop {
            per_layer += s * s * 4;
            if s == 1 {
                break;
            }
            s /= 2;
        }
        per_layer * (self.array_layers().count() as u64) * 2
    }
}

/// Convert an sRGB byte (`0..=255`) to linear light (`0.0..=1.0`).
pub fn srgb_to_linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Decode one splat `_nr` normal component using the exact `128 + 127 * n` encoding
/// (`1 -> -1.0`, `128 -> 0.0`, `255 -> +1.0`, no `+1/255` bias).
pub fn decode_nr_component(v: u8) -> f32 {
    (f32::from(v) - 128.0) / 127.0
}

/// Decode a splat `_nr` texel `(r, g)` into `(nx, nz, ny)` where `R = +X`, `G = +Z`
/// (texel rows downward) and `ny = sqrt(1 - nx^2 - nz^2)` points up.
pub fn decode_nr_normal(r: u8, g: u8) -> [f32; 3] {
    let mut nx = decode_nr_component(r);
    let mut nz = decode_nr_component(g);
    let len2 = nx * nx + nz * nz;
    if len2 > 1.0 {
        let s = len2.sqrt().recip();
        nx *= s;
        nz *= s;
    }
    let ny = (1.0 - nx * nx - nz * nz).max(0.0).sqrt();
    [nx, nz, ny]
}

/// Encode a splat `_nr` normal component in `-1..=1` as `128 + 127 * n`.
pub fn encode_nr_component(n: f32) -> u8 {
    (128.0 + 127.0 * n.clamp(-1.0, 1.0))
        .round()
        .clamp(0.0, 255.0) as u8
}

/// Build the full linear mip chain for a splat `_nr` texture using exact `(v - 128) / 127`
/// decoding, 3D normal averaging + renormalisation, `128 + 127 * n` encoding, and
/// [`toksvig_roughness`] into B (metal in A averaged linearly).
pub fn nr_mip_chain(tex: &DetailTexture) -> Vec<MipLevel> {
    let mut levels = vec![MipLevel {
        width: tex.width(),
        height: tex.height(),
        rgba: tex.rgba().to_vec(),
    }];
    while let Some(last) = levels.last()
        && (last.width > 1 || last.height > 1)
    {
        levels.push(downsample_nr(last));
    }
    levels
}

fn downsample_nr(src: &MipLevel) -> MipLevel {
    let (w, h) = ((src.width / 2).max(1), (src.height / 2).max(1));
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            let xs: &[u32] = if src.width > 1 {
                &[2 * x, 2 * x + 1]
            } else {
                &[0]
            };
            let ys: &[u32] = if src.height > 1 {
                &[2 * y, 2 * y + 1]
            } else {
                &[0]
            };
            let (mut sum_n, mut rough, mut metal, mut count) =
                ([0.0f32; 3], 0.0f32, 0.0f32, 0.0f32);
            for &sy in ys {
                for &sx in xs {
                    let at = ((sy * src.width + sx) * 4) as usize;
                    let v = decode_nr_normal(src.rgba[at], src.rgba[at + 1]);
                    sum_n[0] += v[0];
                    sum_n[1] += v[1];
                    sum_n[2] += v[2];
                    rough += f32::from(src.rgba[at + 2]) / 255.0;
                    metal += f32::from(src.rgba[at + 3]) / 255.0;
                    count += 1.0;
                }
            }
            let mean = [sum_n[0] / count, sum_n[1] / count, sum_n[2] / count];
            let length = (mean[0] * mean[0] + mean[1] * mean[1] + mean[2] * mean[2]).sqrt();
            let (nx, nz) = if length > 1e-6 {
                (mean[0] / length, mean[1] / length)
            } else {
                (0.0, 0.0)
            };
            let roughness = toksvig_roughness(rough / count, length);
            rgba.push(encode_nr_component(nx));
            rgba.push(encode_nr_component(nz));
            rgba.push((roughness.clamp(0.0, 1.0) * 255.0).round() as u8);
            rgba.push((metal / count * 255.0).round() as u8);
        }
    }
    MipLevel {
        width: w,
        height: h,
        rgba,
    }
}

/// Full rectangular linear box-filtered mip chain for an RGBA8 weight mask.
///
/// Uses floor division (`sum / count`) so `R + G + B + A <= 255` is strictly preserved
/// at every mip level without rounding overflow. On odd dimensions, each mip takes
/// `floor(dim / 2)` output texels sampled from disjoint `2x2` blocks (the trailing odd
/// row/column is dropped rather than filtered).
pub fn rgba8_linear_mips(width: u32, height: u32, rgba: &[u8]) -> Vec<MipLevel> {
    assert_eq!(
        rgba.len(),
        (width as usize) * (height as usize) * 4,
        "rgba8_linear_mips: byte length mismatch"
    );
    let mut levels = vec![MipLevel {
        width,
        height,
        rgba: rgba.to_vec(),
    }];
    while let Some(src) = levels.last()
        && (src.width > 1 || src.height > 1)
    {
        let (w, h) = ((src.width / 2).max(1), (src.height / 2).max(1));
        let mut next = Vec::with_capacity((w as usize) * (h as usize) * 4);
        for y in 0..h {
            for x in 0..w {
                let xs: &[u32] = if src.width > 1 {
                    &[2 * x, 2 * x + 1]
                } else {
                    &[0]
                };
                let ys: &[u32] = if src.height > 1 {
                    &[2 * y, 2 * y + 1]
                } else {
                    &[0]
                };
                let mut sums = [0u32; 4];
                let mut count = 0u32;
                for &sy in ys {
                    for &sx in xs {
                        let at = ((sy * src.width + sx) * 4) as usize;
                        for (ch, sum) in sums.iter_mut().enumerate() {
                            *sum += u32::from(src.rgba[at + ch]);
                        }
                        count += 1;
                    }
                }
                for s in sums {
                    next.push((s / count) as u8);
                }
            }
        }
        levels.push(MipLevel {
            width: w,
            height: h,
            rgba: next,
        });
    }
    levels
}

/// CPU mirror of the Mishkinis height-based blend in `assets/shaders/terrain.wgsl`.
pub fn height_blend(
    weights: [f32; SPLAT_LAYERS],
    heights: [f32; SPLAT_LAYERS],
    sharpness: f32,
) -> [f32; SPLAT_LAYERS] {
    let mut scores = [0.0f32; SPLAT_LAYERS];
    let mut max_score = f32::NEG_INFINITY;
    let mut any = false;
    for i in 0..SPLAT_LAYERS {
        if weights[i] >= WEIGHT_EPS {
            let hr = ((weights[i] - WEIGHT_EPS) / (RAMP_TOP - WEIGHT_EPS)).clamp(0.0, 1.0);
            let s = heights[i] * hr + weights[i];
            scores[i] = s;
            if s > max_score {
                max_score = s;
            }
            any = true;
        }
    }
    if !any {
        return [0.0; SPLAT_LAYERS];
    }
    let ma = max_score - sharpness;
    let mut out = [0.0f32; SPLAT_LAYERS];
    let mut sum = 0.0f32;
    for i in 0..SPLAT_LAYERS {
        if weights[i] >= WEIGHT_EPS {
            let b = (scores[i] - ma).max(0.0);
            out[i] = b;
            sum += b;
        }
    }
    if sum > 0.0 {
        for v in &mut out {
            *v /= sum;
        }
    }
    out
}

#[cfg(test)]
mod tests;
