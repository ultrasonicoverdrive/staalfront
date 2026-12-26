//! The painter of the map props (WP11.12o round 2): the colour of every texel of a prop model, a pure function of where
//! the point is on the model (millimetres), the normal and material of its triangle, the direction of its longest edge
//! (the grain of a board, the groove of a trunk) and the ambient occlusion measured there. It reuses the charts, the
//! packing, the rasteriser, the BVH and the GLB writer of the vehicle painter (`crate::paint`); the layers are its own:
//! bark grooves, leaf and needle noise, stone tone and cracks and moss, wood grain, hessian weave and folds, earth,
//! grass, plaster, roof tiles, brick, rust. Every number is in `assets/design/props_paint_v6.ron` ([`PaintCfg`]).
//! Integer arithmetic only (the noise of `crate::paint::noise`), so the bytes are the same on every platform.

use serde::Deserialize;

use crate::kit::{Material, Model, P};
use crate::paint::bvh::Bvh;
use crate::paint::charts::{Atlas, FlatLevel, FlatTri, rasterise};
use crate::paint::layers::{TriInfo, tri_infos};
use crate::paint::noise::{eased, fbm, ramp};
use crate::paint::{self, out};

use crate::v6::kit::arch_config::ArchConfig;
use crate::v6::kit::arch_paint::{self, ArchKind};

use crate::v6::structures::rubble_paint::{self, Rubble};

use super::cards::{FULL_VARIANTS, VARIANTS, card_of, corner_uv};
use super::leafpaint::{CardKind, Cards, full_picture, picture};

pub const PAINT_RON: &str = include_str!("../../../../../assets/design/props_paint_v6.ron");

type Rgb = [u8; 3];

/// The size of the image: the first row whose stem matches (a trailing `*` matches the start), else `side`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sides {
    pub side: u32,
    pub rows: Vec<(String, u32)>,
    pub gutter: u32,
    pub hidden_patch: u32,
    pub dilate_steps: u32,
    pub hidden_colour: Rgb,
}

/// Ambient occlusion: nine rays (the normal and a ring of eight at 45 degrees), `reach_mm` long, starting `offset_mm`
/// above the surface; `strength` per mille is how dark a fully covered point gets.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ao {
    pub reach_mm: i32,
    pub offset_mm: i32,
    pub strength: i32,
}

/// Which surface a material name is (`kinds`) and what each surface looks like.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bark {
    pub groove_cell: i32,
    pub groove_len: i32,
    pub groove_width: i32,
    pub groove_depth: i32,
    pub tone_cell: i32,
    pub tone_depth: i32,
    pub lichen_cell: i32,
    pub lichen_from: i32,
    pub lichen_colour: Rgb,
    pub lichen_depth: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Foliage {
    /// The colour of the whole clump: the three leaf (or needle) slots of a clump are one surface, so a clump is not a
    /// patchwork of triangles; the variety comes from the noise below.
    pub base: Rgb,
    pub cell: i32,
    pub cell2: i32,
    pub light: Rgb,
    pub light_depth: i32,
    pub dark_depth: i32,
    pub speck_from: i32,
    pub speck_depth: i32,
    pub down_dark: i32,
    pub up_light: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stone {
    pub tone_cell: i32,
    pub tone_depth: i32,
    pub crack_cell: i32,
    pub crack_width: i32,
    pub crack_depth: i32,
    pub grain_cell: i32,
    pub grain_depth: i32,
    pub moss_cell: i32,
    pub moss_from: i32,
    pub moss_colour: Rgb,
    pub moss_depth: i32,
    pub low_mm: i32,
    pub low_depth: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wood {
    pub grain_long: i32,
    pub grain_short: i32,
    pub grain_width: i32,
    pub grain_depth: i32,
    pub tone_cell: i32,
    pub tone_depth: i32,
    pub grey: Rgb,
    pub grey_depth: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sandbag {
    pub weave_mm: i32,
    pub weave_depth: i32,
    pub fold_cell: i32,
    pub fold_width: i32,
    pub fold_depth: i32,
    pub tone_cell: i32,
    pub tone_depth: i32,
    pub dirt_mm: i32,
    pub dirt_colour: Rgb,
    pub dirt_depth: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Earth {
    pub cell: i32,
    pub depth: i32,
    pub pebble_cell: i32,
    pub pebble_from: i32,
    pub pebble_colour: Rgb,
    pub pebble_depth: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grass {
    pub cell: i32,
    pub depth: i32,
    pub light: Rgb,
    pub light_depth: i32,
    pub patch_cell: i32,
    pub patch_from: i32,
    pub earth: Rgb,
    pub patch_depth: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plaster {
    pub stain_cell: i32,
    pub stain_depth: i32,
    pub streak_cell: i32,
    pub streak_len: i32,
    pub streak_depth: i32,
    pub dirt_mm: i32,
    pub dirt_depth: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tiles {
    pub row_mm: i32,
    pub col_mm: i32,
    pub joint_mm: i32,
    pub joint_depth: i32,
    pub mortar: Rgb,
    pub tone_depth: i32,
    pub stain_cell: i32,
    pub stain_depth: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metal {
    pub cell: i32,
    pub depth: i32,
    pub streak_cell: i32,
    pub streak_len: i32,
    pub streak_depth: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plain {
    pub cell: i32,
    pub depth: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Surfaces {
    pub bark: Bark,
    pub leaf: Foliage,
    pub needle: Foliage,
    pub stone: Stone,
    pub moss: Foliage,
    pub wood: Wood,
    pub sandbag: Sandbag,
    pub earth: Earth,
    pub grass: Grass,
    pub plaster: Plaster,
    pub roof: Tiles,
    pub brick: Tiles,
    pub metal: Metal,
    pub plain: Plain,
    /// The mound of a ruin (WP11.14l-1).
    pub rubble: Rubble,
    /// The bed of a cold ruin (WP11.14l-5): the same pieces, burnt and under ash.
    pub ash: Rubble,
    pub rubble_veyran: Rubble,
    pub ash_veyran: Rubble,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaintCfg {
    pub seed: u32,
    /// Lathed triangles (foliage clumps) whose normals are within this cosine (per mille) are smoothed together.
    pub crease_cos_permille: i32,
    pub sides: Sides,
    pub ao: Ao,
    /// Material name -> surface: `bark leaf needle stone moss wood sandbag earth grass plaster roof brick metal plain`.
    pub kinds: Vec<(String, String)>,
    pub surfaces: Surfaces,
    /// The leaf cards (round 3): their pictures, cutoff, shade and sway ([`super::leafpaint`]).
    pub cards: Cards,
    /// Worn team paint (WP11.12l-6): when set, a `team` texel is no longer a full mask over flat grey but a partial
    /// one over a dirty, streaked undercoat, faded in clouds, chipped and soft at the panel's edge. Never in the props
    /// file (props keep the full mask, byte for byte); the structures set it from `structures_v6.ron` `team.paint`.
    #[serde(default)]
    pub team_paint: Option<TeamPaint>,
}

/// Worn team paint (WP11.12l-6), all per mille or millimetres. The shader blends `mask = 1 - alpha` of the player
/// colour (times the texel's brightness) over the texel, so a partial mask leaves the team colour desaturated toward
/// the surface and carrying its dirt and shading.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TeamPaint {
    /// The mask on a clean, unfaded spot away from the edge.
    pub strength: i32,
    /// The undercoat the paint lies on (sRGB), mixed into the material's grey by `carrier_mix`.
    pub carrier: Rgb,
    pub carrier_mix: i32,
    /// Dirt cloud: cell and depth (darkens the texel, so the team colour too).
    pub dirt_cell_mm: i32,
    pub dirt_depth: i32,
    /// Rain streaks: cell across, length down, how dark.
    pub streak_cell_mm: i32,
    pub streak_len_mm: i32,
    pub streak_depth: i32,
    /// Faded clouds: cell, noise level where fading starts, how much of the mask goes at most.
    pub fade_cell_mm: i32,
    pub fade_from: i32,
    pub fade_depth: i32,
    /// Chips: cell, noise level above which the paint is gone (mask 0).
    pub chip_cell_mm: i32,
    pub chip_from: i32,
    /// The soft edge: the mask ramps up over `edge_mm` from the panel's outline, the outline jittered by noise of
    /// `edge_jitter_mm` (a chipped, uneven edge).
    pub edge_mm: i32,
    pub edge_jitter_mm: i32,
}

impl TeamPaint {
    /// Range checks.
    ///
    /// # Errors
    /// Text naming the field.
    pub fn check(&self) -> Result<(), String> {
        let pm = |n: &str, v: i32, lo: i32| {
            if (lo..=1000).contains(&v) {
                Ok(())
            } else {
                Err(format!("team.paint.{n} = {v}: must be {lo} to 1000"))
            }
        };
        let mm = |n: &str, v: i32, lo: i32, hi: i32| {
            if (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("team.paint.{n} = {v}: must be {lo} to {hi} mm"))
            }
        };
        // Below 520 an unchipped texel would no longer count as team (alpha 128 and up), above 900 it is flat again.
        if !(520..=900).contains(&self.strength) {
            return Err(format!(
                "team.paint.strength = {}: must be 520 to 900",
                self.strength
            ));
        }
        pm("carrier_mix", self.carrier_mix, 0)?;
        pm("dirt_depth", self.dirt_depth, 0)?;
        pm("streak_depth", self.streak_depth, 0)?;
        pm("fade_from", self.fade_from, 0)?;
        pm("fade_depth", self.fade_depth, 0)?;
        pm("chip_from", self.chip_from, 500)?;
        mm("dirt_cell_mm", self.dirt_cell_mm, 20, 20_000)?;
        mm("streak_cell_mm", self.streak_cell_mm, 10, 5_000)?;
        mm("streak_len_mm", self.streak_len_mm, 10, 20_000)?;
        mm("fade_cell_mm", self.fade_cell_mm, 20, 20_000)?;
        mm("chip_cell_mm", self.chip_cell_mm, 5, 2_000)?;
        mm("edge_mm", self.edge_mm, 0, 400)?;
        mm("edge_jitter_mm", self.edge_jitter_mm, 0, 400)?;
        // A fully faded unchipped texel must still count as team on the asset checker's raster (mask above 500).
        if self.strength * (1000 - self.fade_depth) / 1000 <= 500 {
            return Err("team.paint: strength x (1 - fade_depth) must stay above 500".into());
        }
        Ok(())
    }
}

impl PaintCfg {
    /// Parse and check a file.
    ///
    /// # Errors
    /// Text naming what is wrong.
    pub fn parse(text: &str) -> Result<Self, String> {
        let c: PaintCfg = ron::from_str(text).map_err(|e| e.to_string())?;
        if !(64..=1024).contains(&c.sides.side)
            || c.sides.rows.iter().any(|(_, s)| !(64..=1024).contains(s))
        {
            return Err("sides: every image side must be 64 to 1024".into());
        }
        if !(-1000..=1000).contains(&c.crease_cos_permille) {
            return Err("crease_cos_permille must be -1000 to 1000".into());
        }
        if c.ao.reach_mm <= 0 || !(0..=1000).contains(&c.ao.strength) {
            return Err("ao: reach_mm above 0 and strength 0 to 1000".into());
        }
        for (i, (m, k)) in c.kinds.iter().enumerate() {
            if c.kinds[..i].iter().any(|(o, _)| o == m) {
                return Err(format!("kinds: material `{m}` twice"));
            }
            if Kind::from_name(k).is_none() {
                return Err(format!("kinds: `{k}` is no surface"));
            }
        }
        c.surfaces.rubble.check()?;
        c.surfaces.ash.check().map_err(|e| format!("ash: {e}"))?;
        for (n, r) in [
            ("rubble_veyran", &c.surfaces.rubble_veyran),
            ("ash_veyran", &c.surfaces.ash_veyran),
        ] {
            r.check().map_err(|e| format!("{n}: {e}"))?;
        }
        c.cards.check()?;
        Ok(c)
    }

    /// The shipped file.
    ///
    /// # Panics
    /// When it does not parse (a test pins it).
    pub fn shipped() -> Self {
        Self::parse(PAINT_RON).unwrap_or_else(|e| panic!("assets/design/props_paint_v6.ron: {e}"))
    }

    /// Whether `name` is a surface a material can be painted as.
    pub fn is_surface(name: &str) -> bool {
        Kind::from_name(name).is_some()
    }

    /// The image side of a model.
    pub fn side_of(&self, stem: &str) -> u32 {
        for (pat, side) in &self.sides.rows {
            let hit = pat
                .strip_suffix('*')
                .map_or(pat == stem, |p| stem.starts_with(p));
            if hit {
                return *side;
            }
        }
        self.sides.side
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Bark,
    Leaf,
    Dry,
    Needle,
    Stone,
    Moss,
    Wood,
    Sandbag,
    Earth,
    Grass,
    Plaster,
    Roof,
    Brick,
    Metal,
    Plain,
    Rubble,
    /// The bed of a cold ruin (WP11.14l-5).
    Ash,
    /// The heap and the burnt bed of a broken Veyran structure (WP11.14v1): concrete and steel plate, no brick.
    RubbleVeyran,
    AshVeyran,
    /// A leaf card: painted from its cell, not by [`Skin::surface`].
    Card(CardKind),
    /// A material of the architecture and prop kit (WP11.12i), painted by `v6::kit::arch_paint`.
    Arch(ArchKind),
    /// The player colour of a structure (WP11.12l-0): the team mask, alpha 0 over the material's grey (with AO).
    Team,
}

impl Kind {
    fn from_name(n: &str) -> Option<Self> {
        Some(match n {
            "bark" => Kind::Bark,
            "leaf" => Kind::Leaf,
            "dry" => Kind::Dry,
            "needle" => Kind::Needle,
            "stone" => Kind::Stone,
            "moss" => Kind::Moss,
            "wood" => Kind::Wood,
            "sandbag" => Kind::Sandbag,
            "earth" => Kind::Earth,
            "grass" => Kind::Grass,
            "plaster" => Kind::Plaster,
            "roof" => Kind::Roof,
            "brick" => Kind::Brick,
            "metal" => Kind::Metal,
            "plain" => Kind::Plain,
            "rubble" => Kind::Rubble,
            "ash" => Kind::Ash,
            "rubble_veyran" => Kind::RubbleVeyran,
            "ash_veyran" => Kind::AshVeyran,
            "team" => Kind::Team,
            "concrete" => Kind::Arch(ArchKind::Concrete),
            "plate" => Kind::Arch(ArchKind::Plate),
            "card_leaf" => Kind::Card(CardKind::Leaf),
            "card_dry" => Kind::Card(CardKind::Dry),
            "card_needle" => Kind::Card(CardKind::Needle),
            _ => return None,
        })
    }
}

pub(crate) fn mix(a: [i32; 3], b: [i32; 3], t: i32) -> [i32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t.clamp(0, 1000) / 1000)
}

pub(crate) fn mul(a: [i32; 3], f: i32) -> [i32; 3] {
    a.map(|c| c * f / 1000)
}

pub(crate) fn rgb(c: Rgb) -> [i32; 3] {
    c.map(i32::from)
}

/// The painter of one model.
pub struct Skin<'a> {
    cfg: &'a PaintCfg,
    kinds: Vec<Kind>,
    base: Vec<[i32; 3]>,
    levels: Vec<FlatLevel>,
    infos: Vec<Vec<TriInfo>>,
    /// The scenes ambient occlusion is cast against, and per level and triangle the one it uses (one scene, the
    /// model's LOD0, unless [`bake`] is given [`AoScenes`]).
    bvhs: Vec<Bvh>,
    group: Vec<Vec<usize>>,
    /// Per level and triangle of a `team` surface: its edges no other team triangle of the level shares (the panel's
    /// outline, for the soft edge of [`TeamPaint`]). Empty without `team_paint`.
    outline: Vec<Vec<Vec<[P; 2]>>>,
}

impl<'a> Skin<'a> {
    fn new(
        materials: &[Material],
        cfg: &'a PaintCfg,
        levels: Vec<FlatLevel>,
        infos: Vec<Vec<TriInfo>>,
        ao: Option<AoScenes>,
    ) -> Self {
        let kinds: Vec<Kind> = materials
            .iter()
            .map(|m| {
                if let Some(k) = cfg.kinds.iter().find(|(n, _)| *n == m.name) {
                    return Kind::from_name(&k.1).expect("checked");
                }
                // The kit's materials (WP11.12i) name their layer in model_paint_arch.ron.
                let row = ArchConfig::shipped_layers_materials()
                    .iter()
                    .find(|r| r.name == m.name)
                    .unwrap_or_else(|| {
                        panic!(
                            "material `{}` has no surface in props_paint_v6.ron or model_paint_arch.ron",
                            m.name
                        )
                    });
                ArchKind::from_name(&row.layer).map_or(Kind::Plain, Kind::Arch)
            })
            .collect();
        let base = materials.iter().map(|m| rgb(m.srgb)).collect();
        let tris: Vec<[P; 3]> = levels[0].tris.iter().map(|t| t.v).collect();
        let (bvhs, group) = match ao {
            None => (
                vec![Bvh::build(&tris)],
                levels.iter().map(|l| vec![0; l.tris.len()]).collect(),
            ),
            Some(a) => (a.scenes.iter().map(|s| Bvh::build(s)).collect(), a.group),
        };
        let outline = if cfg.team_paint.is_some() {
            levels
                .iter()
                .map(|l| team_outline(l, |m| kinds[usize::from(m)] == Kind::Team))
                .collect()
        } else {
            Vec::new()
        };
        Self {
            cfg,
            kinds,
            base,
            levels,
            infos,
            bvhs,
            group,
            outline,
        }
    }

    /// Ambient occlusion per mille (0 open, 1000 shut) at `pos` on a surface with unit normal `n` (per mille).
    fn occlusion(&self, scene: usize, pos: P, n: [i32; 3]) -> i32 {
        let a = &self.cfg.ao;
        let nf = {
            let f = n.map(|c| c as f32);
            let l = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt().max(1.0);
            [f[0] / l, f[1] / l, f[2] / l]
        };
        let helper = if nf[1].abs() < 0.9 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let cr = |x: [f32; 3], y: [f32; 3]| {
            [
                x[1] * y[2] - x[2] * y[1],
                x[2] * y[0] - x[0] * y[2],
                x[0] * y[1] - x[1] * y[0],
            ]
        };
        let un = |x: [f32; 3]| {
            let l = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt().max(1e-6);
            [x[0] / l, x[1] / l, x[2] / l]
        };
        let t = un(cr(nf, helper));
        let b = cr(nf, t);
        let o = [0, 1, 2].map(|k| pos[k] as f32 + nf[k] * a.offset_mm as f32);
        let reach = a.reach_mm as f32;
        let mut sum = 0i64;
        let mut rays = 1;
        let mut cast = |d: [f32; 3]| {
            if let Some(h) = self.bvhs[scene].nearest(o, d, 0.0, reach) {
                sum += ((reach - h) * 1000.0 / reach) as i64;
            }
        };
        cast(nf);
        // Eight rays at 45 degrees: cos 45 = sin 45 = 0.7071; azimuths 0, 45, 90, ...
        #[allow(clippy::approx_constant)] // the exact literal the shipped textures were painted with (pinned by hash)
        const R: f32 = 0.707_106_8;
        for k in 0..8 {
            let az = [1.0, R, 0.0, -R, -1.0, -R, 0.0, R][k];
            let bz = [0.0, R, 1.0, R, 0.0, -R, -1.0, -R][k];
            let d = [0, 1, 2].map(|i| R * (az * t[i] + bz * b[i]) + R * nf[i]);
            cast(d);
            rays += 1;
        }
        (sum / rays) as i32
    }

    /// The colour of point `pos` of triangle `tri` of level `lod`.
    fn colour(&self, lod: usize, tri: usize, pos: P) -> [u8; 4] {
        let t = &self.levels[lod].tris[tri];
        let info = &self.infos[lod][tri];
        let kind = self.kinds[usize::from(t.mat.0)];
        let base = self.base[usize::from(t.mat.0)];
        let c = self.surface(kind, base, pos, info.n, long_axis(&t.v));
        // The dark inside of a coarser plant lies within that of the finest, the scene the rays are cast in: it would
        // come out black. What is seen of it between the cards has to look like needles or leaves.
        let core = lod > 0 && matches!(kind, Kind::Leaf | Kind::Needle);
        let ao = if core {
            0
        } else {
            self.occlusion(self.group[lod][tri], pos, info.n)
        };
        let dark = 1000 - self.cfg.ao.strength * ao / 1000;
        let mut c = mul(c, dark);
        let mut alpha: u8 = if kind == Kind::Team { 0 } else { 255 };
        if kind == Kind::Team
            && let Some(tp) = &self.cfg.team_paint
        {
            let (rgb_, mask) = self.worn_team(tp, c, lod, tri, pos);
            c = rgb_;
            alpha = (255 - (255 * mask + 500) / 1000).clamp(0, 255) as u8;
        }
        [0, 1, 2]
            .map(|k| c[k].clamp(0, 255) as u8)
            .into_iter()
            .chain([alpha])
            .collect::<Vec<_>>()
            .try_into()
            .unwrap()
    }

    /// The texel colour and mask (per mille) of a worn team texel ([`TeamPaint`]); `c` is the grey with its AO.
    fn worn_team(
        &self,
        tp: &TeamPaint,
        c: [i32; 3],
        lod: usize,
        tri: usize,
        p: P,
    ) -> ([i32; 3], i32) {
        let seed = self.cfg.seed.wrapping_add(0x7ea3);
        let nz = |cell: [i32; 3], oct: u32, off: u32| fbm(p, cell, oct, seed.wrapping_add(off));
        let sq = |v: i32| [v, v, v];
        let mut c = mix(c, rgb(tp.carrier), tp.carrier_mix);
        let dirt = nz(sq(tp.dirt_cell_mm), 3, 1);
        c = mul(c, 1000 - (1023 - dirt) * tp.dirt_depth / 1023);
        let streak = nz(
            [tp.streak_cell_mm, tp.streak_len_mm, tp.streak_cell_mm],
            2,
            2,
        );
        c = mul(c, 1000 - eased(streak, 560, 820) * tp.streak_depth / 1000);
        let fade = eased(
            nz(sq(tp.fade_cell_mm), 2, 3),
            tp.fade_from,
            tp.fade_from + 250,
        );
        let mut mask = tp.strength * (1000 - fade * tp.fade_depth / 1000) / 1000;
        if nz(sq(tp.chip_cell_mm), 2, 4) > tp.chip_from {
            mask = 0;
        }
        if tp.edge_mm > 0 {
            let jitter = (nz(sq(tp.edge_jitter_mm.max(5)), 2, 5) - 512) * tp.edge_jitter_mm / 512;
            let d = self.outline[lod][tri]
                .iter()
                .map(|e| seg_dist_mm(p, e[0], e[1]))
                .fold(i32::MAX, i32::min);
            if d != i32::MAX {
                mask = mask * ramp(d + jitter, 0, tp.edge_mm) / 1000;
            }
        }
        (c, mask)
    }

    fn surface(&self, kind: Kind, base: [i32; 3], p: P, n: [i32; 3], axis: usize) -> [i32; 3] {
        let seed = self.cfg.seed;
        let s = &self.cfg.surfaces;
        let nz = |cell: [i32; 3], oct: u32, off: u32| -> i32 {
            fbm(p, cell, oct, seed.wrapping_add(off))
        };
        let sq = |c: i32| [c, c, c];
        // A noise stretched along `axis`: `long` mm along it, `short` across.
        let along = |long: i32, short: i32, oct: u32, off: u32| -> i32 {
            let mut cell = sq(short.max(1));
            cell[axis] = long.max(1);
            nz(cell, oct, off)
        };
        match kind {
            Kind::Bark => {
                let b = &s.bark;
                let g = along(b.groove_len, b.groove_cell, 2, 1);
                // A groove is where the noise is near its middle: a thin crooked dark line.
                let groove = 1000 - eased((g - 512).abs(), 0, b.groove_width);
                let tone = nz(sq(b.tone_cell), 3, 2);
                let mut c = mul(base, 1000 + (tone - 512) * b.tone_depth / 512);
                c = mix(c, mul(base, 380), groove * b.groove_depth / 1000);
                let l = nz(sq(b.lichen_cell), 2, 3);
                if n[1] > -200 {
                    c = mix(
                        c,
                        rgb(b.lichen_colour),
                        eased(l, b.lichen_from, b.lichen_from + 120) * b.lichen_depth / 1000,
                    );
                }
                c
            }
            Kind::Leaf | Kind::Dry | Kind::Needle | Kind::Moss => {
                let f = match kind {
                    Kind::Leaf | Kind::Dry => &s.leaf,
                    Kind::Needle => &s.needle,
                    _ => &s.moss,
                };
                let base = if matches!(kind, Kind::Dry | Kind::Moss) {
                    base
                } else {
                    rgb(f.base)
                };
                let a = nz(sq(f.cell), 3, 4);
                let b = nz(sq(f.cell2), 2, 5);
                let mut c = mix(
                    base,
                    rgb(f.light),
                    eased(b, 380, 700) * f.light_depth / 1000,
                );
                c = mul(c, 1000 - (1000 - a * 1000 / 1023) * f.dark_depth / 1000);
                // Bright specks: single leaves that catch the light.
                c = mix(
                    c,
                    rgb(f.light),
                    eased(b + a / 2, f.speck_from, f.speck_from + 90) * f.speck_depth / 1000,
                );
                if n[1] < 0 {
                    c = mul(c, 1000 - f.down_dark * (-n[1]) / 1000);
                } else {
                    c = mix(c, rgb(f.light), n[1] * f.up_light / 1000 / 2);
                }
                c
            }
            Kind::Stone => {
                let st = &s.stone;
                let tone = nz(sq(st.tone_cell), 2, 6);
                let mut c = mul(base, 1000 + (tone - 512) * st.tone_depth / 512);
                // Hairline cracks and chips.
                let k = nz(sq(st.crack_cell), 2, 7);
                let crack = 1000 - eased((k - 512).abs(), 0, st.crack_width);
                c = mul(c, 1000 - crack * st.crack_depth / 1000);
                let g = nz(sq(st.grain_cell), 2, 8);
                c = mul(c, 1000 + (g - 512) * st.grain_depth / 512);
                // Moss: on the top and in the damp low down.
                let m = nz(sq(st.moss_cell), 3, 9);
                let up = ramp(n[1], 100, 700);
                let low = 1000 - ramp(p[1], 0, st.low_mm);
                let amount = (up * 600 + low * 400) / 1000;
                c = mix(
                    c,
                    rgb(st.moss_colour),
                    eased(m + (amount - 500) / 3, st.moss_from, st.moss_from + 140) * st.moss_depth
                        / 1000,
                );
                c = mul(c, 1000 - low * st.low_depth / 1000);
                c
            }
            Kind::Wood => {
                let w = &s.wood;
                let g = along(w.grain_long, w.grain_short, 3, 10);
                let ring = 1000 - eased((g - 512).abs(), 0, w.grain_width);
                let tone = nz(sq(w.tone_cell), 2, 11);
                let weather = eased(tone, 380, 780);
                let mut c = mix(base, rgb(w.grey), weather * w.grey_depth / 1000);
                c = mul(
                    c,
                    1000 - ring * w.grain_depth / 1000 + (tone - 512) * w.tone_depth / 1024,
                );
                c
            }
            Kind::Sandbag => {
                let b = &s.sandbag;
                // Hessian: a basket weave on the two axes across the face.
                let (u, v) = plane_coords(p, n);
                let wv = b.weave_mm.max(1);
                let cell = (u.div_euclid(wv) + v.div_euclid(wv)) & 1;
                let thread = (u.rem_euclid(wv) * 1000 / wv - 500).abs();
                let weave = if cell == 0 { thread } else { 500 - thread };
                let tone = nz(sq(b.tone_cell), 2, 12);
                let mut c = mul(base, 1000 + (tone - 512) * b.tone_depth / 512);
                c = mul(c, 1000 - (500 - weave).clamp(0, 500) * b.weave_depth / 500);
                // Folds and seams: thin dark crooked lines.
                let f = nz(sq(b.fold_cell), 2, 13);
                let fold = 1000 - eased((f - 512).abs(), 0, b.fold_width);
                c = mul(c, 1000 - fold * b.fold_depth / 1000);
                c = mix(
                    c,
                    rgb(b.dirt_colour),
                    (1000 - ramp(p[1], 0, b.dirt_mm)) * b.dirt_depth / 1000,
                );
                c
            }
            Kind::Earth => {
                let e = &s.earth;
                let a = nz(sq(e.cell), 3, 14);
                let mut c = mul(base, 1000 + (a - 512) * e.depth / 512);
                let pb = nz(sq(e.pebble_cell), 1, 15);
                c = mix(
                    c,
                    rgb(e.pebble_colour),
                    eased(pb, e.pebble_from, e.pebble_from + 60) * e.pebble_depth / 1000,
                );
                c
            }
            Kind::Grass => {
                let g = &s.grass;
                let a = nz([g.cell, g.cell * 2, g.cell], 3, 16);
                let mut c = mix(base, rgb(g.light), a * g.light_depth / 1023);
                c = mul(c, 1000 + (a - 512) * g.depth / 512);
                let patch = nz(sq(g.patch_cell), 2, 17);
                c = mix(
                    c,
                    rgb(g.earth),
                    eased(patch, g.patch_from, g.patch_from + 120) * g.patch_depth / 1000,
                );
                c
            }
            Kind::Plaster => {
                let pl = &s.plaster;
                let a = nz(sq(pl.stain_cell), 3, 18);
                let mut c = mul(base, 1000 + (a - 512) * pl.stain_depth / 512);
                let streak = nz([pl.streak_cell, pl.streak_len, pl.streak_cell], 2, 19);
                c = mul(c, 1000 - eased(streak, 560, 800) * pl.streak_depth / 1000);
                c = mul(
                    c,
                    1000 - (1000 - ramp(p[1], 0, pl.dirt_mm)) * pl.dirt_depth / 1000,
                );
                c
            }
            Kind::Roof | Kind::Brick => {
                let t = if kind == Kind::Roof {
                    &s.roof
                } else {
                    &s.brick
                };
                // Rows by height, columns along the horizontal axis across the face, every second row shifted.
                let (u, _) = plane_coords(p, n);
                let h = if kind == Kind::Roof {
                    p[1] * 3 / 2 + (p[0].abs().max(p[2].abs()) / 8)
                } else {
                    p[1]
                };
                let row = h.div_euclid(t.row_mm.max(1));
                let off = if row & 1 == 0 { 0 } else { t.col_mm / 2 };
                let col = (u + off).div_euclid(t.col_mm.max(1));
                let fr = h.rem_euclid(t.row_mm.max(1));
                let fc = (u + off).rem_euclid(t.col_mm.max(1));
                let joint = fr < t.joint_mm || fc < t.joint_mm;
                let hash = (row.wrapping_mul(7919) ^ col.wrapping_mul(104_729)).rem_euclid(1000);
                let mut c = mul(base, 1000 + (hash - 500) * t.tone_depth / 500);
                let a = nz(sq(t.stain_cell), 3, 20);
                c = mul(c, 1000 + (a - 512) * t.stain_depth / 512);
                if joint {
                    c = mix(c, rgb(t.mortar), t.joint_depth);
                }
                c
            }
            Kind::Metal => {
                let m = &s.metal;
                let a = nz(sq(m.cell), 3, 21);
                let mut c = mul(base, 1000 + (a - 512) * m.depth / 512);
                let streak = nz([m.streak_cell, m.streak_len, m.streak_cell], 2, 22);
                c = mul(c, 1000 - eased(streak, 560, 800) * m.streak_depth / 1000);
                c
            }
            Kind::Plain => {
                let pl = &s.plain;
                let a = nz(sq(pl.cell), 3, 23);
                mul(base, 1000 + (a - 512) * pl.depth / 512)
            }
            Kind::Rubble => rubble_paint::surface(&s.rubble, seed, base, p),
            Kind::Ash => rubble_paint::surface(&s.ash, seed, base, p),
            Kind::RubbleVeyran => rubble_paint::surface(&s.rubble_veyran, seed, base, p),
            Kind::AshVeyran => rubble_paint::surface(&s.ash_veyran, seed, base, p),
            Kind::Arch(a) => arch_paint::surface(ArchConfig::shipped_layers(), seed, a, base, p, n),
            // Never charted (`paint` takes the cards out first).
            Kind::Card(_) => base,
            Kind::Team => base,
        }
    }
}

/// Per triangle of `level` whose material `is_team`: its edges no other such triangle shares (corners compared as
/// points, in either direction). Other triangles get none.
fn team_outline(level: &FlatLevel, is_team: impl Fn(u8) -> bool) -> Vec<Vec<[P; 2]>> {
    use std::collections::BTreeMap;
    let key = |a: P, b: P| if a <= b { (a, b) } else { (b, a) };
    let mut count: BTreeMap<(P, P), u32> = BTreeMap::new();
    for t in level.tris.iter().filter(|t| is_team(t.mat.0)) {
        for k in 0..3 {
            *count.entry(key(t.v[k], t.v[(k + 1) % 3])).or_default() += 1;
        }
    }
    level
        .tris
        .iter()
        .map(|t| {
            if !is_team(t.mat.0) {
                return Vec::new();
            }
            (0..3)
                .map(|k| [t.v[k], t.v[(k + 1) % 3]])
                .filter(|e| count[&key(e[0], e[1])] == 1)
                .collect()
        })
        .collect()
}

/// The distance in millimetres from `p` to the segment `a`-`b`.
fn seg_dist_mm(p: P, a: P, b: P) -> i32 {
    let d = [0, 1, 2].map(|k| f64::from(b[k] - a[k]));
    let w = [0, 1, 2].map(|k| f64::from(p[k] - a[k]));
    let dd = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    let t = if dd > 0.0 {
        ((w[0] * d[0] + w[1] * d[1] + w[2] * d[2]) / dd).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let r = [0, 1, 2].map(|k| w[k] - t * d[k]);
    (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt() as i32
}

/// The coordinate axis a triangle's longest edge follows most (0 x, 1 y, 2 z).
fn long_axis(v: &[P; 3]) -> usize {
    let mut best = (0i64, 1usize);
    for k in 0..3 {
        let (a, b) = (v[k], v[(k + 1) % 3]);
        let d = [0, 1, 2].map(|i| i64::from(b[i] - a[i]));
        let len2: i64 = d.iter().map(|x| x * x).sum();
        if len2 > best.0 {
            let axis = (0..3).max_by_key(|&i| d[i].abs()).unwrap();
            best = (len2, axis);
        }
    }
    best.1
}

/// Two coordinates across the face: drop the axis the normal points along most.
fn plane_coords(p: P, n: [i32; 3]) -> (i32, i32) {
    let a = (0..3).max_by_key(|&i| n[i].abs()).unwrap();
    match a {
        0 => (p[2], p[1]),
        1 => (p[0], p[2]),
        _ => (p[0], p[1]),
    }
}

/// A painted prop: the GLB and its image.
pub struct Painted {
    pub glb: Vec<u8>,
    pub png: Vec<u8>,
    pub side: u32,
}

/// Paint `model` into a GLB with `TEXCOORD_0` and one base-colour image shared by the three levels.
pub fn paint(model: &Model, cfg: &PaintCfg) -> Painted {
    let side = cfg.side_of(&model.stem);
    let mut pc = paint::Config::shipped();
    pc.side = side;
    pc.gutter = cfg.sides.gutter;
    pc.hidden_patch = cfg.sides.hidden_patch;
    pc.dilate_steps = cfg.sides.dilate_steps;
    pc.hidden_colour = cfg.sides.hidden_colour;
    pc.hide_inner_node = String::new();
    pc.hide_inner_z_mm = 0;
    let full: Vec<FlatLevel> = model.lods.iter().map(FlatLevel::new).collect();
    // Leaf cards (round 3) are not charted: they show a picture of a cell at the top of the image.
    let card_kind: Vec<Option<CardKind>> = model
        .materials
        .iter()
        .map(|m| {
            cfg.kinds
                .iter()
                .find(|(n, _)| *n == m.name)
                .and_then(|(_, k)| match Kind::from_name(k) {
                    Some(Kind::Card(c)) => Some(c),
                    _ => None,
                })
        })
        .collect();
    let card = |t: &FlatTri| -> Option<(CardKind, u8, u8)> {
        let k = card_kind[usize::from(t.mat.0)]?;
        let (v, h) = card_of(t.tone)?;
        Some((k, v, h))
    };
    let foliage = full
        .iter()
        .any(|l| l.tris.iter().any(|t| card(t).is_some()));
    let levels: Vec<FlatLevel> = full
        .iter()
        .map(|l| FlatLevel {
            nodes: l.nodes.clone(),
            tris: l
                .tris
                .iter()
                .filter(|t| card(t).is_none())
                .cloned()
                .collect(),
        })
        .collect();
    let index: Vec<Vec<usize>> = full
        .iter()
        .map(|l| {
            let mut k = 0;
            l.tris
                .iter()
                .map(|t| {
                    let i = k;
                    if card(t).is_none() {
                        k += 1;
                    }
                    i
                })
                .collect()
        })
        .collect();
    // Two rows of cells at the top: the pictures of level 0, and half as large the full ones of level 1 and 2.
    let cell = if foliage { side / cfg.cards.cells } else { 0 };
    let small = cell * cfg.cards.cells / u32::from(FULL_VARIANTS);
    let Baked {
        atlas,
        mut rgba,
        levels,
    } = bake(&model.materials, levels, cfg, &pc, cell + small, None, None);
    if !foliage {
        let png = out::png_bytes(side, &rgba);
        let glb = out::glb_bytes_crease(
            &model.stem,
            &levels,
            &atlas,
            &png,
            cfg.crease_cos_permille as f32 / 1000.0,
        );
        return Painted { glb, png, side };
    }
    // The cells: one row of `cells` squares at the top, shared out among the card kinds the model has.
    let kinds: Vec<CardKind> = [CardKind::Leaf, CardKind::Dry, CardKind::Needle]
        .into_iter()
        .filter(|k| {
            full.iter().any(|l| {
                l.tris
                    .iter()
                    .any(|t| card(t).is_some_and(|c| c.0 == *k && c.1 < VARIANTS))
            })
        })
        .collect();
    let per = cfg.cards.cells / kinds.len() as u32;
    let cell_of = |k: CardKind, variant: u8| -> u32 {
        let slot = kinds
            .iter()
            .position(|q| *q == k)
            .expect("a kind of the model") as u32;
        slot * per + u32::from(variant) % per
    };
    let cs = cell as usize;
    for (slot, k) in kinds.iter().enumerate() {
        for v in 0..per {
            let pic = picture(*k, v as u8, cell, &cfg.cards);
            let x0 = (slot as u32 * per + v) as usize * cs;
            for y in 0..cs {
                for x in 0..cs {
                    let i = (y * side as usize + x0 + x) * 4;
                    rgba[i..i + 4].copy_from_slice(&pic[y * cs + x]);
                }
            }
        }
    }
    let look = cfg
        .cards
        .full_look_of(&model.stem)
        .unwrap_or_else(|| panic!("{}: leaf cards but no `cards.full.looks` row", model.stem));
    // Level 1 and 2 have no dry cards: their picture has the share of dry leaves that level 0 has of dry cards.
    let count = |k: CardKind| {
        let of = |t: &&FlatTri| card(t).is_some_and(|c| c.0 == k);
        full[0].tris.iter().filter(of).count() as i32
    };
    let (green, dead) = (count(CardKind::Leaf), count(CardKind::Dry));
    let dry = dead * 1000 / (green + dead).max(1) * look.dry / 1000;
    let full_kind = if count(CardKind::Needle) > 0 {
        CardKind::Needle
    } else {
        CardKind::Leaf
    };
    let ss = small as usize;
    for v in 0..FULL_VARIANTS {
        let pic = full_picture(full_kind, v, small, &cfg.cards, dry);
        for y in 0..ss {
            for x in 0..ss {
                let i = ((cs + y) * side as usize + usize::from(v) * ss + x) * 4;
                rgba[i..i + 4].copy_from_slice(&pic[y * ss + x]);
            }
        }
    }
    let png = out::png_bytes(side, &rgba);
    let sway = cfg
        .cards
        .sway_of(&model.stem)
        .unwrap_or_else(|| panic!("{}: leaf cards but no `cards.sway` row", model.stem));
    // Per level, the crown of the cards: centre, reach and lowest point, for the baked shade.
    let crowns: Vec<([i64; 3], i64, i64)> = full
        .iter()
        .map(|l| {
            let pts: Vec<P> = l
                .tris
                .iter()
                .filter(|t| card(t).is_some())
                .flat_map(|t| t.v)
                .collect();
            let n = pts.len().max(1) as i64;
            let c = [0, 1, 2].map(|k| pts.iter().map(|p| i64::from(p[k])).sum::<i64>() / n);
            let reach = pts
                .iter()
                .map(|p| (0..3).map(|k| (i64::from(p[k]) - c[k]).pow(2)).sum::<i64>())
                .max()
                .unwrap_or(1);
            let low = pts.iter().map(|p| i64::from(p[1])).min().unwrap_or(0);
            (c, reach.max(1), low)
        })
        .collect();
    let (inset, csf, sf) = (cfg.cards.inset as f32, cell as f32, side as f32);
    let uv_of = |lod: usize, ti: usize, t: &FlatTri| -> [[f32; 2]; 3] {
        match card(t) {
            Some((k, v, h)) => {
                let (x0, y0, size) = if v < VARIANTS {
                    ((cell_of(k, v) * cell) as f32, 0.0, csf)
                } else {
                    let slot = u32::from(v - VARIANTS);
                    ((slot * small) as f32, csf, small as f32)
                };
                corner_uv(h).map(|[u, w]| {
                    [
                        (x0 + inset + u as f32 * (size - 2.0 * inset)) / sf,
                        (y0 + inset + w as f32 * (size - 2.0 * inset)) / sf,
                    ]
                })
            }
            None => atlas.corner_uv(lod, index[lod][ti], &t.v),
        }
    };
    let colour = |lod: usize, _ti: usize, t: &FlatTri| -> [[f32; 4]; 3] {
        match card(t) {
            Some((_, v, h)) => {
                let (c, reach, low) = crowns[lod];
                let under = v >= VARIANTS + FULL_VARIANTS / 2;
                let gain = look.shade[lod.min(2)] * if under { look.under } else { 1000 } / 1000;
                let uv = corner_uv(h);
                [0, 1, 2].map(|q| {
                    let p = t.v[q];
                    let w = sway.card_root + (sway.card_tip - sway.card_root) * uv[q][0];
                    let d2: i64 = (0..3).map(|k| (i64::from(p[k]) - c[k]).pow(2)).sum();
                    // Share of the reach, from the squares (per mille): the inside of the crown is darker...
                    let out = (crate::paint::charts::isqrt(i128::from(d2 * 1_000_000 / reach))
                        as i32)
                        .min(1000);
                    let mut shade = look.inner + (1000 - look.inner) * out / 1000;
                    // ...and so is its underside.
                    let below = ramp(
                        (c[1] - i64::from(p[1])) as i32,
                        0,
                        (c[1] - low).max(1) as i32,
                    );
                    shade = shade * (1000 - (1000 - look.low) * below / 1000) / 1000;
                    shade = (shade * gain / 1000).min(1000);
                    [
                        shade as f32 / 1000.0,
                        shade as f32 / 1000.0,
                        shade as f32 / 1000.0,
                        w as f32 / 1000.0,
                    ]
                })
            }
            None => t.v.map(|p| {
                let r =
                    crate::paint::charts::isqrt(i128::from(p[0]).pow(2) + i128::from(p[2]).pow(2))
                        as i32;
                let w = sway.wood_max * ramp(r, sway.r_from, sway.r_to) / 1000
                    * ramp(p[1], sway.y_from, sway.y_to)
                    / 1000;
                [1.0, 1.0, 1.0, w as f32 / 1000.0]
            }),
        }
    };
    // The normals of the cards at every level ([`super::leafpaint::FullLook`]): those of the crown, so that crossed and level cards take the
    // light as one leafy mass, bright towards the sun and dark away from it.
    let extents: Vec<[f32; 3]> = full
        .iter()
        .zip(&crowns)
        .map(|(l, (c, ..))| {
            let mut e = [1f32; 3];
            for p in l
                .tris
                .iter()
                .filter(|t| card(t).is_some())
                .flat_map(|t| t.v)
            {
                for k in 0..3 {
                    e[k] = e[k].max((i64::from(p[k]) - c[k]).abs() as f32);
                }
            }
            e
        })
        .collect();
    let bent = |lod: usize, t: &FlatTri| -> Option<[[f32; 3]; 3]> {
        let (_, _, h) = card(t)?;
        let c = crowns[lod].0.map(|x| x as f32);
        let e = extents[lod];
        let at = |p: P| p.map(|x| x as f32);
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let less = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|k| a[k] - b[k]);
        let unit = |a: [f32; 3]| {
            let l = dot(a, a).sqrt().max(1e-3);
            a.map(|x| x / l)
        };
        // Opposite corners of the card: 0 and 2 of the first half, 0 and 1 of the second.
        let (p, q) = (at(t.v[0]), at(t.v[if h == 0 { 2 } else { 1 }]));
        let mid = [0, 1, 2].map(|k| (p[k] + q[k]) / 2.0);
        let half = dot(less(p, mid), less(p, mid)).sqrt().max(1.0);
        let crown = |v: [f32; 3]| {
            let mut n = [0, 1, 2].map(|k| (v[k] - c[k]) / e[k] * look.out[k] as f32 / 1000.0);
            n[1] += 1.0;
            n
        };
        let [a, b] = [1, 2].map(|k| less(at(t.v[k]), at(t.v[0])));
        let flat = unit([
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]);
        let side = if dot(flat, crown(mid)) < 0.0 {
            -1.0
        } else {
            1.0
        };
        let (by_clump, by_flat) = (look.clump as f32 / 1000.0, side * look.flat as f32 / 1000.0);
        Some(t.v.map(|v| {
            let (n, b) = (crown(at(v)), less(at(v), mid));
            unit([0, 1, 2].map(|k| n[k] + b[k] / half * by_clump + flat[k] * by_flat))
        }))
    };
    let alpha = format!(
        "\"alphaMode\":\"MASK\",\"alphaCutoff\":{}",
        cfg.cards.cutoff as f32 / 1000.0
    );
    let glb = out::glb_bytes_bent(
        &model.stem,
        &full,
        &uv_of,
        &colour,
        &alpha,
        &png,
        cfg.crease_cos_permille as f32 / 1000.0,
        &bent,
    );
    Painted { glb, png, side }
}

/// An image painted from flattened levels: the atlas, the RGBA texels and the levels it was made for.
pub struct Baked {
    pub atlas: Atlas,
    pub rgba: Vec<u8>,
    pub levels: Vec<FlatLevel>,
}

/// Several scenes to cast ambient occlusion against (a structure's states painted into one image: a texel is occluded
/// only by the state it belongs to): the triangles of each scene, and per level and triangle of the painted levels the
/// scene it uses.
pub struct AoScenes {
    pub scenes: Vec<Vec<[P; 3]>>,
    pub group: Vec<Vec<usize>>,
}

/// A gain on the texel at `pos` of triangle `tri` of level `lod`, per mille (1000 leaves it, 2000 at most: the folds of
/// the infantry lighten too).
pub type Shade<'a> = &'a (dyn Fn(usize, usize, P) -> i32 + Sync);

/// Chart, pack, rasterise and paint `levels` (their triangles in the slots of `materials`) into one image of
/// `pc.side`, the first `cell` rows kept free; dilated, the hidden patch filled. Texels of a `team` surface keep alpha
/// 0 (the team mask); every other texel is opaque. `shade`, if given, darkens texels (soot of a structure's state).
pub fn bake(
    materials: &[Material],
    levels: Vec<FlatLevel>,
    cfg: &PaintCfg,
    pc: &paint::Config,
    cell: u32,
    shade: Option<Shade>,
    ao: Option<AoScenes>,
) -> Baked {
    let infos: Vec<Vec<TriInfo>> = levels.iter().map(|l| tri_infos(l, pc)).collect();
    let atlas = Atlas::build_below(&levels, pc, cell);
    let texels = rasterise(&levels, &atlas);
    let skin = Skin::new(materials, cfg, levels, infos, ao);
    let s = pc.side as usize;
    let todo: Vec<usize> = (0..s * s).filter(|&i| texels[i].is_some()).collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let chunk = todo.len().div_ceil(threads).max(1);
    let skin_ref = &skin;
    let texels_ref = &texels;
    let parts: Vec<Vec<[u8; 4]>> = std::thread::scope(|sc| {
        let handles: Vec<_> = todo
            .chunks(chunk)
            .map(|ids| {
                sc.spawn(move || {
                    ids.iter()
                        .map(|&i| {
                            let t = texels_ref[i].expect("covered");
                            let (lod, tri) = (usize::from(t.lod), t.tri as usize);
                            let mut c = skin_ref.colour(lod, tri, t.pos);
                            if let Some(f) = shade {
                                let k = f(lod, tri, t.pos).clamp(0, 2000);
                                for ch in &mut c[..3] {
                                    *ch = (i32::from(*ch) * k / 1000).min(255) as u8;
                                }
                            }
                            c
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a painter thread panicked"))
            .collect()
    });
    let mut rgba = vec![0u8; s * s * 4];
    let mut covered = vec![false; s * s];
    for (&i, px) in todo.iter().zip(parts.iter().flatten()) {
        rgba[i * 4..i * 4 + 4].copy_from_slice(px);
        covered[i] = true;
    }
    // Dilate so mips and bilinear taps at a chart edge never read black.
    let mut reached = covered.clone();
    for _ in 0..cfg.sides.dilate_steps {
        let mut next = rgba.clone();
        let mut next_reached = reached.clone();
        for y in 0..s {
            for x in 0..s {
                if reached[y * s + x] {
                    continue;
                }
                let (mut acc, mut n) = ([0i32; 3], 0);
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                        if (dx, dy) == (0, 0)
                            || nx < 0
                            || ny < 0
                            || nx >= s as i32
                            || ny >= s as i32
                        {
                            continue;
                        }
                        let j = ny as usize * s + nx as usize;
                        if reached[j] {
                            for k in 0..3 {
                                acc[k] += i32::from(rgba[j * 4 + k]);
                            }
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    for k in 0..3 {
                        next[(y * s + x) * 4 + k] = ((acc[k] * 2 + n) / (2 * n)) as u8;
                    }
                    next_reached[y * s + x] = true;
                }
            }
        }
        rgba = next;
        reached = next_reached;
    }
    let n = covered.iter().filter(|&&c| c).count().max(1) as i64;
    let mean: [u8; 3] = [0, 1, 2].map(|k| {
        let sum: i64 = (0..s * s)
            .filter(|&i| covered[i])
            .map(|i| i64::from(rgba[i * 4 + k]))
            .sum();
        ((sum * 2 + n) / (2 * n)) as u8
    });
    for i in 0..s * s {
        if !reached[i] {
            rgba[i * 4..i * 4 + 3].copy_from_slice(&mean);
        }
        // A covered texel keeps the alpha its surface gave (0 is the team mask); every other one is opaque.
        if !covered[i] {
            rgba[i * 4 + 3] = 255;
        }
    }
    let hp = cfg.sides.hidden_patch as usize;
    for y in s - hp..s {
        for x in s - hp..s {
            let i = (y * s + x) * 4;
            rgba[i..i + 3].copy_from_slice(&cfg.sides.hidden_colour);
        }
    }
    let levels = skin.levels;
    Baked {
        atlas,
        rgba,
        levels,
    }
}
