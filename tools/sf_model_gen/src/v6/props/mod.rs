//! Set v6, category `props` (WP11.12o): the map props rebuilt after the concept sheet (`docs/pipeline/likeness.md`,
//! `docs/rules/props_v6.md`): the sapling, the pine, the oak (`broadleaf`), the hedge, the fence, the sandbag wall, the
//! dry stone wall, two houses, two rocks, the cliff edge and the tank trap, each standing, damaged and heavily damaged
//! where the kind can be destroyed, and as what it leaves. 40 files of vertex colour and baked shade, in true metres
//! (a look of `prop_looks.ron` with `natural_size`), three levels of detail each.
//!
//! The geometry is [`geo`] (lumpy foliage and boulders, branches, chipped stones), the recipes [`plants`] and
//! [`built`]; every position, size and colour is in `assets/design/props_v6.ron` ([`config`]).

pub mod built;
pub mod cards;
pub mod config;
pub mod geo;
pub mod leafpaint;
pub mod paint;
pub mod plants;

use super::outcrop;
use crate::kit::{Lod, Material, Mesh, Model, Node};
pub use config::Config;

/// How hurt a prop looks: whole, damaged (below 660 per mille of its hit points), heavily damaged (below 330), the same
/// stages as `damage.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Whole,
    Damaged,
    Heavy,
}

impl Stage {
    /// The suffix `damage.ron` puts before `.glb`.
    pub fn suffix(self) -> &'static str {
        match self {
            Stage::Whole => "",
            Stage::Damaged => "_damaged",
            Stage::Heavy => "_heavily_damaged",
        }
    }
}

/// What a recipe is given: the numbers, the level being built and the damage stage.
pub struct Ctx<'a> {
    pub c: &'a Config,
    pub lod: Lod,
    pub stage: u8,
}

impl Ctx<'_> {
    /// `(rings, segs)` of a clump at this level.
    pub fn clump_detail(&self) -> (u32, u32) {
        self.c.clump_detail[self.lod.0 as usize]
    }
}

/// Every kind of prop with a model, the id of `prop_defs.ron` (the sapling, the pine and the broadleaf are three
/// trees).
pub const KINDS: [&str; 13] = [
    "sapling",
    "pine",
    "broadleaf",
    "hedge",
    "fence",
    "sandbag_wall",
    "stone_wall",
    "house_small",
    "house_large",
    "rock_small",
    "rock_large",
    "cliff",
    "tank_trap",
];

/// Whether the kind can be destroyed (has damaged stages and a fallen model).
pub fn destructible(id: &str) -> bool {
    !matches!(id, "rock_small" | "rock_large" | "cliff" | "tank_trap")
}

/// The file stem of a kind in a stage.
pub fn stem(id: &str, stage: Stage) -> String {
    format!("neutral_prop_{id}{}", stage.suffix())
}

/// The file stem of what a kind leaves.
pub fn fallen_stem(id: &str) -> String {
    format!("neutral_prop_{id}_fallen")
}

fn materials(c: &Config) -> Vec<Material> {
    c.materials
        .iter()
        .map(|(n, srgb)| Material {
            name: n.clone(),
            srgb: *srgb,
        })
        .collect()
}

fn one(c: &Config, stem: &str, stage: u8, build: impl Fn(&Ctx) -> Mesh) -> Model {
    let mut m = Model::new(stem, materials(c), |lod| {
        let mut mesh = build(&Ctx { c, lod, stage });
        if lod.0 == 2 {
            // The coarse level has few rings, so its lowest ring can float: set it on the ground.
            let low = mesh
                .tris
                .iter()
                .flat_map(|t| t.v.iter().map(|v| v[1]))
                .min()
                .unwrap_or(0);
            if low > 0 {
                mesh = mesh.moved([0, -low, 0]);
            }
        }
        cards::top_down(&mut mesh);
        vec![Node::part("body", [0, 0, 0], mesh)]
    });
    compact(&mut m);
    m
}

/// Keep only the materials some triangle of some level uses (in palette order) and renumber the triangles: the shared
/// palette has 30 slots, one model uses a handful, and the checker counts what a file declares.
pub(crate) fn compact(m: &mut Model) {
    fn mark(n: &Node, used: &mut [bool]) {
        for t in &n.mesh.tris {
            used[usize::from(t.mat.0)] = true;
        }
        n.children.iter().for_each(|c| mark(c, used));
    }
    fn remap(n: &mut Node, to: &[u8]) {
        for t in &mut n.mesh.tris {
            t.mat.0 = to[usize::from(t.mat.0)];
        }
        n.children.iter_mut().for_each(|c| remap(c, to));
    }
    let mut used = vec![false; m.materials.len()];
    m.lods.iter().for_each(|l| mark(l, &mut used));
    let mut to = vec![0u8; used.len()];
    let mut kept = Vec::new();
    for (i, mat) in m.materials.drain(..).enumerate() {
        if used[i] {
            to[i] = kept.len() as u8;
            kept.push(mat);
        }
    }
    m.materials = kept;
    m.lods.iter_mut().for_each(|l| remap(l, &to));
}

/// The standing model of a kind in a stage.
pub fn standing(c: &Config, id: &str, stage: Stage) -> Model {
    let s = stage as u8;
    let name = stem(id, stage);
    match id {
        "sapling" => one(c, &name, s, |x| plants::broadleaf(x, "sapling")),
        "broadleaf" => one(c, &name, s, |x| plants::broadleaf(x, "oak")),
        "pine" => one(c, &name, s, plants::pine),
        "hedge" => one(c, &name, s, plants::hedge),
        "fence" => one(c, &name, s, built::fence),
        "sandbag_wall" => one(c, &name, s, built::sandbag_wall),
        "stone_wall" => one(c, &name, s, built::stone_wall),
        "house_small" => one(c, &name, s, |x| built::house(x, "house_small")),
        "house_large" => one(c, &name, s, |x| built::house(x, "house_large")),
        // Of the same stone as the outcrops (WP11.20d-2).
        "rock_small" | "rock_large" => outcrop::boulder(&outcrop::config(), &name, id),
        "cliff" => one(c, &name, s, built::cliff),
        "tank_trap" => one(c, &name, s, built::tank_trap),
        other => panic!("no prop kind `{other}`"),
    }
}

/// What a destructible kind leaves.
pub fn fallen(c: &Config, id: &str) -> Model {
    let name = fallen_stem(id);
    match id {
        "sapling" => one(c, &name, 0, |x| {
            plants::fallen_broadleaf(x, "sapling_fallen")
        }),
        "broadleaf" => one(c, &name, 0, |x| plants::fallen_broadleaf(x, "oak_fallen")),
        "pine" => one(c, &name, 0, plants::fallen_pine),
        "hedge" => one(c, &name, 0, plants::fallen_hedge),
        "fence" => one(c, &name, 0, built::fallen_fence),
        "sandbag_wall" => one(c, &name, 0, built::fallen_sandbags),
        "stone_wall" => one(c, &name, 0, built::fallen_stone_wall),
        "house_small" => one(c, &name, 0, |x| built::house_rubble(x, "house_small")),
        "house_large" => one(c, &name, 0, |x| built::house_rubble(x, "house_large")),
        other => panic!("no fallen model of `{other}`"),
    }
}

/// Whether the kind burns and so has a burnt model (WP11.12u).
pub fn burns(id: &str) -> bool {
    matches!(id, "sapling" | "pine" | "broadleaf")
}

/// The file stem of a kind after a fire.
pub fn burnt_stem(id: &str) -> String {
    format!("neutral_prop_{id}_burnt")
}

/// A tree after a fire.
pub fn burnt(c: &Config, id: &str) -> Model {
    let table = if id == "broadleaf" { "oak" } else { id };
    one(c, &burnt_stem(id), 0, |x| plants::burnt(x, table))
}

/// Every model of the category, sorted by stem.
pub fn all(c: &Config) -> Vec<Model> {
    let mut out = Vec::new();
    for id in KINDS {
        out.push(standing(c, id, Stage::Whole));
        if burns(id) {
            out.push(burnt(c, id));
        }
        if destructible(id) {
            out.push(standing(c, id, Stage::Damaged));
            out.push(standing(c, id, Stage::Heavy));
            out.push(fallen(c, id));
        }
    }
    out.sort_by(|a, b| a.stem.cmp(&b.stem));
    out
}

/// The files of this category: `(file name, GLB bytes)`, sorted by name; every model painted (`paint.rs`).
pub fn files() -> Vec<(String, Vec<u8>)> {
    let c = Config::shipped();
    let p = paint::PaintCfg::shipped();
    all(&c)
        .iter()
        .map(|m| {
            let glb = match m.stem.starts_with("neutral_prop_rock_") {
                true => outcrop::paint::glb(m, &outcrop::config()),
                false => paint::paint(m, &p).glb,
            };
            (format!("{}.glb", m.stem), glb)
        })
        .collect()
}
