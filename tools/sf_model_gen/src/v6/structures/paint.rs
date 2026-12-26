//! Painting a structure and its states into **one shared image** (WP11.12l-0): the levels of the five files are joined
//! (a triangle that several states share, the same corners and material, is charted once), charted and painted with
//! the props painter (its AO, cast against the geometry every file that shares a triangle has, see [`PaintedSet::scene_of`];
//! the kit's layers; the team mask), and every file gets the same PNG with its own texture
//! coordinates into it. Soot is painted per texel into the charts a state owns alone; the tone of a debris or rubble chunk is written as
//! `COLOR_0` (tone / 1000, the engine multiplies it in).

use std::collections::BTreeMap;

use super::geom::{Spot, shade_of};
use crate::kit::{Model, P, Tri};
use crate::paint::charts::{FlatLevel, FlatTri, NodeInfo};
use crate::paint::{self, out};
use crate::v6::props::paint::{AoScenes, Baked, PaintCfg, bake};

/// The painted set: one PNG and a GLB per model, in the order given. The GLBs do not embed the PNG: each names it
/// as a sibling file `png_name` (`<stem of the first model>_basecolor.png`, WP11.12l-3), written once beside them.
pub struct PaintedSet {
    pub png: Vec<u8>,
    pub png_name: String,
    pub side: u32,
    pub glbs: Vec<(String, Vec<u8>)>,
    /// Per model and level: the index of every triangle in the joined level (tests read it).
    pub index: Vec<Vec<Vec<usize>>>,
    /// Triangles per joined level.
    pub joined: [usize; 3],
    /// Per joined level and triangle: the id of the scene its ambient occlusion is cast against ([`Self::scene_of`]).
    pub scene: Vec<Vec<usize>>,
    /// Per scene id: the set of files (bit `i` is file `i`) whose LOD0 geometry the scene is made of. A scene of one
    /// file is that file's whole LOD0; a scene of several is the triangles all of them have (what a triangle shared by
    /// those files can be occluded by in every one of them: a yard prop another state lacks leaves no shadow).
    pub scene_files: Vec<u8>,
    /// How sharp the image is on the surfaces, per level ([`Density`]).
    pub density: [Density; 3],
    /// The share of the image the charts (gutters included) cover, per mille.
    pub used_permille: i32,
}

impl PaintedSet {
    /// The files whose common geometry occludes triangle `tri` of joined level `lod`.
    pub fn scene_of(&self, lod: usize, tri: usize) -> u8 {
        self.scene_files[self.scene[lod][tri]]
    }
}

/// Texels per metre of the charted triangles of one joined level: the linear density `sqrt(uv area x side^2 / world
/// area)` of each triangle that has a chart, as the 10th percentile, the median and the 90th (a triangle whose texture
/// is stretched or squeezed shows in the tails).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Density {
    pub charted: usize,
    pub hidden: usize,
    pub p10: i32,
    pub median: i32,
    pub p90: i32,
}

fn density(
    atlas: &crate::paint::charts::Atlas,
    lod: usize,
    level: &FlatLevel,
    side: u32,
) -> Density {
    let mut v: Vec<i32> = Vec::new();
    let mut hidden = 0;
    let s2 = f64::from(side) * f64::from(side);
    for (i, t) in level.tris.iter().enumerate() {
        let uv = atlas.corner_uv(lod, i, &t.v);
        let area_uv = f64::from(
            (uv[1][0] - uv[0][0]) * (uv[2][1] - uv[0][1])
                - (uv[1][1] - uv[0][1]) * (uv[2][0] - uv[0][0]),
        )
        .abs()
            / 2.0;
        let n = Tri {
            v: t.v,
            mat: t.mat,
            tone: t.tone,
            lathed: t.lathed,
        }
        .normal();
        let world = (n.iter().map(|c| (*c as f64).powi(2)).sum::<f64>()).sqrt() / 2.0 / 1.0e6;
        if area_uv * s2 < 1.0e-9 || world < 1.0e-9 {
            hidden += 1;
            continue;
        }
        v.push((area_uv * s2 / world).sqrt() as i32);
    }
    v.sort_unstable();
    let at = |q: usize| {
        v.get((v.len().saturating_sub(1)) * q / 100)
            .copied()
            .unwrap_or(0)
    };
    Density {
        charted: v.len(),
        hidden,
        p10: at(10),
        median: at(50),
        p90: at(90),
    }
}

/// Corners, material, and the model whose soot darkens the triangle (0 for none: shared between the files).
type Key = ([P; 3], u8, u8);

/// The props painter's settings for an image of `side`, and its config with the structures' surfaces added.
pub fn configs(c: &super::Config, side: u32) -> (PaintCfg, paint::Config) {
    let mut cfg = PaintCfg::shipped();
    cfg.team_paint = Some(c.team.paint);
    for m in c.materials.iter().chain(&c.ruin.materials) {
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
    assert!(models.len() <= 8, "at most eight files share an image");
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
    let n = models.len();
    let mut joined: Vec<FlatLevel> = Vec::new();
    let mut index: Vec<Vec<Vec<usize>>> = vec![Vec::new(); models.len()];
    let mut owners: Vec<Vec<u8>> = Vec::new();
    let mut members: Vec<Vec<u8>> = Vec::new();
    for lod in 0..3 {
        let mut keys: BTreeMap<Key, usize> = BTreeMap::new();
        let mut tris: Vec<FlatTri> = Vec::new();
        let mut owner: Vec<u8> = Vec::new();
        let mut member: Vec<u8> = Vec::new();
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
                    let id = *keys.entry((t.v, t.mat.0, own)).or_insert_with(|| {
                        tris.push(FlatTri {
                            node: usize::from(own),
                            local: tris.len(),
                            ..t.clone()
                        });
                        owner.push(own);
                        member.push(0);
                        tris.len() - 1
                    });
                    member[id] |= 1 << mi;
                    id
                })
                .collect();
            index[mi].push(ids);
        }
        owners.push(owner);
        members.push(member);
        joined.push(FlatLevel {
            // One node per owner (0: shared by files; i + 1: charted for file i alone): the atlas builder keeps the
            // triangles of a node in charts of their own and picks the chart of a coarser level's triangle among its
            // node's, so a shared triangle never lands in the chart of its soot-darkened twin (WP11.12l-2).
            nodes: (0..=n)
                .map(|o| NodeInfo {
                    name: if o == 0 {
                        "body".into()
                    } else {
                        format!("own{o}")
                    },
                    origin: [0, 0, 0],
                    parent: None,
                    tris: tris.iter().filter(|t| t.node == o).count(),
                })
                .collect(),
            tris,
        });
    }
    let sizes = [0, 1, 2].map(|l| joined[l].tris.len());
    let shade = |lod: usize, tri: usize, p: P| match owners[lod][tri] {
        0 => 1000,
        o => shade_of(&spots[usize::from(o) - 1], p),
    };
    // Ambient occlusion: a triangle charted for one file (its soot, or no other file has it) is occluded by that file's
    // whole LOD0; a triangle several files share by the triangles all of those files have, so what only some of them
    // have (a yard prop, the debris or rubble of a state) never shades a texel another of them shows.
    let mut scene_files: Vec<u8> = (0..n).map(|i| 1u8 << i).collect();
    for m in members.iter().flatten().copied() {
        if m.count_ones() > 1 && !scene_files.contains(&m) {
            scene_files.push(m);
        }
    }
    let present: Vec<std::collections::BTreeSet<([P; 3], u8)>> = flat
        .iter()
        .map(|f| f[0].tris.iter().map(|t| (t.v, t.mat.0)).collect())
        .collect();
    let scenes: Vec<Vec<[P; 3]>> = scene_files
        .iter()
        .map(|&mask| {
            let first = mask.trailing_zeros() as usize;
            flat[first][0]
                .tris
                .iter()
                .filter(|t| {
                    (0..n)
                        .filter(|i| mask >> i & 1 == 1)
                        .all(|i| present[i].contains(&(t.v, t.mat.0)))
                })
                .map(|t| t.v)
                .collect()
        })
        .collect();
    let group: Vec<Vec<usize>> = (0..3)
        .map(|lod| {
            (0..sizes[lod])
                .map(|j| {
                    let file = match owners[lod][j] {
                        0 => members[lod][j],
                        o => 1 << (o - 1),
                    };
                    scene_files
                        .iter()
                        .position(|&m| m == file)
                        .expect("every file set has a scene")
                })
                .collect()
        })
        .collect();
    let ao = AoScenes {
        scenes,
        group: group.clone(),
    };
    let Baked {
        atlas,
        rgba,
        levels,
    } = bake(materials, joined, &cfg, &pc, 0, Some(&shade), Some(ao));
    let density_of = [0, 1, 2].map(|l| density(&atlas, l, &levels[l], side));
    let used_permille = (atlas.used_share() * 1000.0) as i32;
    let png = out::png_bytes(side, &rgba);
    let crease = cfg.crease_cos_permille as f32 / 1000.0;
    let png_name = format!("{}_basecolor.png", models[0].stem);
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
                out::ImageSrc::Sibling(&png_name),
                crease,
                None,
            );
            (format!("{}.glb", m.stem), glb)
        })
        .collect();
    PaintedSet {
        png,
        png_name,
        side,
        glbs,
        index,
        joined: sizes,
        scene: group,
        scene_files,
        density: density_of,
        used_permille,
    }
}
