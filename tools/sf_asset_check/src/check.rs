//! The rules: one `.glb` against the art brief.
//!
//! Every finding has a rule id (the word in the report), a severity and a
//! message. **Fail** = the file breaks a rule of the brief that can be
//! measured; **warn** = a tolerance or a heuristic that a person should look
//! at. The thresholds are the constants below.

use std::path::Path;

use glam::Vec3;
use sf_data::units::UnitDefs;
use sf_render::glb::{AxisConvention, LoadedModel, load_glb_in};
use sf_render::texture::BaseTexture;

use crate::class::{
    Class, Classified, Faction, ModelName, TWO_FIGURE_ROLES, budget, classify, parse_file_name,
    texture_budget,
};
use crate::doc::{DocInfo, LodRoot, NodeInfo, inspect};
use crate::geom::{LevelGeom, MaskGeom};
use crate::raster::{top_down, top_down_mask};

/// Levels of detail the brief asks for: `_LOD0`, `_LOD1`, `_LOD2`.
pub const LODS: usize = 3;
/// At most this many materials per model.
pub const MAX_MATERIALS: usize = 6;
/// Decor (WP11.12o: the map props of set v6, vertex-coloured, several greens, barks, stones and roof colours) may
/// carry twice as many. A model declares only the materials a triangle uses.
pub const MAX_MATERIALS_DECOR: usize = 12;
/// The `team` material covers this share of the top-down visible area of LOD0.
pub const TEAM_SHARE: (f64, f64) = (0.20, 0.40);
/// The team mask in a base-colour texture (WP11.7c) covers this share of the texels the UVs
/// actually use. A documented start value, not final (`docs/art-style.md`): below 3 % the
/// player colour is a speck at game distance, above 18 % the texture is mostly flat player
/// colour and the uniform loses its own look. The upper edge was 25 % until the gate change G-C1 of
/// 17-12-2026 (`docs/art-style.md`): the concepts show a muted team colour, about 8-15 % of the top-down
/// view, so the likeness vehicles aim at 10-18 %.
pub const TEAM_MASK_SHARE: (f64, f64) = (0.03, 0.18);
/// The team mask as the game camera sees it (WP11.8a): the share of the top-down view of a LOD
/// whose texel is a team texel. The texel share above says how much of the image is mask; this says
/// whether the mask is on surfaces that face up, where the player sees it. A documented start value,
/// not final. The 5 % floor was set from the two spikes (the soldier 10.6 % and the tank 13.5 % of
/// LOD0), while the `team` material band is 20-40 %: revisit it when the vehicle set comes (WP11.8d).
/// Below 5 % (a quarter of the 20 % a `team` material needs) the player colour is a speck
/// from the game camera even if the texture is full of mask; above 40 % (the top of the `team`
/// material's range) the unit is mostly flat player colour. The measured models sit at 10.6 % (the
/// MakeHuman soldier) and 13.5 % (the spike tank) of LOD0.
/// G-C1 (17-12-2026) holds the set v6 vehicles to 10-18 % of LOD0 in `tools/sf_model_gen/tests/vehicles.rs`, not
/// here: the band is for every masked asset, and the WP11.12a painted tank (37 %) and the `dev_anim_v1` rifleman (9.2 %)
/// sit outside 10-18 %.
pub const TEAM_MASK_TOP_SHARE: (f64, f64) = (0.05, 0.40);

/// Whether a top-down mask share is inside [`TEAM_MASK_TOP_SHARE`], the edges included.
pub fn mask_top_share_ok(share: f64) -> bool {
    (TEAM_MASK_TOP_SHARE.0..=TEAM_MASK_TOP_SHARE.1).contains(&share)
}
/// The team texels (alpha < 128) of a mask should keep their colour: a mean of the three sRGB
/// channels below this (of 255) means the PNG saver dropped the colour under alpha 0 (the
/// player colour would then be drawn black). A warning, not a failure.
pub const TEAM_MASK_MIN_BRIGHTNESS: f64 = 16.0;
/// The lowest point may be this far (metres) from `Y = 0` without a remark.
pub const GROUND_OK: f32 = 0.05;
/// Beyond [`GROUND_OK`] up to here is a warning, past it a failure.
pub const GROUND_WARN: f32 = 0.30;
/// A part of the bridge kit (role `bridge_*`, WP11.19b) is drawn from the deck top (Y = 0) down to below the water
/// on purpose; it may reach this far (metres) below Y = 0, and no further.
pub const BRIDGE_DEPTH: f32 = 1.20;

/// Whether `role` is a part of the pontoon bridge kit (`bridge_side*`, `bridge_float_end`, `bridge_ramp_cheek`), not the
/// old `bridge_segment` of sets v3 and v5, which keeps the ground rule.
fn is_bridge_kit(role: &str) -> bool {
    role.starts_with("bridge_side") || role == "bridge_float_end" || role == "bridge_ramp_cheek"
}
/// A LOD whose bounds differ from LOD0 by more than this share of LOD0's
/// longest side is a warning (the brief says "same size" but a simpler LOD
/// cannot be identical, so this is a tolerance for a person to judge).
pub const SIZE_WARN: f32 = 0.10;
/// The middle of the footprint may be this share of the longer side away from
/// the origin before it is a warning.
pub const ORIGIN_WARN: f32 = 0.40;
/// One cell of the playfield (B12); an ore field must fit in one.
pub const CELL_METRES: f32 = 4.0;

/// The nodes of a figure (a second figure adds `_2` to each).
pub const FIGURE_NODES: [&str; 6] = ["torso", "head", "arm_l", "arm_r", "leg_l", "leg_r"];

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Warn,
    Fail,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub severity: Severity,
    /// Short id of the rule: `budget`, `team-share`, ...
    pub rule: &'static str,
    pub message: String,
}

/// Overall verdict of one file.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Pass,
    Warn,
    Fail,
}

impl Status {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Warn => "WARN",
            Self::Fail => "FAIL",
        }
    }
}

/// What was measured, for the one-line summary of a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub class: Option<Class>,
    pub pair: bool,
    pub vessel: bool,
    /// Triangles per LOD, as the engine loader sees them.
    pub triangles: Vec<u32>,
    pub budget: Option<[u32; 3]>,
    pub materials: usize,
    /// Distinct base-colour textures over all LODs and the largest side of any (0 without).
    pub textures: usize,
    pub texture_side: u32,
    /// A skinned model (WP11.7e-1): its joints and the baked animation texture (width, height in
    /// texels, bytes); `None` for a rigid model. The baked texture counts in the texture budget.
    pub skin: Option<SkinFacts>,
    /// Team share of the top-down view per LOD (only for models with a team material).
    pub team_share: Vec<Option<f64>>,
    /// Share of the visible texels (those a LOD0 triangle's UVs cover) that the team mask
    /// marks, over all masked textures; `None` when no texture carries a mask.
    pub mask_share: Option<f64>,
    /// Share of the top-down view of each LOD that is a team texel of the mask (WP11.8a): the
    /// player colour as the game camera sees it. Empty when no texture carries a mask.
    pub mask_top_share: Vec<Option<f64>>,
    /// Bounding box of LOD0 in engine axes.
    pub bounds: Option<(Vec3, Vec3)>,
}

/// What a skinned model brings (WP11.7e-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkinFacts {
    pub joints: u32,
    pub clips: usize,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileReport {
    pub file: String,
    pub facts: Facts,
    pub findings: Vec<Finding>,
}

impl FileReport {
    fn new(file: &str) -> Self {
        Self {
            file: file.to_owned(),
            facts: Facts::default(),
            findings: Vec::new(),
        }
    }

    fn add(&mut self, severity: Severity, rule: &'static str, message: String) {
        self.findings.push(Finding {
            severity,
            rule,
            message,
        });
    }

    fn fail(&mut self, rule: &'static str, message: String) {
        self.add(Severity::Fail, rule, message);
    }

    fn warn(&mut self, rule: &'static str, message: String) {
        self.add(Severity::Warn, rule, message);
    }

    pub fn status(&self) -> Status {
        match self.findings.iter().map(|f| f.severity).max() {
            None => Status::Pass,
            Some(Severity::Warn) => Status::Warn,
            Some(Severity::Fail) => Status::Fail,
        }
    }

    /// Whether any finding has this rule id.
    pub fn has(&self, rule: &str) -> bool {
        self.findings.iter().any(|f| f.rule == rule)
    }

    /// Whether a failure (not a warning) has this rule id.
    pub fn failed(&self, rule: &str) -> bool {
        self.findings
            .iter()
            .any(|f| f.rule == rule && f.severity == Severity::Fail)
    }
}

/// Checks files; holds the unit definitions that give roles their class.
pub struct Checker {
    defs: UnitDefs,
}

impl Checker {
    pub fn new(defs: UnitDefs) -> Self {
        Self { defs }
    }

    /// With the `unit_defs.ron` compiled into `sf_data`.
    pub fn embedded() -> Self {
        Self::new(UnitDefs::embedded())
    }

    /// Read and check a file; an unreadable file is a failure of rule `io`.
    pub fn check_path(&self, path: &Path) -> FileReport {
        let file = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into(),
        );
        match std::fs::read(path) {
            Ok(bytes) => self.check_bytes_in(&file, &bytes, path.parent()),
            Err(e) => {
                let mut report = FileReport::new(&file);
                report.fail("io", format!("cannot read {}: {e}", path.display()));
                report
            }
        }
    }

    /// Check the bytes of a file called `file_name`.
    pub fn check_bytes(&self, file_name: &str, bytes: &[u8]) -> FileReport {
        self.check_bytes_in(file_name, bytes, None)
    }

    /// Check the bytes of a file called `file_name` that lies in `dir`: an external base-colour image (a bare `.png`
    /// name, `sf_render::glb::sibling_image_name`) is read from there as the engine's `load_glb_file` does
    /// (WP11.12l-3). `None` refuses every image URI, as [`Self::check_bytes`].
    pub fn check_bytes_in(&self, file_name: &str, bytes: &[u8], dir: Option<&Path>) -> FileReport {
        let mut run = Run {
            report: FileReport::new(file_name),
            name: None,
            classified: None,
        };
        run.go(&self.defs, file_name, bytes, dir);
        run.report
    }
}

struct Run {
    report: FileReport,
    name: Option<ModelName>,
    classified: Option<Classified>,
}

impl Run {
    fn go(&mut self, defs: &UnitDefs, file_name: &str, bytes: &[u8], dir: Option<&Path>) {
        self.name_and_class(defs, file_name);
        let doc = match inspect(bytes) {
            Ok(doc) => doc,
            Err(e) => {
                self.report.fail("glb", e);
                return;
            }
        };
        let roots = self.lod_roots(&doc);
        if roots.iter().all(Option::is_some) {
            self.lod_structure(&roots);
        }
        self.materials(&doc);
        let model = match load_glb_in(bytes, &AxisConvention::ENGINE, dir) {
            Ok(model) => Some(model),
            Err(e) => {
                self.report
                    .fail("engine-load", format!("the engine loader refuses it: {e}"));
                None
            }
        };
        if let Some(m) = &model {
            self.textures(&doc, m);
            self.team_mask(m);
        }
        let geoms: Vec<LevelGeom> = model
            .iter()
            .flat_map(|m| m.levels.iter().map(LevelGeom::from_level))
            .collect();
        if let Some(root0) = roots[0] {
            self.nodes(root0);
        }
        if geoms.is_empty() {
            return;
        }
        self.report.facts.triangles = geoms.iter().map(|g| g.tris.len() as u32).collect();
        self.budgets(roots[0]);
        self.mesh_quality(&geoms);
        self.team(&doc, &geoms);
        self.bounds(&geoms);
    }

    fn name_and_class(&mut self, defs: &UnitDefs, file_name: &str) {
        match parse_file_name(file_name) {
            Ok(name) => self.name = Some(name),
            Err(e) => self.report.fail("file-name", e),
        }
        let Some(name) = &self.name else { return };
        match classify(&name.role, defs) {
            Ok(c) => {
                if c.faction_listed(name.faction) == Some(false) {
                    self.report.warn(
                        "faction",
                        format!(
                            "unit_defs.ron does not give the role {:?} to {}",
                            name.role,
                            name.faction.prefix()
                        ),
                    );
                }
                // A wreck may name its side: it is that side's own tank, burnt out.
                if c.class == Class::Decor
                    && name.faction != Faction::Neutral
                    && c.unit_factions.is_none()
                {
                    self.report.warn(
                        "faction",
                        format!("{} is decor; it belongs under neutral_", name.stem),
                    );
                }
                self.report.facts.class = Some(c.class);
                self.report.facts.vessel = c.vessel;
                self.classified = Some(c);
            }
            Err(e) => self.report.fail("class", e),
        }
    }

    /// The three LOD roots, by level; reports the missing and the odd ones.
    fn lod_roots<'d>(&mut self, doc: &'d DocInfo) -> [Option<&'d LodRoot>; LODS] {
        let mut found: [Option<&LodRoot>; LODS] = [None; LODS];
        if doc.roots.is_empty() {
            self.report
                .fail("lod-roots", "the default scene has no root nodes".into());
        }
        for root in &doc.roots {
            match root.lod {
                None => self.report.fail(
                    "lod-roots",
                    format!("scene root {:?} has no _LOD<n> suffix", root.raw_name),
                ),
                Some(n) if n as usize >= LODS => self.report.warn(
                    "lod-roots",
                    format!("{:?}: the brief has LOD0 to LOD2 only", root.raw_name),
                ),
                Some(n) => {
                    if found[n as usize].is_some() {
                        self.report.fail(
                            "lod-roots",
                            format!("two scene roots are LOD{n} ({:?})", root.raw_name),
                        );
                    } else {
                        found[n as usize] = Some(root);
                    }
                }
            }
            if let Some(name) = &self.name
                && root.base != name.stem
            {
                self.report.fail(
                    "lod-roots",
                    format!(
                        "root {:?} should be named {}_LOD<n> after the file",
                        root.raw_name, name.stem
                    ),
                );
            }
        }
        let stem = self.name.as_ref().map_or("<id>", |n| n.stem.as_str());
        for (n, root) in found.iter().enumerate() {
            if root.is_none() && !doc.roots.is_empty() {
                self.report
                    .fail("lod-roots", format!("{stem}_LOD{n} is missing"));
            }
        }
        found
    }

    /// Identical node structure and root transform in every LOD.
    fn lod_structure(&mut self, roots: &[Option<&LodRoot>; LODS]) {
        let (Some(first), Some(_), Some(_)) = (roots[0], roots[1], roots[2]) else {
            return;
        };
        let base = first.structure();
        for (n, root) in roots.iter().enumerate().skip(1) {
            let Some(root) = root else { continue };
            let other = root.structure();
            if other != base {
                let missing: Vec<&String> = base.iter().filter(|p| !other.contains(p)).collect();
                let extra: Vec<&String> = other.iter().filter(|p| !base.contains(p)).collect();
                self.report.fail(
                    "lod-structure",
                    format!("LOD{n} nodes differ from LOD0: missing {missing:?}, extra {extra:?}"),
                );
            }
            if !same_transform(&first.transform, &root.transform) {
                self.report.fail(
                    "lod-origin",
                    format!(
                        "the root of LOD{n} has another origin (position, rotation or scale) than LOD0"
                    ),
                );
            }
        }
    }

    fn materials(&mut self, doc: &DocInfo) {
        let count = doc.materials.len() + usize::from(doc.unmaterialed_primitive);
        self.report.facts.materials = count;
        let most = match self.classified.as_ref().map(|c| c.class) {
            Some(Class::Decor) => MAX_MATERIALS_DECOR,
            _ => MAX_MATERIALS,
        };
        if count > most {
            self.report
                .fail("materials", format!("{count} materials, at most {most}"));
        }
        if doc.unmaterialed_primitive {
            self.report.warn(
                "materials",
                "a primitive has no material; the default material counts as one".into(),
            );
        }
        for m in doc.materials.iter().filter(|m| m.emissive) {
            self.report.warn(
                "materials",
                format!(
                    "material {:?} has an emissive factor; the engine takes base colour only",
                    m.name.as_deref().unwrap_or("?")
                ),
            );
        }
    }

    /// Base-colour textures (WP11.7b) as the engine loaded them: the distinct
    /// images over all LODs against the class budget. The loader itself
    /// already refused external URIs, non-PNG images and sides above its
    /// limit (that is an `engine-load` failure).
    fn textures(&mut self, doc: &DocInfo, model: &LoadedModel) {
        let mut seen: Vec<&BaseTexture> = Vec::new();
        for level in &model.levels {
            for part in &level.parts {
                if let Some(t) = part.mesh.texture.as_deref()
                    && !seen.contains(&t)
                {
                    seen.push(t);
                }
            }
        }
        // The detail images (WP11.11h: normal, roughness, metal; the base image's size) are textures
        // too: they count in the number and their side in the side budget.
        let mut details: Vec<&sf_render::detail::DetailTexture> = Vec::new();
        for part in model.levels.iter().flat_map(|l| &l.parts) {
            if let Some(d) = part.mesh.detail.as_deref()
                && !details.contains(&d)
            {
                details.push(d);
            }
        }
        // The baked animation of a skinned model is a texture too (one per model, shared by its
        // levels): it counts in the number and its longer side in the side budget.
        let baked = model
            .levels
            .iter()
            .flat_map(|l| &l.parts)
            .find_map(|p| p.mesh.animation.as_deref());
        self.report.facts.skin = baked.map(|b| SkinFacts {
            joints: b.joints,
            clips: b.clips.len(),
            width: b.width(),
            height: b.height(),
            bytes: b.gpu_bytes(),
        });
        let baked_side = baked.map(|b| b.width().max(b.height()));
        let side = seen
            .iter()
            .map(|t| t.width().max(t.height()))
            .chain(details.iter().map(|d| d.width().max(d.height())))
            .chain(baked_side)
            .max();
        let count = seen.len() + details.len() + usize::from(baked.is_some());
        self.report.facts.textures = count;
        self.report.facts.texture_side = side.unwrap_or(0);
        // Counted on the file's image indices, not on the decoded content: two identical images
        // that are both base colour are not "unused".
        if doc.images > doc.read_images {
            self.report.warn(
                "textures",
                format!(
                    "{} images, {} used as base colour or detail image (normalTexture); the engine reads no other texture slot",
                    doc.images, doc.read_images
                ),
            );
        }
        let Some(class) = self.classified.as_ref().map(|c| c.class) else {
            if count > 0 {
                self.report.warn(
                    "textures",
                    "no budget class (see `class`), so the texture budget is not checked".into(),
                );
            }
            return;
        };
        let budget = texture_budget(class);
        for t in &seen {
            if t.width().max(t.height()) > budget.max_side {
                self.report.fail(
                    "textures",
                    format!(
                        "a {}x{} texture; the {} budget is {}x{}",
                        t.width(),
                        t.height(),
                        class.name(),
                        budget.max_side,
                        budget.max_side
                    ),
                );
            }
        }
        for d in &details {
            if d.width().max(d.height()) > budget.max_side {
                self.report.fail(
                    "textures",
                    format!(
                        "a {}x{} detail image; the {} budget is {}x{}",
                        d.width(),
                        d.height(),
                        class.name(),
                        budget.max_side,
                        budget.max_side
                    ),
                );
            }
        }
        if let Some(b) = baked
            && b.width().max(b.height()) > budget.max_side
        {
            self.report.fail(
                "textures",
                format!(
                    "the baked animation is {}x{} texels; the {} budget is {}x{}",
                    b.width(),
                    b.height(),
                    class.name(),
                    budget.max_side,
                    budget.max_side
                ),
            );
        }
        if count > budget.max_count {
            self.report.fail(
                "textures",
                format!(
                    "{} textures{}; the {} budget is {}",
                    count,
                    if baked.is_some() {
                        " (the baked animation included)"
                    } else {
                        ""
                    },
                    class.name(),
                    budget.max_count
                ),
            );
        }
    }

    /// The team mask (WP11.7c): the share of the visible texels it marks, against
    /// [`TEAM_MASK_SHARE`]. "Visible" = the texels covered by the UVs of a LOD0 triangle (a
    /// texel under several triangles counts once; team vertices carry zero UVs, so their
    /// triangles are degenerate and add no coverage); a masked texture no LOD0 part uses counts all its texels. The mask is the alpha channel of the base-colour image, so it adds nothing
    /// to the texture budget: `textures` already counts those bytes. A cutout part (alphaMode
    /// MASK, WP11.11g) is left out: its alpha is coverage, not a team mask.
    fn team_mask(&mut self, model: &LoadedModel) {
        let Some(level0) = model.levels.first() else {
            return;
        };
        let mut masked: Vec<&BaseTexture> = Vec::new();
        let mut faint = false;
        for level in &model.levels {
            for part in level.parts.iter().filter(|p| !p.mesh.is_cutout()) {
                if let Some(t) = part.mesh.texture.as_deref() {
                    faint |= t.has_alpha() && !t.has_mask();
                    if t.has_mask() && !masked.contains(&t) {
                        masked.push(t);
                    }
                }
            }
        }
        if faint {
            // The shader blends by the exact alpha, so such an image shifts the colours towards
            // the player colour although it marks no team region.
            self.report.warn(
                "team-mask",
                "a texture has alpha below 255 but never below 128: it marks no team region, yet the shader blends its colour towards the player colour by that alpha; make it fully opaque or paint a real mask".into(),
            );
        }
        if masked.is_empty() {
            return;
        }
        let (mut team, mut visible, mut colour_sum) = (0u64, 0u64, 0u64);
        for t in masked {
            let (w, h) = (t.width() as usize, t.height() as usize);
            let mut covered = vec![false; w * h];
            for part in level0.parts.iter().filter(|p| !p.mesh.is_cutout()) {
                if part.mesh.texture.as_deref() == Some(t) {
                    cover_uv_triangles(&part.mesh, w, h, &mut covered);
                }
            }
            if !covered.contains(&true) {
                covered.fill(true);
            }
            for y in 0..t.height() {
                for x in 0..t.width() {
                    if covered[y as usize * w + x as usize] {
                        visible += 1;
                        if t.is_team_texel(x, y) {
                            team += 1;
                            let at = (y as usize * w + x as usize) * 4;
                            colour_sum += t.rgba()[at..at + 3]
                                .iter()
                                .map(|&c| u64::from(c))
                                .sum::<u64>();
                        }
                    }
                }
            }
        }
        let share = team as f64 / visible.max(1) as f64;
        self.report.facts.mask_share = Some(share);
        self.report.facts.mask_top_share = model
            .levels
            .iter()
            .map(|l| top_down_mask(&MaskGeom::from_level(l)).team_share())
            .collect();
        let (lo, hi) = TEAM_MASK_SHARE;
        let brightness = colour_sum as f64 / (3 * team.max(1)) as f64;
        if team > 0 && brightness < TEAM_MASK_MIN_BRIGHTNESS {
            self.report.warn(
                "team-mask",
                format!(
                    "the team texels are near black (mean {brightness:.0} of 255): the colour under alpha 0 was probably dropped when saving, so the player colour would draw black; keep it (GIMP: save colour values from transparent pixels)"
                ),
            );
        }
        let (top_lo, top_hi) = TEAM_MASK_TOP_SHARE;
        // Only a model whose player colour is the mask alone is judged from above here: one with
        // `team` triangles in LOD0 (a `team` material some part uses) is judged by `team-share`;
        // the measure is still reported for it. A `team` material no part uses gives no team
        // triangles, so it does not hide a mask from this rule (and fails the `team` rule anyway).
        let top_shares = if LevelGeom::from_level(level0).team_triangles() > 0 {
            Vec::new()
        } else {
            self.report.facts.mask_top_share.clone()
        };
        for (n, top) in top_shares.iter().enumerate() {
            let message = match top {
                None => format!("LOD{n} shows nothing from above, so no team mask is seen"),
                Some(t) if !mask_top_share_ok(*t) => format!(
                    "the team mask is {:.1} % of the top-down view of LOD{n}, the brief asks {:.0} to {:.0} %: put it on surfaces that face up",
                    t * 100.0,
                    top_lo * 100.0,
                    top_hi * 100.0
                ),
                Some(_) => continue,
            };
            self.report.warn("team-mask-top", message);
        }
        if share < lo || share > hi {
            self.report.warn(
                "team-mask",
                format!(
                    "the team mask marks {:.1} % of the visible texels, the brief asks {:.0} to {:.0} %",
                    share * 100.0,
                    lo * 100.0,
                    hi * 100.0
                ),
            );
        }
    }

    fn pair(&self, root0: Option<&LodRoot>) -> bool {
        let two_figure_role = self
            .name
            .as_ref()
            .is_some_and(|n| TWO_FIGURE_ROLES.contains(&n.role.as_str()));
        let has_second = root0.is_some_and(|r| {
            FIGURE_NODES
                .iter()
                .any(|n| r.tree.find(&format!("{n}_2")).is_some())
        });
        let infantry = self
            .classified
            .as_ref()
            .is_some_and(|c| c.class == Class::Infantry);
        infantry && (two_figure_role || has_second)
    }

    fn budgets(&mut self, root0: Option<&LodRoot>) {
        let tris = self.report.facts.triangles.clone();
        let Some(class) = self.classified.as_ref().map(|c| c.class) else {
            return;
        };
        let pair = self.pair(root0);
        let limits = budget(class, pair);
        self.report.facts.pair = pair;
        self.report.facts.budget = Some(limits);
        let what = if pair {
            "two-figure infantry".to_owned()
        } else {
            class.name().to_owned()
        };
        for (n, (&t, &limit)) in tris.iter().zip(&limits).enumerate() {
            if t > limit {
                self.report.fail(
                    "budget",
                    format!("LOD{n} has {t} triangles, the {what} budget is {limit}"),
                );
            }
        }
        for n in 1..tris.len() {
            if tris[n] > tris[n - 1] {
                self.report.warn(
                    "lod-triangles",
                    format!(
                        "LOD{n} has more triangles ({}) than LOD{} ({})",
                        tris[n],
                        n - 1,
                        tris[n - 1]
                    ),
                );
            }
        }
    }

    /// Triangles without area and vertices without a normal.
    fn mesh_quality(&mut self, geoms: &[LevelGeom]) {
        let list = |counts: Vec<usize>| {
            counts
                .iter()
                .enumerate()
                .filter(|&(_, &c)| c > 0)
                .map(|(n, c)| format!("LOD{n} {c}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let degenerate = list(geoms.iter().map(|g| g.degenerate).collect());
        if !degenerate.is_empty() {
            self.report.warn(
                "degenerate",
                format!("zero-area triangles ({degenerate}); they use up the budget"),
            );
        }
        let zero = list(geoms.iter().map(|g| g.zero_normals).collect());
        if !zero.is_empty() {
            self.report.warn(
                "normals",
                format!(
                    "vertices with a zero-length normal ({zero}); the lighting is undefined there"
                ),
            );
        }
    }

    fn team(&mut self, doc: &DocInfo, geoms: &[LevelGeom]) {
        let Some(name) = &self.name else { return };
        let has_team = doc.has_team_material();
        // A mask counts as team colour only if some visible texel is a team texel.
        let has_mask = self.report.facts.mask_share.is_some_and(|s| s > 0.0);
        // A wreck belongs to nobody: from the player's height it may not be taken for a living unit (WP11.12n-2).
        if self
            .classified
            .as_ref()
            .is_some_and(|c| c.class == Class::Wreck)
        {
            if has_team || has_mask {
                self.report.fail(
                    "team",
                    "a wreck has a material named team or a team mask: it shows no player colour"
                        .into(),
                );
            }
            return;
        }
        let needs = name.faction.needs_team();
        if !needs {
            if has_team {
                self.report
                    .fail("team", "a neutral object has a material named team".into());
            }
            if has_mask {
                self.report.fail(
                    "team",
                    "a neutral object has a team mask in its texture".into(),
                );
            }
            return;
        }
        if !has_team && has_mask {
            // The team colour comes from the texture only; its share is the `team-mask` rule.
            // The top-down view has no team triangles to measure.
            return;
        }
        if !has_team {
            self.report.fail(
                "team",
                format!(
                    "a {} model needs a material named team (or a team mask in its texture)",
                    name.faction.prefix()
                ),
            );
            return;
        }
        let shares: Vec<Option<f64>> = geoms
            .iter()
            .map(|g| top_down(&g.tris).team_share())
            .collect();
        self.report.facts.team_share.clone_from(&shares);
        let (lo, hi) = TEAM_SHARE;
        for (n, share) in shares.iter().enumerate() {
            let severity = if n == 0 {
                Severity::Fail
            } else {
                Severity::Warn
            };
            let message = match share {
                None => format!("LOD{n} shows nothing from above"),
                Some(s) if geoms[n].team_triangles() == 0 => {
                    format!("LOD{n} has no team triangles ({:.0} %)", s * 100.0)
                }
                Some(s) if *s < lo || *s > hi => format!(
                    "team is {:.1} % of the top-down view of LOD{n}, the brief asks {:.0} to {:.0} %",
                    s * 100.0,
                    lo * 100.0,
                    hi * 100.0
                ),
                Some(_) => continue,
            };
            let rule = if geoms[n].team_triangles() == 0 {
                "team"
            } else {
                "team-share"
            };
            self.report.add(severity, rule, message);
        }
    }

    fn bounds(&mut self, geoms: &[LevelGeom]) {
        let g0 = &geoms[0];
        self.report.facts.bounds = Some((g0.min, g0.max));
        let vessel = self.report.facts.vessel;
        for (n, g) in geoms.iter().enumerate() {
            if vessel {
                if !(g.min.y < 0.0 && g.max.y > 0.0) {
                    self.report.warn(
                        "ground",
                        format!(
                            "vessel LOD{n}: the waterline Y = 0 is not inside the hull (Y {:.2} to {:.2} m)",
                            g.min.y, g.max.y
                        ),
                    );
                }
                continue;
            }
            let bridge = self.name.as_ref().is_some_and(|n| is_bridge_kit(&n.role));
            if bridge {
                if g.min.y < -BRIDGE_DEPTH {
                    self.report.fail(
                        "ground",
                        format!(
                            "LOD{n}: the lowest point is at Y = {:.2} m, a bridge part may reach {BRIDGE_DEPTH} m under the deck top",
                            g.min.y
                        ),
                    );
                }
                continue;
            }
            let off = g.min.y.abs();
            if off > GROUND_OK {
                let message = format!(
                    "LOD{n}: the lowest point is at Y = {:.2} m, the ground is Y = 0",
                    g.min.y
                );
                if off > GROUND_WARN {
                    self.report.fail("ground", message);
                } else {
                    self.report.warn("ground", message);
                }
            }
        }
        let ext = g0.extent();
        let class = self.classified.as_ref().map(|c| c.class);
        match class {
            Some(Class::Vehicle | Class::Wreck) if ext.x <= ext.z => self.report.fail(
                "orientation",
                format!(
                    "the front must be +X: LOD0 is {:.2} m along X but {:.2} m along Z",
                    ext.x, ext.z
                ),
            ),
            Some(Class::Infantry) if ext.y <= ext.x.max(ext.z) => self.report.fail(
                "orientation",
                format!(
                    "infantry must stand along +Y: LOD0 is {:.2} m high but {:.2} m wide",
                    ext.y,
                    ext.x.max(ext.z)
                ),
            ),
            _ => {}
        }
        let larger = ext.x.max(ext.z);
        let centre = (g0.min + g0.max) * 0.5;
        let offset = centre.x.hypot(centre.z);
        if larger > 0.0 && offset > ORIGIN_WARN * larger {
            self.report.warn(
                "origin",
                format!(
                    "the middle of LOD0 is {offset:.2} m from the origin (footprint {larger:.2} m); \
                     the origin belongs under the middle"
                ),
            );
        }
        let ore = self
            .name
            .as_ref()
            .is_some_and(|n| n.role.starts_with("ore_field"));
        if ore && larger > CELL_METRES + GROUND_OK {
            self.report.warn(
                "footprint",
                format!("an ore field is one {CELL_METRES} m cell; LOD0 is {larger:.2} m wide"),
            );
        }
        let longest = ext.max_element();
        if longest > 0.0 {
            for (n, g) in geoms.iter().enumerate().skip(1) {
                let drift = (g.min - g0.min)
                    .abs()
                    .max((g.max - g0.max).abs())
                    .max_element();
                let share = drift / longest;
                let message = format!(
                    "LOD{n} bounds differ from LOD0 by {drift:.2} m ({:.0} % of the longest side)",
                    share * 100.0
                );
                if share > SIZE_WARN {
                    self.report.warn("lod-size", message);
                }
            }
        }
    }

    /// Required node names for the class, on LOD0.
    fn nodes(&mut self, root0: &LodRoot) {
        let Some(class) = self.classified.as_ref().map(|c| c.class) else {
            return;
        };
        let tree = &root0.tree;
        match class {
            Class::Infantry => {
                let missing: Vec<&str> = FIGURE_NODES
                    .iter()
                    .copied()
                    .filter(|n| tree.find(n).is_none())
                    .collect();
                if !missing.is_empty() {
                    self.report.fail(
                        "nodes",
                        format!("infantry nodes missing: {}", missing.join(", ")),
                    );
                }
                if self.pair(Some(root0)) {
                    let missing: Vec<String> = FIGURE_NODES
                        .iter()
                        .map(|n| format!("{n}_2"))
                        .filter(|n| tree.find(n).is_none())
                        .collect();
                    if !missing.is_empty() {
                        self.report.fail(
                            "nodes",
                            format!(
                                "two-figure unit: nodes of the second figure missing: {}",
                                missing.join(", ")
                            ),
                        );
                    }
                }
            }
            Class::Vehicle | Class::Wreck => {
                self.vehicle_nodes(tree, class);
                if class == Class::Wreck {
                    self.fx_nodes(tree);
                }
            }
            Class::Building | Class::Decor => {}
        }
    }

    fn vehicle_nodes(&mut self, tree: &NodeInfo, class: Class) {
        let hull = tree.find("hull");
        if hull.is_none() {
            self.report.fail("nodes", "no node called hull".into());
        }
        let turret = tree.find("turret");
        let barrel = tree.find("barrel");
        // A wreck's turret may lie off the hull (blown off), directly under
        // the root; a living vehicle's turret must hang under the hull.
        let lying_off = class == Class::Wreck && turret.is_some_and(|(_, p)| p.is_none());
        if let Some((_, parent)) = turret
            && parent != Some("hull")
            && !lying_off
        {
            self.report.fail(
                "nodes",
                format!(
                    "turret hangs under {}, the brief has hull -> turret -> barrel",
                    parent.map_or("the root".to_owned(), |p| p.to_owned())
                ),
            );
        }
        if let Some((_, parent)) = barrel
            && parent != Some("turret")
        {
            self.report.fail(
                "nodes",
                format!(
                    "barrel hangs under {}, the brief has hull -> turret -> barrel",
                    parent.map_or("the root".to_owned(), |p| p.to_owned())
                ),
            );
        }
        // The ore of a harvester sinks in its bin: a part of the hull, not of anything that turns.
        if let Some((_, parent)) = tree.find("load")
            && parent != Some("hull")
        {
            self.report.fail(
                "nodes",
                format!(
                    "load hangs under {}, it belongs under hull",
                    parent.unwrap_or("the root")
                ),
            );
        }
        // A wreck may have lost its turret; a vehicle keeps (empty) nodes for it.
        if class == Class::Vehicle && (turret.is_none() || barrel.is_none()) {
            self.report.warn(
                "nodes",
                "a vehicle keeps turret and barrel nodes, empty if it has none".into(),
            );
        }
    }

    fn fx_nodes(&mut self, tree: &NodeInfo) {
        let all = tree.descendants();
        for prefix in ["fx_smoke_", "fx_fire_"] {
            let nodes: Vec<&&NodeInfo> =
                all.iter().filter(|n| n.name.starts_with(prefix)).collect();
            if nodes.is_empty() {
                self.report
                    .fail("fx-nodes", format!("a wreck needs an empty {prefix}* node"));
            }
            for n in nodes.iter().filter(|n| n.has_mesh) {
                self.report.fail(
                    "fx-nodes",
                    format!("{} must be an empty node but has a mesh", n.name),
                );
            }
        }
    }
}

fn same_transform(a: &([f32; 3], [f32; 4], [f32; 3]), b: &([f32; 3], [f32; 4], [f32; 3])) -> bool {
    const EPS: f32 = 1e-4;
    let close = |x: &[f32], y: &[f32]| x.iter().zip(y).all(|(p, q)| (p - q).abs() <= EPS);
    // q and -q are the same rotation.
    let dot: f32 = a.1.iter().zip(&b.1).map(|(p, q)| p * q).sum();
    close(&a.0, &b.0) && close(&a.2, &b.2) && dot.abs() >= 1.0 - EPS
}

/// Mark the texels of a `w` x `h` image whose centre lies inside a UV triangle of `mesh`
/// (a triangle of team vertices has zero UVs, so it is degenerate and adds no coverage). A triangle outside the
/// unit square is moved back by whole tiles (the sampler repeats), so tiled UVs count too.
fn cover_uv_triangles(mesh: &sf_render::mesh::MeshData, w: usize, h: usize, covered: &mut [bool]) {
    if mesh.uvs.len() != mesh.vertices.len() {
        return;
    }
    for tri in mesh.indices.chunks_exact(3) {
        let v = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        // No test for team vertices: the loader gives them zero UVs, a degenerate
        // triangle that the area test below skips.
        let p = v.map(|i| (f64::from(mesh.uvs[i][0]), f64::from(mesh.uvs[i][1])));
        let shift = (
            ((p[0].0 + p[1].0 + p[2].0) / 3.0).floor(),
            ((p[0].1 + p[1].1 + p[2].1) / 3.0).floor(),
        );
        let p = p.map(|(u, t)| ((u - shift.0) * w as f64, (t - shift.1) * h as f64));
        let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
        if area.abs() < 1e-12 {
            continue;
        }
        let min_x = p
            .iter()
            .map(|q| q.0)
            .fold(f64::MAX, f64::min)
            .floor()
            .max(0.0) as usize;
        let max_x = (p
            .iter()
            .map(|q| q.0)
            .fold(f64::MIN, f64::max)
            .ceil()
            .max(0.0) as usize)
            .min(w);
        let min_y = p
            .iter()
            .map(|q| q.1)
            .fold(f64::MAX, f64::min)
            .floor()
            .max(0.0) as usize;
        let max_y = (p
            .iter()
            .map(|q| q.1)
            .fold(f64::MIN, f64::max)
            .ceil()
            .max(0.0) as usize)
            .min(h);
        for y in min_y..max_y {
            for x in min_x..max_x {
                let c = (x as f64 + 0.5, y as f64 + 0.5);
                let edge = |a: (f64, f64), b: (f64, f64)| {
                    ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)) * area.signum()
                };
                if edge(p[0], p[1]) >= 0.0 && edge(p[1], p[2]) >= 0.0 && edge(p[2], p[0]) >= 0.0 {
                    covered[y * w + x] = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_transforms_match_and_others_do_not() {
        let t = ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0]);
        assert!(same_transform(&t, &t));
        let flipped = (t.0, [0.0, 0.0, 0.0, -1.0], t.2);
        assert!(same_transform(&t, &flipped), "q and -q are one rotation");
        let moved = ([0.0, 0.1, 0.0], t.1, t.2);
        assert!(!same_transform(&t, &moved));
        let scaled = (t.0, t.1, [2.0, 1.0, 1.0]);
        assert!(!same_transform(&t, &scaled));
        let h = std::f32::consts::FRAC_1_SQRT_2;
        let turned = (t.0, [0.0, h, 0.0, h], t.2);
        assert!(!same_transform(&t, &turned));
    }

    #[test]
    fn status_is_the_worst_finding() {
        let mut r = FileReport::new("x.glb");
        assert_eq!(r.status(), Status::Pass);
        r.warn("origin", "w".into());
        assert_eq!(r.status(), Status::Warn);
        r.fail("budget", "f".into());
        assert_eq!(r.status(), Status::Fail);
        assert!(r.has("origin") && r.failed("budget") && !r.failed("origin"));
    }
}
