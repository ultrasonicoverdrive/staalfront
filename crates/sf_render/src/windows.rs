//! Window panes of painted models (WP11.11r, `docs/rules/light_look.md`, "Windows").
//!
//! A painted model has one image and one material, so its glass cannot be told from the file.
//! `assets/config/window_panes.ron` (written from the model recipes) lists a box per pane; the corners
//! of a triangle that lies wholly in one, flat across its thin side (the face, not an edge), get the team weight `-(1 + pane)`, which `scene.wgsl` reads as
//! "glass of that pane". The vertex layout, the draw calls and the models stay as they are.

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

/// Mark the panes of the model loaded from `path` (under `assets/`); a file without panes is left alone.
/// The model must still have the size it has in the file.
pub fn mark_file(model: &mut LoadedModel, path: &str) {
    let Some(panes) = table().get(path) else {
        return;
    };
    let m = |(x, y, z): Mm| Vec3::new(x as f32, y as f32, z as f32) / 1000.0;
    // Per pane its box and the axis it is thinnest along.
    let boxes: Vec<(Vec3, Vec3, usize)> = panes
        .iter()
        .map(|&(lo, hi)| {
            let size = m(hi) - m(lo);
            let thin = (0..3)
                .min_by(|&a, &b| size[a].total_cmp(&size[b]))
                .unwrap_or(0);
            (m(lo) - SLACK, m(hi) + SLACK, thin)
        })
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
                let found = boxes.iter().position(|&(lo, hi, thin)| {
                    let first = at[tri[0] as usize][thin];
                    tri.iter().all(|&i| {
                        let p = at[i as usize];
                        p.cmpge(lo).all() && p.cmple(hi).all() && (p[thin] - first).abs() < 0.001
                    })
                });
                if let Some(pane) = found {
                    for &i in tri {
                        mesh.vertices[i as usize].color[3] = -(1.0 + pane as f32);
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
        for file in files() {
            let dead = ["_foundation", "_scaffolding", "_ruin"];
            assert!(!dead.iter().any(|d| file.contains(d)), "{file}");
            let mut model = load_glb_file(&assets.join(file), &AxisConvention::ENGINE).unwrap();
            mark_file(&mut model, file);
            for level in &model.levels[..1] {
                let mut seen = vec![false; panes_of(file)];
                for v in level.parts.iter().flat_map(|p| &p.mesh.vertices) {
                    if v.color[3] < 0.0 {
                        seen[(-v.color[3]) as usize - 1] = true;
                    }
                }
                let missing = seen.iter().filter(|s| !**s).count();
                assert_eq!(missing, 0, "{file}: panes without a triangle");
            }
            models += 1;
        }
        assert!(models >= 9, "{models} models with panes");
    }
}
