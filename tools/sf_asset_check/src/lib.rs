//! Checks delivered `.glb` models against the art brief (PLAN.md section 10,
//! `docs/conventions.md` section 12).
//!
//! ```text
//! cargo run -p sf_asset_check -- assets/set_v3
//! cargo run -p sf_asset_check -- --format markdown assets/set_v3/veyran_scout.glb
//! ```
//!
//! # What is checked, per file
//!
//! | rule id | what | severity |
//! |---|---|---|
//! | `file-name`, `class`, `faction` | `<faction>_<role>.glb`; the role gives the budget class (`unit_defs.ron` category, else `wreck_*`, `tree_*`, `rock_*`, `rubble_*`, `fence`, `cliff_edge`) | fail, fail, warn |
//! | `glb`, `engine-load` | a valid glTF 2.0 binary that `sf_render::glb::load_glb` accepts with front +X, up +Y, 1 m | fail |
//! | `lod-roots` | roots `<id>_LOD0`, `_LOD1`, `_LOD2` named after the file, in the default scene or one scene per LOD named `LOD0`..`LOD2` (same reading as the engine loader) | fail (extra LODs warn) |
//! | `lod-structure`, `lod-origin` | the same node tree and the same root transform in every LOD | fail |
//! | `lod-size` | LOD1/LOD2 bounds against LOD0: more than 10 % of the longest side apart | warn |
//! | `budget`, `lod-triangles` | triangles per LOD within the class budget; fewer per level | fail, warn |
//! | `materials`, `textures` | at most 6 materials (emissive warns); base-colour textures within the class budget: largest side infantry/vehicle/decor/wreck 1024, building 2048; at most 2 (infantry) or 4 distinct textures per file; images the engine does not read warn | fail |
//! | `team`, `team-share` | `team` present for faction models (a team mask in the texture counts, WP11.7c), absent for neutral ones; 20 to 40 % of the top-down view of LOD0 (LOD1/2: warn) | fail |
//! | `team-mask` | the team mask (alpha channel of the base-colour texture) marks 3 to 18 % of the visible texels (those the LOD0 UVs cover); counted in the texture budget already, it is the same image; also a warning for an alpha below 255 that never goes below 128 (no mask, but the shader blends it) | warn |
//! | `ground` | lowest point `Y = 0` within 5 cm, warn to 30 cm, then fail; a vessel: the waterline is inside the hull | warn / fail |
//! | `orientation` | vehicles and wrecks longer along X than Z; infantry higher than wide | fail |
//! | `nodes`, `fx-nodes` | infantry `torso head arm_l arm_r leg_l leg_r` (`_2` for two figures); vehicles and wrecks `hull` -> `turret` -> `barrel` (a wreck may lack its turret or have it lying off the hull, directly under the root); wrecks empty `fx_smoke_*` and `fx_fire_*` | fail |
//! | `origin`, `footprint` | the origin under the middle of the footprint; an ore field fits one 4 m cell | warn |
//!
//! The geometry (triangles, bounds, team flag, top-down view) comes from the
//! engine's own loader, so the check sees what the game draws. The top-down
//! share rasterises the LOD0 triangles on the ground plane and takes the
//! topmost triangle per pixel ([`raster`]).
//!
//! Budgets (LOD0/LOD1/LOD2): infantry 1500/320/60 (LOD0 raised from 800 by
//! the orchestrator, see `assets/set_v3/README.md`; LOD1 from 250 in WP11.13a,
//! so every end the camera sees into can be closed there), two-figure units
//! twice that; the other classes are in [`class::budget`].

pub mod check;
pub mod class;
pub mod cli;
pub mod doc;
pub mod geom;
pub mod raster;
pub mod report;

pub use check::{Checker, FileReport, Finding, Severity, SkinFacts, Status};
