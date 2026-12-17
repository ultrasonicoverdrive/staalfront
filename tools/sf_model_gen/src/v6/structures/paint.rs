//! Painting a structure and its states into **one shared image** (WP11.12l-0): the levels of the five files are joined
//! (a triangle that several states share, the same corners and material, is charted once), charted and painted with
//! the props painter (its AO, cast against the file a triangle first appears in; the kit's layers; the team mask), and every file gets the same PNG with its own texture
//! coordinates into it. Soot is painted per texel into the charts a state owns alone; the tone of a debris or rubble chunk is written as
//! `COLOR_0` (tone / 1000, the engine multiplies it in).

use std::collections::BTreeMap;

use super::geom::{Spot, shade_of};
use crate::kit::{Model, P, Tri};
use crate::paint::charts::{FlatLevel, FlatTri, NodeInfo};
use crate::paint::{self, out};
use crate::v6::props::paint::{AoScenes, Baked, PaintCfg, bake};

/// The painted set: one PNG and a GLB per model, in the order given.
pub struct PaintedSet {
    pub png: Vec<u8>,
    pub side: u32,
    pub glbs: Vec<(String, Vec<u8>)>,
    /// Per model and level: the index of every triangle in the joined level (tests read it).
    pub index: Vec<Vec<Vec<usize>>>,
    /// Triangles per joined level.
    pub joined: [usize; 3],
    /// Per joined level and triangle: the model whose LOD0 its ambient occlusion is cast against.
    pub scene: Vec<Vec<usize>>,
}

/// Corners, material, and the model whose soot darkens the triangle (0 for none: shared between the files).
type Key = ([P; 3], u8, u8);

/// The props painter's settings for an image of `side`, and its config with the structures' surfaces added.
pub fn configs(c: &super::Config, side: u32) -> (PaintCfg, paint::Config) {
    let mut cfg = PaintCfg::shipped();
    for m in &c.materials {
        cfg.kinds.push((m.name.clone(), m.surface.clone()));
    }
    let mut pc = paint::Config::shipped();
    pc.side = side;
    pc.gutter = cfg.sides.gutter;
    pc.hidden_patch = cfg.sides.hidden_patch;
    pc.dilate_steps = cfg.sides.dilate_steps;
    pc.hidden_colour = cfg.sides.hidden_colour;
    pc.hide_inner_node = String::new();
    pc.hide_inner_z_mm = 0;
    (cfg, pc)
}

/// Paint `models` (a structure and its states, one palette) into one image of `side` texels. `spots[i]` is the soot of
/// `models[i]` ([`super::states::spots`]): a triangle it touches is charted for that model alone and its texels are
/// darkened by it; every other triangle is shared.
///
/// # Panics
/// When the models do not share one palette, or `spots` is not one list per model.
pub fn paint_set(
    models: &[Model],
    spots: &[Vec<Spot>],
    c: &super::Config,
    side: u32,
) -> PaintedSet {
    assert_eq!(models.len(), spots.len(), "one soot list per model");
    let materials = &models[0].materials;
    assert!(
        models.iter().all(|m| m.materials == *materials),
        "a shared image needs one palette"
    );
    let (cfg, pc) = configs(c, side);
    let flat: Vec<Vec<FlatLevel>> = models
        .iter()
        .map(|m| m.lods.iter().map(FlatLevel::new).collect())
        .collect();
    let mut joined: Vec<FlatLevel> = Vec::new();
    let mut index: Vec<Vec<Vec<usize>>> = vec![Vec::new(); models.len()];
    let mut owners: Vec<Vec<u8>> = Vec::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for lod in 0..3 {
        let mut keys: BTreeMap<Key, usize> = BTreeMap::new();
        let mut tris: Vec<FlatTri> = Vec::new();
        let mut owner: Vec<u8> = Vec::new();
        let mut first: Vec<usize> = Vec::new();
        for (mi, f) in flat.iter().enumerate() {
            let ids = f[lod]
                .tris
                .iter()
                .map(|t| {
                    let tri = Tri {
                        v: t.v,
                        mat: t.mat,
                        tone: t.tone,
                        lathed: t.lathed,
                    };
                    let own = if spots[mi].iter().any(|s| s.touches(&tri)) {
                        mi as u8 + 1
                    } else {
                        0
                    };
                    *keys.entry((t.v, t.mat.0, own)).or_insert_with(|| {
                        tris.push(FlatTri {
                            node: 0,
                            local: tris.len(),
                            ..t.clone()
                        });
                        owner.push(own);
                        first.push(mi);
                        tris.len() - 1
                    })
                })
                .collect();
            index[mi].push(ids);
        }
        owners.push(owner);
        groups.push(first);
        joined.push(FlatLevel {
            nodes: vec![NodeInfo {
                name: "body".into(),
                origin: [0, 0, 0],
                parent: None,
                tris: tris.len(),
            }],
            tris,
        });
    }
    let sizes = [0, 1, 2].map(|l| joined[l].tris.len());
    let shade = |lod: usize, tri: usize, p: P| match owners[lod][tri] {
        0 => 1000,
        o => shade_of(&spots[usize::from(o) - 1], p),
    };
    // A texel is occluded by the file it first appears in (a shared triangle: the finished model), never by the
    // debris or rubble of another state.
    let ao = AoScenes {
        scenes: flat
            .iter()
            .map(|f| f[0].tris.iter().map(|t| t.v).collect())
            .collect(),
        group: groups.clone(),
    };
    let Baked { atlas, rgba, .. } = bake(materials, joined, &cfg, &pc, 0, Some(&shade), Some(ao));
    let png = out::png_bytes(side, &rgba);
    let crease = cfg.crease_cos_permille as f32 / 1000.0;
    let glbs = models
        .iter()
        .enumerate()
        .map(|(mi, m)| {
            let ids = &index[mi];
            let uv = |lod: usize, ti: usize, t: &FlatTri| atlas.corner_uv(lod, ids[lod][ti], &t.v);
            let colour = |_lod: usize, _ti: usize, t: &FlatTri| {
                let s = f32::from(t.tone.min(1000)) / 1000.0;
                [[s, s, s, 1.0]; 3]
            };
            let glb = out::glb_bytes_with(
                &m.stem,
                &flat[mi],
                &uv,
                Some(&colour),
                "\"alphaMode\":\"OPAQUE\"",
                &png,
                crease,
                None,
            );
            (format!("{}.glb", m.stem), glb)
        })
        .collect();
    PaintedSet {
        png,
        side,
        glbs,
        index,
        joined: sizes,
        scene: groups,
    }
}
