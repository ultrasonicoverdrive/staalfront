//! Window panes of painted models (WP11.11r, `docs/rules/light_look.md`, "Windows").
//!
//! A painted model has one image and one material, so its glass cannot be told from the file.
//! `assets/config/window_panes.ron` (written from the model recipes) lists a box per pane; the corners
//! of an upright triangle that lies wholly in one get the team weight `-(1 + code)`, which `scene.wgsl` reads as
//! "glass of that pane, at this place on it" ([`code`]). The vertex layout, the draw calls and the models stay as they are.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use glam::Vec3;

use crate::glb::LoadedModel;

/// The shipped table, compiled in like the other tables.
const EMBEDDED: &str = include_str!("../../../assets/config/window_panes.ron");

/// The slack of a box, metres: the file holds millimetres.
const SLACK: f32 = 0.002;

type Mm = (i32, i32, i32);

fn table() -> &'static BTreeMap<String, Vec<(Mm, Mm)>> {
    static TABLE: OnceLock<BTreeMap<String, Vec<(Mm, Mm)>>> = OnceLock::new();
    TABLE.get_or_init(|| ron::from_str(EMBEDDED).expect("assets/config/window_panes.ron"))
}

/// The files that have panes, by their path under `assets/`.
pub fn files() -> impl Iterator<Item = &'static str> {
    table().keys().map(String::as_str)
}

/// The number of panes of the model file `path` (under `assets/`).
pub fn panes_of(path: &str) -> usize {
    table().get(path).map_or(0, Vec::len)
}

/// What the shader reads of a pane corner: `barred * 16384 + pane * 256 + u * 16 + v`, `u` and `v` the place
/// on the pane in fifteenths (`v` up). `barred`: the opening has no painted frame and gets two uprights and a crossbar.
fn code(barred: bool, pane: usize, u: f32, v: f32) -> f32 {
    let step = |f: f32| (f.clamp(0.0, 1.0) * 15.0).round();
    f32::from(u8::from(barred)) * 16384.0 + pane as f32 * 256.0 + step(u) * 16.0 + step(v)
}

/// Mark the panes of the model loaded from `path` (under `assets/`); a file without panes is left alone.
/// The model must still have the size it has in the file.
pub fn mark_file(model: &mut LoadedModel, path: &str) {
    let Some(panes) = table().get(path) else {
        return;
    };
    // The Veyran openings are painted dark; the Meridian glass has its frame in the texture.
    let barred = path.contains("veyran");
    let m = |(x, y, z): Mm| Vec3::new(x as f32, y as f32, z as f32) / 1000.0;
    let boxes: Vec<(Vec3, Vec3)> = panes
        .iter()
        .map(|&(lo, hi)| (m(lo) - SLACK, m(hi) + SLACK))
        .collect();
    for level in &mut model.levels {
        for part in &mut level.parts {
            let rest = part.rest;
            let mesh = Arc::make_mut(&mut part.mesh);
            let at: Vec<Vec3> = mesh
                .vertices
                .iter()
                .map(|v| rest.transform_point3(Vec3::from_array(v.position)))
                .collect();
            for tri in mesh.indices.chunks_exact(3) {
                // Upright faces only: no pane faces up, and the top edge of a pane is no window.
                let flat = |axis: usize| {
                    let first = at[tri[0] as usize][axis];
                    tri.iter()
                        .all(|&i| (at[i as usize][axis] - first).abs() < 0.001)
                };
                if !flat(0) && !flat(2) {
                    continue;
                }
                let found = boxes.iter().position(|&(lo, hi)| {
                    tri.iter().all(|&i| {
                        let p = at[i as usize];
                        p.cmpge(lo).all() && p.cmple(hi).all()
                    })
                });
                if let Some(pane) = found {
                    let (lo, hi) = (boxes[pane].0 + SLACK, boxes[pane].1 - SLACK);
                    let size = (hi - lo).max(Vec3::splat(0.001));
                    for &i in tri {
                        let f = (at[i as usize] - lo) / size;
                        let u = if size.x >= size.z { f.x } else { f.z };
                        mesh.vertices[i as usize].color[3] = -(1.0 + code(barred, pane, u, f.y));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glb::{AxisConvention, load_glb_file};

    /// Every pane of the table is found in the model the game loads, and only living states have panes.
    #[test]
    fn every_pane_of_the_table_marks_triangles_of_its_model() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut models = 0;
        assert!(table().values().all(|p| p.len() <= 64));
        assert_eq!(code(true, 2, 1.0, 0.0), 16384.0 + 512.0 + 240.0);
        assert_eq!(code(false, 0, 0.0, 2.0), 15.0);
        for file in files() {
            let dead = ["_foundation", "_scaffolding", "_ruin"];
            assert!(!dead.iter().any(|d| file.contains(d)), "{file}");
            let mut model = load_glb_file(&assets.join(file), &AxisConvention::ENGINE).unwrap();
            mark_file(&mut model, file);
            for level in &model.levels[..1] {
                let mut seen = vec![false; panes_of(file)];
                for v in level.parts.iter().flat_map(|p| &p.mesh.vertices) {
                    if v.color[3] < 0.0 {
                        let code = (-v.color[3] - 1.0) as usize;
                        assert_eq!(code >= 16384, file.contains("veyran"), "{file}");
                        seen[code / 256 % 64] = true;
                    }
                }
                // A break can leave a splinter of a pane a few centimetres big, with no face to mark.
                let missing = seen
                    .iter()
                    .zip(&table()[file])
                    .filter(|&(seen, &((x, y, z), (a, b, c)))| {
                        !*seen && (y - b).abs() >= 100 && ((x - a).abs().max((z - c).abs()) >= 100)
                    })
                    .count();
                assert_eq!(missing, 0, "{file}: panes without a triangle");
            }
            models += 1;
        }
        assert!(models >= 9, "{models} models with panes");
    }
}
