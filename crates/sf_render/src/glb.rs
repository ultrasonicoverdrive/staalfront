//! glTF 2.0 model loading (WP1.10): binary `.glb` files with meshes,
//! base-colour materials and a node hierarchy of parts, converted once to the
//! engine's axes and merged to one mesh per part per level of detail.
//!
//! # Engine convention (`docs/conventions.md`)
//! Metres, `+Y` up, the front of a model along `+X`, the ground at `Y = 0`,
//! right-handed (so a model's right side is `+Z`). Facing 0 points along `+X`
//! and turns towards `+Z` (`instancing::model_matrix`); the sim's 2D `(x, y)`
//! is the render `(x, z)`.
//!
//! # Axis and unit conversion, once, here
//! glTF is right-handed with `+Y` up; the spec puts the front along `+Z`,
//! but asset packs differ (the test pack uses `+X`). An [`AxisConvention`]
//! says where the source has its front and up and how many metres one unit
//! is. The loader turns that into one similarity `S = s * C`, where the rows
//! of the rotation `C` are the source's front, up and right (`front x up`):
//! a source vector `v` becomes `(v . front, v . up, v . right) * s`. Vertices
//! get `S`, normals `C`, and every node matrix `M` becomes `S M S^-1` (its
//! rotation is conjugated, its translation scaled). Because the source is
//! right-handed and `C` is built as front/up/front x up, `det C = +1`: no
//! mirroring, the winding stays counter-clockwise. The renderer and the
//! shaders never correct axes.
//!
//! # Levels, parts and materials
//! Each root node of the scene is one level of detail, named `<model>_LOD<n>`
//! (a single root without a suffix is a one-level model). A file may instead
//! have one scene per level, named `LOD0`, `LOD1`, ... ([`lod_roots`]); that
//! is read as the same model. Below a root, a node
//! without a mesh, or with children, is a **part** (`hull_LOD0`, `turret_LOD0`,
//! `barrel_LOD0`); a mesh node without children (`hull_steel_LOD0`, ...) is
//! merged into the nearest part above it with its transform relative to that
//! part. The exception is a node named `turret`, `barrel` or `load` (after the
//! LOD suffix): it is always a part, even as a childless mesh node, because it
//! has to turn, tilt or sink on its own. So a part split per material becomes **one** vertex/index buffer
//! with the material as a per-vertex colour ([`crate::mesh::Vertex`]): the
//! material named `team` gets team weight 1 (the player colour), every other
//! material its base colour factor. `_LOD<n>` suffixes are stripped from part
//! names. A part named `turret` turns about its local `+Y`, one named
//! `barrel` tilts about its local `+Z`, one named `load` (the ore in a
//! harvester's bin) sinks along its local `-Y` ([`Joint`]).
//!
//! # Base-colour textures (WP11.7b)
//! A material's `baseColorTexture` (PNG in the `BIN` chunk) becomes the part's
//! [`MeshData::texture`], its `TEXCOORD_0` the part's [`MeshData::uvs`]. The
//! final colour is texture x vertex colour (base colour factor x `COLOR_0`).
//! Other texture slots (occlusion, metallic-roughness, emissive) are
//! not read yet.
//!
//! # The detail image (WP11.11h)
//! A material's `normalTexture` is read as the part's [`MeshData::detail`]: **not** a standard
//! normal map but the engine's packed detail image (R, G = tangent-space normal x and y, B =
//! roughness, A = metal, see [`crate::detail`]). So that a standard normal map is never read as
//! one by mistake, the image's `name` must start with `sf_detail`; any other name is refused. It
//! needs a base-colour texture of the same size on the material (and the same `TEXCOORD_0`), and
//! is refused on the `team` material, on a cutout material and when two materials of one part
//! name different ones. Without a `normalTexture` the part has none and renders as before.
//!
//! # The team mask (WP11.7c) (WP11.7c)
//! The alpha channel of the base-colour PNG marks the part of the texture
//! that takes the player colour (mask = `1 - alpha`, see [`crate::texture`]).
//! The glTF way to say "alpha is not transparency" is `alphaMode` `OPAQUE`
//! (the default, and what Blender writes unless the material blends); a
//! texture with a non-opaque texel on a material with `alphaMode` `BLEND`
//! is refused, because the file would then say two things at once.
//! Team vertices (the `team` material) never read the mask.
//!
//! # Cutout foliage (WP11.11g)
//! A material with `alphaMode` `MASK` and a base-colour texture is **cutout**: the texture's
//! alpha is coverage (not the team mask), texels below `alphaCutoff` (glTF default 0.5) are
//! dropped, both faces are drawn (whatever `doubleSided` says) and the part is drawn by the
//! cutout pipeline ([`MeshData::foliage`]). The cutoff must lie in the range of
//! `assets/config/foliage_look.ron` (`cutout.cutoff_min..=cutoff_max`). **`COLOR_0` alpha is the
//! sway weight**: 0 = the vertex stays (a trunk), 1 = it moves the full wind (a leaf tip); without
//! `COLOR_0`, or with a `VEC3` one, the weight is 0. `COLOR_0` rgb still multiplies the colour as
//! baked shading. A part is cutout or opaque-textured, not both (the alpha would mean two things),
//! and a cutout part is rigid: a skin on it is refused.
//!
//! # Not supported (a clear [`GlbError`], never a panic)
//! External or embedded-URI buffers and images (only the GLB `BIN` chunk),
//! images other than PNG or above [`crate::texture::MAX_TEXTURE_SIDE`], a
//! texture on the `team` material or on `TEXCOORD_1`, two textures (or a
//! texture and another untextured material than `team`) in one part, skins,
//! morph targets, animation clips,
//! required extensions, and primitives other than triangle lists. Missing
//! normals are an error too (the test pack has them everywhere).

use std::fmt;
use std::path::Path;
use std::sync::Arc;

use glam::{Mat3, Mat4, Vec3};
use serde::Deserialize;

use crate::detail::DetailTexture;
use crate::mesh::{MeshData, Vertex};
use crate::model::{
    BUILTIN_MESHES, Joint, MAX_LODS, MAX_PARTS, MeshId, ModelBounds, ModelError, ModelLods,
    ModelSet, PartAngles, RigAnchor, RigPart, pose_parts,
};
use crate::skin::{BakedAnimation, SkinVertex};
use crate::texture::BaseTexture;

/// A signed coordinate axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Axis {
    PlusX,
    MinusX,
    PlusY,
    MinusY,
    PlusZ,
    MinusZ,
}

impl Axis {
    pub fn vector(self) -> Vec3 {
        match self {
            Self::PlusX => Vec3::X,
            Self::MinusX => Vec3::NEG_X,
            Self::PlusY => Vec3::Y,
            Self::MinusY => Vec3::NEG_Y,
            Self::PlusZ => Vec3::Z,
            Self::MinusZ => Vec3::NEG_Z,
        }
    }
}

/// Where a source asset has its front and up, and its unit length.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AxisConvention {
    pub front: Axis,
    pub up: Axis,
    /// Metres per source unit (glTF says 1).
    #[serde(default = "one")]
    pub metres_per_unit: f32,
}

fn one() -> f32 {
    1.0
}

impl AxisConvention {
    /// The glTF spec: front `+Z`, up `+Y`, metres.
    pub const GLTF: Self = Self {
        front: Axis::PlusZ,
        up: Axis::PlusY,
        metres_per_unit: 1.0,
    };
    /// Already the engine's axes: front `+X`, up `+Y`, metres (the test pack).
    pub const ENGINE: Self = Self {
        front: Axis::PlusX,
        up: Axis::PlusY,
        metres_per_unit: 1.0,
    };

    /// The rotation part `C` of the conversion: rows front, up, right.
    /// `None` if front and up are not perpendicular or the scale is not
    /// positive.
    pub fn rotation(&self) -> Option<Mat3> {
        let (f, u) = (self.front.vector(), self.up.vector());
        if f.dot(u) != 0.0 || !(self.metres_per_unit.is_finite() && self.metres_per_unit > 0.0) {
            return None;
        }
        let r = f.cross(u);
        // Rows f, u, r: the transpose of the matrix with those columns.
        Some(Mat3::from_cols(f, u, r).transpose())
    }

    /// The full conversion `S = s * C` as an affine matrix, if valid.
    pub fn matrix(&self) -> Option<Mat4> {
        self.rotation()
            .map(|c| Mat4::from_mat3(c) * Mat4::from_scale(Vec3::splat(self.metres_per_unit)))
    }
}

/// Why a model could not be loaded.
#[derive(Debug)]
pub enum GlbError {
    /// The file could not be read.
    Io(String),
    /// Not a valid glTF 2.0 binary (the parser's message).
    Parse(String),
    /// The asset says another glTF version.
    Version(String),
    /// A feature this loader does not handle.
    Unsupported(String),
    /// Well-formed glTF, but not a model this engine can use.
    Invalid(String),
}

impl fmt::Display for GlbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "cannot read model: {e}"),
            Self::Parse(e) => write!(f, "not a valid glTF 2.0 binary: {e}"),
            Self::Version(v) => write!(f, "unsupported glTF version {v} (need 2.x)"),
            Self::Unsupported(what) => write!(f, "unsupported glTF feature: {what}"),
            Self::Invalid(e) => write!(f, "invalid model: {e}"),
        }
    }
}

impl std::error::Error for GlbError {}

/// One part of a loaded level, in engine axes.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedPart {
    /// The node name without its `_LOD<n>` suffix (`hull`, `turret`, ...).
    pub name: String,
    /// Index of the parent part in the level; `None` = the unit itself.
    pub parent: Option<usize>,
    /// Transform from this part's frame to its parent's (or the unit's).
    pub rest: Mat4,
    pub joint: Joint,
    /// All mesh nodes of the part merged, in the part's frame. Shared: a clone of the model, its
    /// [`ModelSet`] and the instancer's set hold the same mesh (WP0.114e); `Arc::make_mut` to change one.
    pub mesh: Arc<MeshData>,
}

/// Node names that mark an anchor: a point of the model that is not drawn but that the game needs
/// the place of (WP5.6b). `muzzle`, `muzzle_l`, ... is where a shot leaves, `fx_smoke`, `fx_fire`, ...
/// where damage smoke and fire (and the smoke and steam of a working building) start, `light_door*` and `light_flood*`
/// where a building's lamps are (WP11.12v; not all of `light_`, which is a part name too). The names are the art brief's, a convention of the model files like the
/// `turret` and `barrel` part names above: part of the format, not a tunable, so they stay in code.
pub const ANCHOR_PREFIXES: [&str; 4] = ["muzzle", "fx_", "light_door", "light_flood"];

/// Whether a node name (without its LOD suffix) is an anchor's.
pub fn is_anchor_name(name: &str) -> bool {
    ANCHOR_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// A named point of a level (WP5.6b), in the frame of a part.
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    /// The node name without its `_LOD<n>` suffix (`muzzle_l`).
    pub name: String,
    /// Index of the part whose frame it is in; `None` = the unit itself. A node whose own parent part
    /// was dropped (no geometry below it) is in the frame of its nearest kept ancestor, with the
    /// matrices of the dropped parts folded into `local`.
    pub parent: Option<usize>,
    /// From the anchor's frame to its parent's, in engine axes.
    pub local: Mat4,
}

/// One level of detail: its parts, parents before children, and its anchors in the order of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedLevel {
    pub parts: Vec<LoadedPart>,
    pub anchors: Vec<Anchor>,
}

/// A loaded model: its levels, finest first.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedModel {
    /// The root name without its `_LOD<n>` suffix.
    pub name: String,
    pub levels: Vec<LoadedLevel>,
}

impl LoadedModel {
    /// The same model `factor` times as big in every direction: vertex
    /// positions and the translations of the part transforms scale, rotations
    /// and normals do not. A uniform scale keeps a turret's yaw and a barrel's
    /// pitch exactly as they were.
    pub fn scaled(&self, factor: f32) -> LoadedModel {
        let mut model = self.clone();
        // The baked clips of a skinned model scale once, shared by all its meshes again.
        let scaled_anim = self
            .levels
            .iter()
            .flat_map(|l| &l.parts)
            .find_map(|p| p.mesh.animation.as_ref())
            .map(|a| Arc::new(a.scaled(factor)));
        for level in &mut model.levels {
            for part in &mut level.parts {
                part.rest.w_axis =
                    (part.rest.w_axis.truncate() * factor).extend(part.rest.w_axis.w);
                let mesh = Arc::make_mut(&mut part.mesh);
                for v in &mut mesh.vertices {
                    v.position = v.position.map(|c| c * factor);
                }
                if mesh.animation.is_some() {
                    mesh.animation = scaled_anim.clone();
                }
            }
            for anchor in &mut level.anchors {
                anchor.local.w_axis =
                    (anchor.local.w_axis.truncate() * factor).extend(anchor.local.w_axis.w);
            }
        }
        model
    }
}

/// `name` without a trailing `_LOD<digits>`, and the number if there was one.
pub fn split_lod_suffix(name: &str) -> (&str, Option<u32>) {
    if let Some(at) = name.rfind("_LOD") {
        let digits = &name[at + 4..];
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return (&name[..at], digits.parse().ok());
        }
    }
    (name, None)
}

/// `name` without a trailing `_LOD<digits>`.
pub fn strip_lod_suffix(name: &str) -> &str {
    split_lod_suffix(name).0
}

/// How a file stores its levels of detail (`docs/conventions.md` section 12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LodLayout {
    /// The default scene holds every LOD root. The layout the art brief
    /// prefers.
    OneScene,
    /// One scene per level, named `LOD0`, `LOD1`, ..., each with one root
    /// node `<model>_LOD<n>`. The same model as [`LodLayout::OneScene`]; the
    /// exporter of art set v4 writes it this way.
    ScenePerLod,
}

/// The level number of a scene named exactly `LOD<digits>`.
fn scene_lod(name: Option<&str>) -> Option<u32> {
    let digits = name?.strip_prefix("LOD")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The LOD root nodes of a document and the layout they were found in.
///
/// - **Scene per LOD:** the document has two or more scenes and every scene
///   is named `LOD<n>`. Each such scene holds exactly one root, named
///   `<model>_LOD<n>` with the same number, and the roots come back in level
///   order. This is read exactly like one scene with all the roots.
/// - **Otherwise:** the roots of the default scene (the first scene if the
///   file names none), in file order.
///
/// A file that mixes scenes named `LOD<n>` with other scenes is not the
/// scene-per-LOD layout; its default scene is read as before.
pub fn lod_roots(doc: &gltf::Document) -> Result<(LodLayout, Vec<gltf::Node<'_>>), GlbError> {
    let scenes: Vec<gltf::Scene<'_>> = doc.scenes().collect();
    let numbers: Vec<Option<u32>> = scenes.iter().map(|s| scene_lod(s.name())).collect();
    if scenes.len() >= 2 && numbers.iter().all(Option::is_some) {
        // Bound the work before the duplicate check below, which is
        // quadratic: a hostile file can hold tens of thousands of scenes.
        if scenes.len() > MAX_LODS {
            return Err(GlbError::Invalid(format!(
                "{} levels of detail (at most {MAX_LODS})",
                scenes.len()
            )));
        }
        let mut found: Vec<(u32, gltf::Node<'_>)> = Vec::new();
        for (scene, n) in scenes.iter().zip(numbers.iter().flatten().copied()) {
            let mut nodes = scene.nodes();
            let (Some(root), None) = (nodes.next(), nodes.next()) else {
                return Err(GlbError::Invalid(format!(
                    "scene LOD{n} must hold exactly one root node"
                )));
            };
            let raw = root.name().unwrap_or("");
            if split_lod_suffix(raw).1 != Some(n) {
                return Err(GlbError::Invalid(format!(
                    "scene LOD{n} holds the root {raw:?}; it must be named <model>_LOD{n}"
                )));
            }
            if found.iter().any(|(m, _)| *m == n) {
                return Err(GlbError::Invalid(format!("two scenes are named LOD{n}")));
            }
            found.push((n, root));
        }
        found.sort_by_key(|(n, _)| *n);
        return Ok((
            LodLayout::ScenePerLod,
            found.into_iter().map(|(_, node)| node).collect(),
        ));
    }
    let scene = doc
        .default_scene()
        .or_else(|| scenes.first().cloned())
        .ok_or_else(|| GlbError::Invalid("the file has no scene".into()))?;
    Ok((LodLayout::OneScene, scene.nodes().collect()))
}

/// A part name that carries a joint (`turret` yaws, `barrel` pitches, `load` sinks), after
/// the LOD suffix is stripped. Such a node is always a part of its own.
fn is_joint_name(name: &str) -> bool {
    matches!(name, "turret" | "barrel" | "load")
}

/// Read and load a `.glb` file. A base-colour image may be a sibling PNG file (WP11.12l-3): an image `uri` that
/// is a bare file name ending in `.png` ([`sibling_image_name`]) is read from the glb's own folder, so the five state
/// files of a structure ship their shared image once.
pub fn load_glb_file(path: &Path, axes: &AxisConvention) -> Result<LoadedModel, GlbError> {
    load_glb_file_with(path, axes, &mut |png| read_sibling_image(png).map(Arc::new))
}

/// Where a sibling PNG's texture comes from, by the path of the file: read from disk
/// ([`read_sibling_image`]) or from the cache of decoded images ([`cache`]).
type ImageSource<'a> = dyn FnMut(&Path) -> Result<Arc<BaseTexture>, GlbError> + 'a;

/// Read and decode a PNG that lies beside a glb, uncached.
fn read_sibling_image(path: &Path) -> Result<BaseTexture, GlbError> {
    let bytes =
        std::fs::read(path).map_err(|e| GlbError::Io(format!("{}: {e}", path.display())))?;
    let texture = BaseTexture::decode(&bytes, Some("image/png"))
        .map_err(|e| GlbError::Unsupported(e.to_string()));
    DECODES.with(|c| {
        let s = c.get();
        c.set(DecodeStats {
            images: s.images + 1,
            ..s
        });
    });
    texture
}

/// [`load_glb_file`] with the source of the sibling images given.
fn load_glb_file_with(
    path: &Path,
    axes: &AxisConvention,
    images: &mut ImageSource<'_>,
) -> Result<LoadedModel, GlbError> {
    let began = std::time::Instant::now();
    let bytes =
        std::fs::read(path).map_err(|e| GlbError::Io(format!("{}: {e}", path.display())))?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let loaded = load_glb_with(&bytes, axes, Some(dir), images);
    note_decode(began.elapsed());
    loaded
}

/// What the calling thread has spent reading and decoding `.glb` files so far ([`decode_stats`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DecodeStats {
    /// Files read and decoded by [`load_glb_file`] on this thread; one that was read and then failed to decode counts too.
    pub files: u64,
    /// Sibling PNGs read and decoded on this thread; one that was read and then failed to decode counts too.
    pub images: u64,
    /// Microseconds the files took, their sibling PNGs included.
    pub micros: u64,
}

thread_local! {
    static DECODES: std::cell::Cell<DecodeStats> = const { std::cell::Cell::new(DecodeStats { files: 0, images: 0, micros: 0 }) };
}

fn note_decode(took: std::time::Duration) {
    DECODES.with(|c| {
        let s = c.get();
        c.set(DecodeStats {
            files: s.files + 1,
            micros: s.micros + u64::try_from(took.as_micros()).unwrap_or(u64::MAX),
            ..s
        });
    });
}

/// The decode work of the calling thread so far. A counter of this thread, not of the process, so a
/// test that asks "did this build decode anything" is not disturbed by the tests beside it (WP0.114e).
pub fn decode_stats() -> DecodeStats {
    DECODES.with(std::cell::Cell::get)
}

/// Load a model from the bytes of a `.glb` file. Every image must be embedded: an image URI is refused (bytes have
/// no folder to resolve it in; [`load_glb_file`] has).
pub fn load_glb(bytes: &[u8], axes: &AxisConvention) -> Result<LoadedModel, GlbError> {
    load_glb_in(bytes, axes, None)
}

/// The file name of an external image the loader accepts (WP11.12l-3): a bare name (no `/`, `\\`, `:`, `%`, no
/// `..`, not hidden) ending in `.png`. Anything else is refused, so a model can only reach a PNG beside itself.
///
/// # Errors
/// [`GlbError::Unsupported`] naming the URI and why.
pub fn sibling_image_name(uri: &str) -> Result<&str, GlbError> {
    let shown: String = uri.chars().take(40).collect();
    let bad = |why: &str| {
        Err(GlbError::Unsupported(format!(
            "an external image URI ({shown}): {why}; only a bare `.png` file name beside the glb is read"
        )))
    };
    if uri.is_empty() || uri.len() > 120 {
        return bad("empty or too long");
    }
    if uri.contains(['/', '\\', ':', '%']) || uri.contains("..") {
        return bad("a path, a scheme or an escape");
    }
    if uri.starts_with('.') || !uri.ends_with(".png") || uri.len() == 4 {
        return bad("not a `.png` file name");
    }
    Ok(uri)
}

/// Load a model from the bytes of a `.glb` file whose external base-colour images ([`sibling_image_name`]) are read
/// from `dir`; `None` refuses every image URI ([`load_glb`]).
pub fn load_glb_in(
    bytes: &[u8],
    axes: &AxisConvention,
    dir: Option<&Path>,
) -> Result<LoadedModel, GlbError> {
    load_glb_with(bytes, axes, dir, &mut |png| {
        read_sibling_image(png).map(Arc::new)
    })
}

/// [`load_glb_in`] with the source of the sibling images given.
fn load_glb_with(
    bytes: &[u8],
    axes: &AxisConvention,
    dir: Option<&Path>,
    siblings: &mut ImageSource<'_>,
) -> Result<LoadedModel, GlbError> {
    let convert = axes.matrix().ok_or_else(|| {
        GlbError::Invalid("axis convention: front and up must be perpendicular, scale > 0".into())
    })?;
    // The GLB header carries a container version of its own.
    if bytes.len() >= 8 && &bytes[0..4] == b"glTF" {
        let v = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if v != 2 {
            return Err(GlbError::Version(format!("{v} (GLB container)")));
        }
    }
    let gltf = gltf::Gltf::from_slice(bytes).map_err(|e| GlbError::Parse(e.to_string()))?;
    let doc = &gltf.document;
    let json = doc.as_json();
    if !json.asset.version.starts_with("2.") {
        return Err(GlbError::Version(json.asset.version.clone()));
    }
    if let Some(min) = &json.asset.min_version
        && !min.starts_with("2.")
    {
        return Err(GlbError::Version(min.clone()));
    }
    if let Some(ext) = doc.extensions_required().next() {
        return Err(GlbError::Unsupported(format!("required extension {ext}")));
    }
    // Skins and clips (WP11.7e-1): one skin per model, used by its skinned mesh nodes; clips only
    // on a skinned model (a rigid part is moved by the game's joints, not by a clip).
    if doc.skins().count() > 1 {
        return Err(GlbError::Unsupported(
            "more than one skin in a model (one skeleton per model)".into(),
        ));
    }
    if doc.skins().next().is_some()
        && !doc
            .nodes()
            .any(|n| n.skin().is_some() && n.mesh().is_some())
    {
        return Err(GlbError::Unsupported(
            "skins: a skin that no mesh node uses".into(),
        ));
    }
    if doc.animations().next().is_some() && doc.skins().next().is_none() {
        return Err(GlbError::Unsupported(
            "animation clips without a skin (only skinned models are animated)".into(),
        ));
    }
    for buffer in doc.buffers() {
        if let gltf::buffer::Source::Uri(_) = buffer.source() {
            return Err(GlbError::Unsupported(
                "buffers outside the GLB BIN chunk".into(),
            ));
        }
    }
    let blob = gltf.blob.as_deref();
    let images = decode_images(doc, blob, dir, siblings)?;
    let details = decode_details(doc, blob)?;
    let baked = match doc.skins().next() {
        Some(skin) => Some(Arc::new(read_skeleton(doc, &skin, blob, convert)?)),
        None => None,
    };

    let (_, scene_roots) = lod_roots(doc)?;
    let mut roots: Vec<(u32, gltf::Node<'_>)> = Vec::new();
    let mut model_name: Option<String> = None;
    for node in scene_roots {
        let name = node.name().unwrap_or("");
        let (base, lod) = split_lod_suffix(name);
        roots.push((lod.unwrap_or(0), node));
        match &model_name {
            None => model_name = Some(base.to_owned()),
            Some(n) if n != base => {
                return Err(GlbError::Invalid(format!(
                    "scene roots name different models: {n} and {base}"
                )));
            }
            Some(_) => {}
        }
    }
    roots.sort_by_key(|(lod, _)| *lod);
    if roots.is_empty() {
        return Err(GlbError::Invalid("the scene has no root nodes".into()));
    }
    if roots.len() > MAX_LODS {
        return Err(GlbError::Invalid(format!(
            "{} levels of detail (at most {MAX_LODS})",
            roots.len()
        )));
    }
    if roots
        .iter()
        .enumerate()
        .any(|(i, (lod, _))| *lod as usize != i)
    {
        return Err(GlbError::Invalid(
            "root nodes must be <model>_LOD0, _LOD1, ... without gaps".into(),
        ));
    }

    let mut levels = Vec::new();
    for (_, root) in &roots {
        let mut level = Level {
            images: images.clone(),
            details: details.clone(),
            ..Level::default()
        };
        level.enter(root, 0)?;
        if root.skin().is_some() {
            return Err(GlbError::Unsupported(
                "a skinned mesh as the level root (put it under the root)".into(),
            ));
        }
        let root_matrix = node_matrix(root);
        if root.mesh().is_some() {
            // The root itself has geometry: it is the first part.
            let at = level.add_part(root, None, root_matrix)?;
            for child in root.children() {
                level.visit(&child, Some(at), node_matrix(&child), blob, 1)?;
            }
            level.merge_node(root, at, Mat4::IDENTITY, blob)?;
        } else {
            for child in root.children() {
                level.visit(&child, None, root_matrix * node_matrix(&child), blob, 1)?;
            }
        }
        level.prune();
        if level.parts.is_empty() {
            return Err(GlbError::Invalid(format!(
                "level {} has no geometry",
                root.name().unwrap_or("?")
            )));
        }
        if level.parts.len() > MAX_PARTS {
            return Err(GlbError::Invalid(format!(
                "{} parts in one level (at most {MAX_PARTS})",
                level.parts.len()
            )));
        }
        if level.parts.iter().any(|p| !p.mesh.gear.is_empty())
            && (axes.front != Axis::PlusX || axes.up != Axis::PlusY)
        {
            return Err(GlbError::Unsupported(format!(
                "gear data (TEXCOORD_1..3) in a file whose axes are front {:?}, up {:?}: gear data \
                 is in engine axes (front +X, up +Y, axle +Z), so the file must be authored that way",
                axes.front, axes.up
            )));
        }
        let mut level = level.convert(convert);
        for part in &mut level.parts {
            if !part.mesh.skin.is_empty() {
                Arc::make_mut(&mut part.mesh).animation = baked.clone();
            }
        }
        levels.push(level);
    }
    Ok(LoadedModel {
        name: model_name.unwrap_or_default(),
        levels,
    })
}

/// The images a material uses as `baseColorTexture`, each decoded once
/// (WP11.7b): only images in the GLB `BIN` chunk (a buffer view), only PNG, at
/// most [`MAX_TEXTURE_SIDE`](crate::texture::MAX_TEXTURE_SIDE) a side. Images
/// only other slots use (a normal map, a JPEG) are not read at all: `None`.
fn decode_images(
    doc: &gltf::Document,
    blob: Option<&[u8]>,
    dir: Option<&Path>,
    siblings: &mut ImageSource<'_>,
) -> Result<Vec<Option<Arc<BaseTexture>>>, GlbError> {
    let used: std::collections::BTreeSet<usize> = doc
        .materials()
        .filter_map(|m| m.pbr_metallic_roughness().base_color_texture())
        .map(|info| info.texture().source().index())
        .collect();
    let detail_used: std::collections::BTreeSet<usize> = doc
        .materials()
        .filter_map(|m| m.normal_texture())
        .map(|info| info.texture().source().index())
        .collect();
    if let Some(i) = used.intersection(&detail_used).next() {
        return Err(GlbError::Unsupported(format!(
            "image {i} is both a base-colour texture and a normalTexture"
        )));
    }
    let mut out = Vec::new();
    for image in doc.images() {
        let i = image.index();
        if !used.contains(&i) {
            out.push(None);
            continue;
        }
        let texture = match image.source() {
            gltf::image::Source::View { view, mime_type } => {
                let bytes = blob
                    .and_then(|b| b.get(view.offset()..view.offset().checked_add(view.length())?))
                    .ok_or_else(|| {
                        GlbError::Invalid(format!(
                            "image {i}: its buffer view runs past the BIN chunk"
                        ))
                    })?;
                BaseTexture::decode(bytes, Some(mime_type))
                    .map(Arc::new)
                    .map_err(|e| GlbError::Unsupported(format!("image {i}: {e}")))?
            }
            gltf::image::Source::Uri { uri, .. } => {
                let Some(dir) = dir else {
                    let shown: String = uri.chars().take(40).collect();
                    return Err(GlbError::Unsupported(format!(
                        "image {i}: an external image URI ({shown}); embed the images in the GLB \
                         or load the file by its path"
                    )));
                };
                let name = sibling_image_name(uri)?;
                siblings(&dir.join(name)).map_err(|e| match e {
                    GlbError::Io(e) => GlbError::Io(format!("image {i}: {e}")),
                    GlbError::Unsupported(e) => GlbError::Unsupported(format!("image {i}: {e}")),
                    other => other,
                })?
            }
        };
        out.push(Some(texture));
    }
    Ok(out)
}

/// The images a material uses as `normalTexture`, decoded as detail images (WP11.11h): PNG in the
/// `BIN` chunk, RGBA, the image's name starting with [`DETAIL_IMAGE_PREFIX`]. `None` for the others.
fn decode_details(
    doc: &gltf::Document,
    blob: Option<&[u8]>,
) -> Result<Vec<Option<Arc<DetailTexture>>>, GlbError> {
    let used: std::collections::BTreeSet<usize> = doc
        .materials()
        .filter_map(|m| m.normal_texture())
        .map(|info| info.texture().source().index())
        .collect();
    let mut out = Vec::new();
    for image in doc.images() {
        let i = image.index();
        if !used.contains(&i) {
            out.push(None);
            continue;
        }
        if !image
            .name()
            .is_some_and(|n| n.starts_with(DETAIL_IMAGE_PREFIX))
        {
            return Err(GlbError::Unsupported(format!(
                "image {i} is a normalTexture whose name does not start with {DETAIL_IMAGE_PREFIX:?}: \
                 only the packed detail image (normal x y, roughness, metal) is read, not a standard \
                 normal map"
            )));
        }
        let (view, mime) = match image.source() {
            gltf::image::Source::View { view, mime_type } => (view, mime_type),
            gltf::image::Source::Uri { .. } => {
                return Err(GlbError::Unsupported(format!(
                    "image {i}: an external image URI; embed the images in the GLB"
                )));
            }
        };
        let bytes = blob
            .and_then(|b| b.get(view.offset()..view.offset().checked_add(view.length())?))
            .ok_or_else(|| {
                GlbError::Invalid(format!(
                    "image {i}: its buffer view runs past the BIN chunk"
                ))
            })?;
        let detail = DetailTexture::decode(bytes, Some(mime))
            .map_err(|e| GlbError::Unsupported(format!("image {i}: {e}")))?;
        out.push(Some(Arc::new(detail)));
    }
    Ok(out)
}

/// A `normalTexture` image is the packed detail image only when its glTF name starts with this.
pub const DETAIL_IMAGE_PREFIX: &str = "sf_detail";

/// The joints and weights of a skinned primitive (WP11.7e-1): `JOINTS_0` and `WEIGHTS_0`, four
/// influences at most, weights scaled to a sum of 1 and stored as unorm8
/// ([`crate::skin::quantise_weights`]).
fn read_vertex_skin<'a, 's, F>(
    prim: &gltf::Primitive<'_>,
    reader: &gltf::mesh::Reader<'a, 's, F>,
    skin: &gltf::Skin<'_>,
    count: usize,
) -> Result<Vec<SkinVertex>, GlbError>
where
    F: Clone + Fn(gltf::Buffer<'a>) -> Option<&'s [u8]>,
{
    if prim.get(&gltf::Semantic::Joints(1)).is_some()
        || prim.get(&gltf::Semantic::Weights(1)).is_some()
    {
        return Err(GlbError::Unsupported(
            "more than four joint influences per vertex (JOINTS_1 / WEIGHTS_1)".into(),
        ));
    }
    let joints: Vec<[u16; 4]> = reader
        .read_joints(0)
        .ok_or_else(|| missing(prim, gltf::Semantic::Joints(0), "JOINTS_0"))?
        .into_u16()
        .collect();
    let weights: Vec<[f32; 4]> = reader
        .read_weights(0)
        .ok_or_else(|| missing(prim, gltf::Semantic::Weights(0), "WEIGHTS_0"))?
        .into_f32()
        .collect();
    if joints.len() != count || weights.len() != count {
        return Err(GlbError::Invalid(
            "JOINTS_0, WEIGHTS_0 and POSITION counts differ".into(),
        ));
    }
    let n = skin.joints().count();
    let mut out = Vec::with_capacity(count);
    for (j, w) in joints.iter().zip(&weights) {
        let q = crate::skin::quantise_weights(*w).ok_or_else(|| {
            GlbError::Invalid("a skinned vertex whose weights are all zero (or negative)".into())
        })?;
        let mut idx = [0u8; 4];
        for k in 0..4 {
            // A joint with weight 0 may name anything; it is drawn as joint 0. The one that says something is the
            // mark of a corner that takes the tone of the man.
            if q[k] == 0 {
                if k == 3 && w[3] == 0.0 && j[3] == u16::from(crate::skin::TONED) && n > 1 {
                    idx[3] = crate::skin::TONED;
                }
                continue;
            }
            if usize::from(j[k]) >= n {
                return Err(GlbError::Invalid(format!(
                    "a vertex names joint {} of a skin with {n} joints",
                    j[k]
                )));
            }
            idx[k] = j[k] as u8;
        }
        out.push(SkinVertex {
            joints: idx,
            weights: q,
        });
    }
    Ok(out)
}

/// The skeleton and clips of the file, baked (WP11.7e-1). Inverse bind matrices are required (an
/// exporter always writes them; the glTF default of identity matrices means a skin bound at the
/// origin, which is almost always a broken export). CUBICSPLINE and morph-target channels are
/// refused.
fn read_skeleton(
    doc: &gltf::Document,
    skin: &gltf::Skin<'_>,
    blob: Option<&[u8]>,
    convert: Mat4,
) -> Result<BakedAnimation, GlbError> {
    use crate::skin::{Channel, ClipSource, Interp, SkeletonSource, Trs, Values};
    let get = |buffer: gltf::Buffer<'_>| match buffer.source() {
        gltf::buffer::Source::Bin => blob,
        gltf::buffer::Source::Uri(_) => None,
    };
    let joints: Vec<usize> = skin.joints().map(|n| n.index()).collect();
    if joints.len() > crate::skin::MAX_JOINTS {
        return Err(GlbError::Unsupported(format!(
            "a skin with {} joints (at most {})",
            joints.len(),
            crate::skin::MAX_JOINTS
        )));
    }
    if skin.inverse_bind_matrices().is_none() {
        return Err(GlbError::Unsupported(
            "a skin without inverse bind matrices (export them with the skin)".into(),
        ));
    }
    let inverse_bind: Vec<Mat4> = skin
        .reader(get)
        .read_inverse_bind_matrices()
        .ok_or_else(|| GlbError::Invalid("inverse bind matrices out of range".into()))?
        .map(|m| Mat4::from_cols_array_2d(&m))
        .collect();
    let mut parents = vec![None; doc.nodes().len()];
    let mut rest = Vec::with_capacity(parents.len());
    for node in doc.nodes() {
        for child in node.children() {
            parents[child.index()] = Some(node.index());
        }
        let (t, r, s) = node.transform().decomposed();
        rest.push(Trs {
            t: Vec3::from(t),
            r: glam::Quat::from_array(r),
            s: Vec3::from(s),
        });
    }
    let mut clips = Vec::new();
    for anim in doc.animations() {
        let name = anim
            .name()
            .map_or_else(|| format!("clip{}", anim.index()), str::to_owned);
        let mut channels = Vec::new();
        for ch in anim.channels() {
            let interp = match ch.sampler().interpolation() {
                gltf::animation::Interpolation::Linear => Interp::Linear,
                gltf::animation::Interpolation::Step => Interp::Step,
                gltf::animation::Interpolation::CubicSpline => {
                    return Err(GlbError::Unsupported(format!(
                        "clip {name}: CUBICSPLINE interpolation (bake the clip to LINEAR or STEP)"
                    )));
                }
            };
            let reader = ch.reader(get);
            let times: Vec<f32> = reader
                .read_inputs()
                .ok_or_else(|| GlbError::Invalid(format!("clip {name}: key times out of range")))?
                .collect();
            let outputs = reader.read_outputs().ok_or_else(|| {
                GlbError::Invalid(format!("clip {name}: key values out of range"))
            })?;
            let values = match outputs {
                gltf::animation::util::ReadOutputs::Translations(v) => {
                    Values::Translation(v.map(Vec3::from).collect())
                }
                gltf::animation::util::ReadOutputs::Rotations(v) => {
                    Values::Rotation(v.into_f32().map(glam::Quat::from_array).collect())
                }
                gltf::animation::util::ReadOutputs::Scales(v) => {
                    Values::Scale(v.map(Vec3::from).collect())
                }
                gltf::animation::util::ReadOutputs::MorphTargetWeights(_) => {
                    return Err(GlbError::Unsupported(format!(
                        "clip {name}: morph target weights"
                    )));
                }
            };
            channels.push(Channel {
                node: ch.target().node().index(),
                interp,
                times,
                values,
            });
        }
        clips.push(ClipSource { name, channels });
    }
    let source = SkeletonSource {
        parents,
        rest,
        joints,
        inverse_bind,
        clips,
    };
    crate::skin::bake(&source, convert).map_err(GlbError::Unsupported)
}

/// Why an attribute could not be read: absent, or its accessor runs past
/// the data it points into (the reader returns nothing in both cases).
fn missing(prim: &gltf::Primitive<'_>, semantic: gltf::Semantic, name: &str) -> GlbError {
    match prim.get(&semantic) {
        None if name == "NORMAL" => GlbError::Unsupported("primitives without NORMAL".into()),
        None => GlbError::Invalid(format!("a primitive has no {name}")),
        Some(_) => GlbError::Invalid(format!(
            "{name} accessor out of range (past the end of its buffer, or the buffer is missing)"
        )),
    }
}

fn node_matrix(node: &gltf::Node<'_>) -> Mat4 {
    Mat4::from_cols_array_2d(&node.transform().matrix())
}

/// A level while it is being collected, in source axes.
#[derive(Default)]
struct Level {
    parts: Vec<LoadedPart>,
    /// Anchors met so far (`muzzle*`, `fx_*`), in source axes, each in the frame of the part it names.
    anchors: Vec<Anchor>,
    /// Nodes already met in this level: a node that is its own child, a
    /// cycle or a node used twice is refused instead of recursing forever.
    seen: std::collections::BTreeSet<usize>,
    /// The decoded images of the file, by glTF image index.
    images: Vec<Option<Arc<BaseTexture>>>,
    /// The decoded detail images (WP11.11h), by glTF image index.
    details: Vec<Option<Arc<DetailTexture>>>,
    /// The part that holds the skinned meshes of the level (WP11.7e-1), once one is met.
    skin_part: Option<usize>,
}

/// Deepest node hierarchy below a level root (the test pack needs 4).
pub const MAX_NODE_DEPTH: usize = 32;

impl Level {
    /// Mark `node` as visited at `depth`; an error for a cycle, a node used
    /// twice or a hierarchy deeper than [`MAX_NODE_DEPTH`].
    fn enter(&mut self, node: &gltf::Node<'_>, depth: usize) -> Result<(), GlbError> {
        if depth > MAX_NODE_DEPTH {
            return Err(GlbError::Invalid(format!(
                "node hierarchy deeper than {MAX_NODE_DEPTH} levels"
            )));
        }
        if !self.seen.insert(node.index()) {
            return Err(GlbError::Invalid(format!(
                "node {} ({}) appears twice in the hierarchy (a cycle or a shared node)",
                node.index(),
                node.name().unwrap_or("unnamed")
            )));
        }
        Ok(())
    }

    /// Drop the parts without geometry below them (the test pack's scout and
    /// buildings have an empty `turret` and `barrel` node): they would be
    /// draw calls of nothing. An empty part that carries a part with
    /// geometry stays, as its frame and joint.
    fn prune(&mut self) {
        let n = self.parts.len();
        let mut keep = vec![false; n];
        // Parents come before their children, so walk backwards.
        for i in (0..n).rev() {
            let carries = (i + 1..n).any(|j| keep[j] && self.parts[j].parent == Some(i));
            keep[i] = !self.parts[i].mesh.indices.is_empty() || carries;
        }
        // An anchor whose part goes away moves up to the nearest part that stays, with the dropped
        // parts' frames folded into its matrix (a muzzle under an empty `barrel` keeps its place).
        for anchor in &mut self.anchors {
            while let Some(p) = anchor.parent.filter(|&p| !keep[p]) {
                anchor.local = self.parts[p].rest * anchor.local;
                anchor.parent = self.parts[p].parent;
            }
        }
        let mut new_index = vec![None; n];
        let mut kept = Vec::new();
        for (i, part) in std::mem::take(&mut self.parts).into_iter().enumerate() {
            if keep[i] {
                new_index[i] = Some(kept.len());
                kept.push(LoadedPart {
                    parent: part.parent.and_then(|p| new_index[p]),
                    ..part
                });
            }
        }
        self.parts = kept;
        for anchor in &mut self.anchors {
            anchor.parent = anchor.parent.and_then(|p| new_index[p]);
        }
    }

    fn add_part(
        &mut self,
        node: &gltf::Node<'_>,
        parent: Option<usize>,
        rest: Mat4,
    ) -> Result<usize, GlbError> {
        if !rest.is_finite() {
            return Err(GlbError::Invalid("a node matrix is not finite".into()));
        }
        let name = strip_lod_suffix(node.name().unwrap_or("part")).to_owned();
        // A part's frame goes to the GPU as an instance matrix, and the
        // shader turns normals with it (no inverse transpose) and culls back
        // faces: a mirror or a non-uniform scale would light it wrongly or
        // turn it inside out.
        let linear = Mat3::from_mat4(rest);
        let lengths = [0, 1, 2].map(|i| linear.col(i).length());
        let (lo, hi) = (
            lengths.iter().copied().fold(f32::MAX, f32::min),
            lengths.iter().copied().fold(0.0, f32::max),
        );
        if linear.determinant() <= 0.0 {
            return Err(GlbError::Unsupported(format!(
                "part {name}: a mirrored (or degenerate) node transform"
            )));
        }
        if hi - lo > 1e-3 * hi {
            return Err(GlbError::Unsupported(format!(
                "part {name}: a non-uniform scale in the node transform"
            )));
        }
        // A node given as a raw `matrix` can also shear: columns of equal
        // length that are not at right angles (positive determinant, uniform
        // lengths, and still skewed lighting). The tolerance is the same
        // 1e-3 as for the lengths, here on the cosine of the angle between
        // two columns (0.06 degrees off a right angle).
        for (a, b) in [(0, 1), (0, 2), (1, 2)] {
            let cosine = linear.col(a).dot(linear.col(b)) / (lengths[a] * lengths[b]);
            if cosine.abs() > 1e-3 {
                return Err(GlbError::Unsupported(format!(
                    "part {name}: a skewed (non-orthogonal) node transform \
                     (columns {a} and {b} are not at right angles)"
                )));
            }
        }
        let joint = match name.as_str() {
            "turret" => Joint::Yaw,
            "barrel" => Joint::Pitch,
            "load" => Joint::Load,
            _ => Joint::Fixed,
        };
        self.parts.push(LoadedPart {
            name,
            parent,
            rest,
            joint,
            mesh: Arc::default(),
        });
        Ok(self.parts.len() - 1)
    }

    /// `to_parent`: from this node's frame to the frame of `parent` (or the unit's).
    fn visit(
        &mut self,
        node: &gltf::Node<'_>,
        parent: Option<usize>,
        to_parent: Mat4,
        blob: Option<&[u8]>,
        depth: usize,
    ) -> Result<(), GlbError> {
        self.enter(node, depth)?;
        // A `muzzle*` or `fx_*` node without geometry is an anchor, not a part: it is kept (before
        // the empty parts are pruned) as a named point in the frame of its parent.
        let name = strip_lod_suffix(node.name().unwrap_or(""));
        if node.mesh().is_none() && is_anchor_name(name) {
            if !to_parent.is_finite() {
                return Err(GlbError::Invalid("an anchor matrix is not finite".into()));
            }
            self.anchors.push(Anchor {
                name: name.to_owned(),
                parent,
                local: to_parent,
            });
            if node.children().next().is_none() {
                return Ok(());
            }
        }
        // A skinned mesh node (WP11.7e-1): glTF ignores its own transform, its vertices are moved
        // by the joints, whose matrices are in the scene's frame, the unit's. So it goes into one
        // `skin` part at the unit's origin, wherever it hangs in the hierarchy.
        if node.skin().is_some() && node.mesh().is_some() {
            let at = match self.skin_part {
                Some(at) => at,
                None => {
                    self.parts.push(LoadedPart {
                        name: "skin".into(),
                        parent: None,
                        rest: Mat4::IDENTITY,
                        joint: Joint::Fixed,
                        mesh: Arc::default(),
                    });
                    self.skin_part = Some(self.parts.len() - 1);
                    self.parts.len() - 1
                }
            };
            self.merge_node(node, at, Mat4::IDENTITY, blob)?;
            for child in node.children() {
                self.visit(
                    &child,
                    parent,
                    to_parent * node_matrix(&child),
                    blob,
                    depth + 1,
                )?;
            }
            return Ok(());
        }
        // A node without a mesh or with children is a part (a frame). So is
        // a turret or barrel, even a childless mesh node: it has to turn or
        // tilt on its own, and folding it into its parent would lose that.
        let is_part = node.mesh().is_none()
            || node.children().next().is_some()
            || is_joint_name(strip_lod_suffix(node.name().unwrap_or("")));
        if is_part {
            let at = self.add_part(node, parent, to_parent)?;
            self.merge_node(node, at, Mat4::IDENTITY, blob)?;
            for child in node.children() {
                self.visit(&child, Some(at), node_matrix(&child), blob, depth + 1)?;
            }
            return Ok(());
        }
        // A mesh leaf: merged into its part. Directly under the root it
        // gets a part of its own (a model that is one mesh per material).
        let at = match parent {
            Some(p) => p,
            None => match self.parts.iter().position(|p| p.name == "body") {
                Some(p) => p,
                None => {
                    self.parts.push(LoadedPart {
                        name: "body".into(),
                        parent: None,
                        rest: Mat4::IDENTITY,
                        joint: Joint::Fixed,
                        mesh: Arc::default(),
                    });
                    self.parts.len() - 1
                }
            },
        };
        self.merge_node(node, at, to_parent, blob)
    }

    /// Append the mesh of `node` (if any) to part `at`, transformed by `m`.
    fn merge_node(
        &mut self,
        node: &gltf::Node<'_>,
        at: usize,
        m: Mat4,
        blob: Option<&[u8]>,
    ) -> Result<(), GlbError> {
        let Some(mesh) = node.mesh() else {
            return Ok(());
        };
        if !m.is_finite() || m.determinant().abs() < 1e-12 {
            return Err(GlbError::Invalid(
                "a mesh node matrix is singular or not finite".into(),
            ));
        }
        let normal_m = Mat3::from_mat4(m).inverse().transpose();
        let flip = m.determinant() < 0.0;
        let part_name = self.parts[at].name.clone();
        for prim in mesh.primitives() {
            if prim.mode() != gltf::mesh::Mode::Triangles {
                return Err(GlbError::Unsupported(format!(
                    "primitive mode {:?} (triangle lists only)",
                    prim.mode()
                )));
            }
            if prim.morph_targets().next().is_some() {
                return Err(GlbError::Unsupported("morph targets".into()));
            }
            let material = prim.material();
            let pbr = material.pbr_metallic_roughness();
            let [r, g, b, _] = pbr.base_color_factor();
            let team = material.name() == Some("team");
            let color = if team { Vertex::TEAM } else { [r, g, b, 0.0] };
            let texture = match pbr.base_color_texture() {
                None => None,
                Some(_) if team => {
                    return Err(GlbError::Unsupported(
                        "a base-colour texture on the team material (paint the team region \
                         into the texture's alpha channel instead)"
                            .into(),
                    ));
                }
                Some(info) if info.tex_coord() != 0 => {
                    return Err(GlbError::Unsupported(format!(
                        "a base-colour texture on TEXCOORD_{} (only TEXCOORD_0)",
                        info.tex_coord()
                    )));
                }
                Some(info) => {
                    let image = info.texture().source().index();
                    let texture = self.images.get(image).cloned().flatten().ok_or_else(|| {
                        GlbError::Invalid(format!(
                            "a texture names image {image}, which is missing"
                        ))
                    })?;
                    if texture.has_alpha()
                        && material.alpha_mode() == gltf::material::AlphaMode::Blend
                    {
                        return Err(GlbError::Unsupported(format!(
                            "image {image} has transparent texels (its alpha channel is the team \
                             mask) but material {:?} has alphaMode BLEND; set alphaMode to OPAQUE \
                             (the team mask) or MASK (cutout foliage)",
                            material.name().unwrap_or("?"),
                        )));
                    }
                    Some(texture)
                }
            };
            // The detail image (WP11.11h): the material's `normalTexture`.
            let detail = match material.normal_texture() {
                None => None,
                Some(info) => {
                    let image = info.texture().source().index();
                    if team || texture.is_none() {
                        return Err(GlbError::Unsupported(
                            "a normalTexture (detail image) needs a base-colour texture on a \
                             material that is not `team`"
                                .into(),
                        ));
                    }
                    if info.tex_coord() != 0 {
                        return Err(GlbError::Unsupported(format!(
                            "a normalTexture on TEXCOORD_{} (only TEXCOORD_0)",
                            info.tex_coord()
                        )));
                    }
                    if material.alpha_mode() == gltf::material::AlphaMode::Mask {
                        return Err(GlbError::Unsupported(
                            "a normalTexture (detail image) on a cutout (MASK) material".into(),
                        ));
                    }
                    let detail = self.details.get(image).cloned().flatten().ok_or_else(|| {
                        GlbError::Invalid(format!(
                            "a normalTexture names image {image}, which is missing"
                        ))
                    })?;
                    if let Some(base) = &texture
                        && (base.width(), base.height()) != (detail.width(), detail.height())
                    {
                        return Err(GlbError::Unsupported(format!(
                            "the detail image {image} is {}x{} but the base-colour image is \
                             {}x{} (they must be the same size)",
                            detail.width(),
                            detail.height(),
                            base.width(),
                            base.height()
                        )));
                    }
                    Some(detail)
                }
            };
            // Cutout foliage (WP11.11g): `alphaMode` MASK on a textured material.
            let cutoff = if material.alpha_mode() == gltf::material::AlphaMode::Mask {
                if texture.is_none() {
                    return Err(GlbError::Unsupported(format!(
                        "material {:?} has alphaMode MASK but no base-colour texture (cutout \
                         needs the texture's alpha)",
                        material.name().unwrap_or("?")
                    )));
                }
                if team {
                    return Err(GlbError::Unsupported(
                        "alphaMode MASK on the team material".into(),
                    ));
                }
                let cutoff = material.alpha_cutoff().unwrap_or(0.5);
                let range = sf_data::foliage_look::FoliageLook::embedded().cutout;
                if !(range.cutoff_min..=range.cutoff_max).contains(&cutoff) {
                    return Err(GlbError::Unsupported(format!(
                        "material {:?} has alphaCutoff {cutoff}, outside {} to {} \
                         (assets/config/foliage_look.ron)",
                        material.name().unwrap_or("?"),
                        range.cutoff_min,
                        range.cutoff_max
                    )));
                }
                Some(cutoff)
            } else {
                None
            };
            let reader = prim.reader(|buffer| match buffer.source() {
                gltf::buffer::Source::Bin => blob,
                gltf::buffer::Source::Uri(_) => None,
            });
            if cutoff.is_some() && node.skin().is_some() {
                return Err(GlbError::Unsupported(
                    "a skin on a cutout (alphaMode MASK) part: foliage is rigid".into(),
                ));
            }
            let positions: Vec<[f32; 3]> = reader
                .read_positions()
                .ok_or_else(|| missing(&prim, gltf::Semantic::Positions, "POSITION"))?
                .collect();
            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .ok_or_else(|| missing(&prim, gltf::Semantic::Normals, "NORMAL"))?
                .collect();
            if normals.len() != positions.len() {
                return Err(GlbError::Invalid(
                    "NORMAL and POSITION counts differ".into(),
                ));
            }
            let indices: Vec<u32> = match reader.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            if !indices.len().is_multiple_of(3)
                || indices.iter().any(|&i| i as usize >= positions.len())
            {
                return Err(GlbError::Invalid(
                    "index out of range or not triangles".into(),
                ));
            }
            // COLOR_0 (glTF: linear, multiplies the base colour) carries baked shading such as
            // ambient occlusion (WP11.6a). The team material ignores it: its weight must stay 1.
            let shades: Option<Vec<[f32; 3]>> = if team {
                None
            } else {
                reader.read_colors(0).map(|c| c.into_rgb_f32().collect())
            };
            if shades.as_ref().is_some_and(|s| s.len() != positions.len()) {
                return Err(GlbError::Invalid(
                    "COLOR_0 and POSITION counts differ".into(),
                ));
            }
            let uvs: Option<Vec<[f32; 2]>> = match &texture {
                None => None,
                Some(_) => Some(
                    reader
                        .read_tex_coords(0)
                        .ok_or_else(|| missing(&prim, gltf::Semantic::TexCoords(0), "TEXCOORD_0"))?
                        .into_f32()
                        .collect(),
                ),
            };
            if uvs.as_ref().is_some_and(|u| u.len() != positions.len()) {
                return Err(GlbError::Invalid(
                    "TEXCOORD_0 and POSITION counts differ".into(),
                ));
            }
            if uvs
                .iter()
                .flatten()
                .any(|uv| !uv[0].is_finite() || !uv[1].is_finite())
            {
                return Err(GlbError::Invalid(
                    "a texture coordinate is not finite".into(),
                ));
            }
            // The sway weight of cutout foliage: `COLOR_0` alpha, 0 without one.
            let sway: Option<Vec<f32>> = match cutoff {
                None => None,
                Some(_) => Some(match reader.read_colors(0) {
                    Some(c) => {
                        let rgba: Vec<[f32; 4]> = c.into_rgba_f32().collect();
                        if rgba.len() != positions.len() {
                            return Err(GlbError::Invalid(
                                "COLOR_0 and POSITION counts differ".into(),
                            ));
                        }
                        // A VEC3 colour reads as alpha 1: only a VEC4 accessor carries a weight.
                        if prim_colors_have_alpha(&prim) {
                            rgba.iter().map(|c| c[3].clamp(0.0, 1.0)).collect()
                        } else {
                            vec![0.0; positions.len()]
                        }
                    }
                    None => vec![0.0; positions.len()],
                }),
            };
            let skin = match node.skin() {
                None => None,
                Some(skin) => Some(read_vertex_skin(&prim, &reader, &skin, positions.len())?),
            };
            // Running gear (WP11.11o): TEXCOORD_1..3, in the node's frame, moved into the part's.
            let gear = read_gear(&prim, blob, positions.len(), &m, &part_name)?;
            if gear.is_some() && (skin.is_some() || cutoff.is_some()) {
                return Err(GlbError::Unsupported(format!(
                    "part {part_name}: gear data (TEXCOORD_1..3) on a skinned or cutout \
                     (alphaMode MASK) mesh; the running gear is rigid and opaque"
                )));
            }
            let out = Arc::make_mut(&mut self.parts[at].mesh);
            // One base-colour texture per part (it is one mesh, one bind group). A part that has
            // one may also hold `team` primitives (the shader never textures team colour), but no
            // other untextured material: that would sample the texture at whatever UV it got.
            // A part is cutout or opaque-textured, never both: the texture's alpha is the team mask
            // in one and the coverage in the other.
            if texture.is_some() {
                let part_is_cutout = !out.foliage.is_empty();
                let part_has_opaque_texture = out.texture.is_some() && !part_is_cutout;
                if cutoff.is_some() && part_has_opaque_texture {
                    return Err(GlbError::Unsupported(format!(
                        "part {part_name}: a cutout (MASK) and an opaque textured material in one \
                         part (the alpha channel would mean coverage and the team mask; split it \
                         into parts)"
                    )));
                }
                if cutoff.is_none() && part_is_cutout {
                    return Err(GlbError::Unsupported(format!(
                        "part {part_name}: a cutout (MASK) and an opaque textured material in one \
                         part (the alpha channel would mean coverage and the team mask; split it \
                         into parts)"
                    )));
                }
            }
            match (&texture, &out.texture) {
                (Some(t), Some(have)) if t != have => {
                    return Err(GlbError::Unsupported(format!(
                        "part {part_name}: two different base-colour textures (one per part; \
                         split it into parts)"
                    )));
                }
                (Some(_), Some(_)) if detail != out.detail => {
                    return Err(GlbError::Unsupported(format!(
                        "part {part_name}: two different detail images, or one with and one \
                         without (one per part; split it into parts)"
                    )));
                }
                (Some(t), None) => {
                    if out.vertices.iter().any(|v| v.color[3] == 0.0) {
                        return Err(GlbError::Unsupported(format!(
                            "part {part_name}: textured and untextured materials in one part \
                             (split it into parts)"
                        )));
                    }
                    out.uvs = vec![[0.0; 2]; out.vertices.len()];
                    out.texture = Some(t.clone());
                    out.detail = detail.clone();
                }
                (None, Some(_)) if !team => {
                    return Err(GlbError::Unsupported(format!(
                        "part {part_name}: textured and untextured materials in one part \
                         (split it into parts)"
                    )));
                }
                _ => {}
            }
            if cutoff.is_some() && out.foliage.is_empty() {
                // The vertices already in the part (team ones) are not foliage.
                out.foliage = vec![[0.0; 2]; out.vertices.len()];
            }
            let cutout_part = cutoff.is_some() || !out.foliage.is_empty();
            // The vertices already in the part (and later ones of a primitive without data) stand still.
            // (A first primitive with gear data finds the part empty: `gear_part` is then true on `gear` alone.)
            if gear.is_some() && out.gear.is_empty() {
                out.gear = vec![crate::gear::NONE; out.vertices.len()];
            }
            let gear_part = gear.is_some() || !out.gear.is_empty();
            // Per part, not per primitive: a part is one mesh and one pipeline, so a gear primitive and
            // a cutout or skinned one in the same part (in either order) would draw the whole mesh by
            // both paths.
            if gear_part && (cutout_part || skin.is_some() || !out.skin.is_empty()) {
                return Err(GlbError::Unsupported(format!(
                    "part {part_name}: gear data (TEXCOORD_1..3) and a skinned or cutout \
                     (alphaMode MASK) primitive in one part; the running gear is rigid and opaque, \
                     put the gear in a part of its own"
                )));
            }
            let textured_part = out.texture.is_some();
            let base = out.vertices.len() as u32;
            for (i, (p, n)) in positions.iter().zip(&normals).enumerate() {
                let color = match &shades {
                    Some(s) => [
                        color[0] * s[i][0],
                        color[1] * s[i][1],
                        color[2] * s[i][2],
                        0.0,
                    ],
                    None => color,
                };
                let p = m.transform_point3(Vec3::from(*p));
                let n = (normal_m * Vec3::from(*n)).normalize_or_zero();
                if !p.is_finite() {
                    return Err(GlbError::Invalid("a vertex is not finite".into()));
                }
                out.vertices.push(Vertex {
                    position: p.to_array(),
                    normal: n.to_array(),
                    color,
                });
                if textured_part {
                    out.uvs.push(uvs.as_ref().map_or([0.0; 2], |u| u[i]));
                }
                if cutout_part {
                    out.foliage.push(match (&sway, cutoff) {
                        (Some(w), Some(c)) => [w[i], c],
                        _ => [0.0; 2],
                    });
                }
                if gear_part {
                    out.gear
                        .push(gear.as_ref().map_or(crate::gear::NONE, |g| g[i]));
                }
                if let Some(skin) = &skin {
                    out.skin.push(skin[i]);
                }
            }
            for tri in indices.chunks_exact(3) {
                let (a, b, c) = (tri[0] + base, tri[1] + base, tri[2] + base);
                if flip {
                    out.indices.extend_from_slice(&[a, c, b]);
                } else {
                    out.indices.extend_from_slice(&[a, b, c]);
                }
            }
        }
        Ok(())
    }

    /// To engine axes: `S M S^-1` for every part transform, `S` for the
    /// vertices, the rotation for the normals.
    fn convert(self, s: Mat4) -> LoadedLevel {
        let s_inv = s.inverse();
        let rot = Mat3::from_mat4(s);
        let scale = rot.col(0).length();
        let rot = rot * (1.0 / scale);
        LoadedLevel {
            anchors: self
                .anchors
                .into_iter()
                .map(|mut a| {
                    a.local = s * a.local * s_inv;
                    a
                })
                .collect(),
            parts: self
                .parts
                .into_iter()
                .map(|mut p| {
                    p.rest = s * p.rest * s_inv;
                    // Gear data follows the metres of the file (the rotation was checked to be none).
                    let mesh = Arc::make_mut(&mut p.mesh);
                    if !mesh.gear.is_empty()
                        && let Some(frame) = GearFrame::of(&s)
                    {
                        for g in &mut mesh.gear {
                            *g = frame.map(g);
                        }
                    }
                    for v in &mut mesh.vertices {
                        v.position = s.transform_point3(Vec3::from(v.position)).to_array();
                        v.normal = (rot * Vec3::from(v.normal)).to_array();
                    }
                    p
                })
                .collect(),
        }
    }
}

/// Default switch sizes between the levels of a glTF chain, in pixels (the
/// test pack's `screenPixelMin`, the same as `units.ron`).
pub const DEFAULT_SWITCH_PX: [f32; MAX_LODS - 1] = [60.0, 30.0, 15.0];

/// The part of a transform that matters to gear data (WP11.11o): a transform that keeps the axle along
/// `Z` and the `XY` plane, with the same scale on both axes. Gear data lives in that plane, so any other
/// transform (a node turned about `X` or `Y`, a shear) has no honest meaning for it and is refused.
#[derive(Clone, Copy)]
struct GearFrame {
    m: Mat4,
    /// Scale of the `XY` plane.
    scale: f32,
    /// Whether the plane is mirrored (the wheels would turn the other way).
    mirrored: bool,
}

impl GearFrame {
    fn of(m: &Mat4) -> Option<GearFrame> {
        let (x, y, z) = (m.x_axis, m.y_axis, m.z_axis);
        let scale = x.truncate().truncate().length();
        let tol = 1e-4 * scale.max(1e-6);
        let plane = x.z.abs() <= tol && y.z.abs() <= tol && z.x.abs() <= tol && z.y.abs() <= tol;
        let uniform = (y.truncate().truncate().length() - scale).abs() <= tol
            && (x.x * y.x + x.y * y.y).abs() <= tol * scale.max(1.0);
        (scale > 0.0 && plane && uniform).then(|| GearFrame {
            m: *m,
            scale,
            mirrored: x.x * y.y - x.y * y.x < 0.0,
        })
    }

    /// The gear vertex `g` of the frame's source, in its target.
    fn map(&self, g: &crate::gear::GearVertex) -> crate::gear::GearVertex {
        let [ax, ay, rate, wrap, kind, channel] = *g;
        let at = |x: f32, y: f32| self.m.transform_point3(Vec3::new(x, y, 0.0));
        let along = |x: f32, y: f32| self.m.transform_vector3(Vec3::new(x, y, 0.0));
        match kind as u32 {
            1 => {
                let c = at(ax, ay);
                let rate = rate / self.scale;
                let rate = if self.mirrored { -rate } else { rate };
                [c.x, c.y, rate, wrap * self.scale, kind, channel]
            }
            2 => {
                let d = along(ax, ay).truncate().normalize_or_zero();
                [d.x, d.y, rate, wrap * self.scale, kind, channel]
            }
            3 => [ax, ay, rate / self.scale, wrap * self.scale, kind, channel],
            _ => crate::gear::NONE,
        }
    }
}

/// The gear data of a primitive (WP11.11o, `docs/rules/gear_data.md`): `TEXCOORD_1` = axle centre or
/// slide direction `(ax, ay)`, `TEXCOORD_2` = `(rate, wrap_m)`, `TEXCOORD_3` = `(kind, channel)`; all
/// three or none. Checked per vertex and moved into the part's frame by `m`. `None` without them.
fn read_gear(
    prim: &gltf::Primitive<'_>,
    blob: Option<&[u8]>,
    count: usize,
    m: &Mat4,
    part: &str,
) -> Result<Option<Vec<crate::gear::GearVertex>>, GlbError> {
    let reader = prim.reader(|buffer| match buffer.source() {
        gltf::buffer::Source::Bin => blob,
        gltf::buffer::Source::Uri(_) => None,
    });
    let sets: Vec<Option<Vec<[f32; 2]>>> = (1..=3)
        .map(|set| reader.read_tex_coords(set).map(|c| c.into_f32().collect()))
        .collect();
    if sets.iter().all(Option::is_none) {
        return Ok(None);
    }
    let (Some(a), Some(b), Some(c)) = (&sets[0], &sets[1], &sets[2]) else {
        return Err(GlbError::Invalid(format!(
            "part {part}: gear data needs TEXCOORD_1, TEXCOORD_2 and TEXCOORD_3 together"
        )));
    };
    if [a.len(), b.len(), c.len()].iter().any(|&n| n != count) {
        return Err(GlbError::Invalid(format!(
            "part {part}: a gear set and POSITION have different counts"
        )));
    }
    let frame = GearFrame::of(m).ok_or_else(|| {
        GlbError::Unsupported(format!(
            "part {part}: gear data on a node whose transform turns the axle (only a move, a \
             turn about Z, a uniform scale and a mirror across Z keep it)"
        ))
    })?;
    let bad = |i: usize, why: &str| {
        GlbError::Invalid(format!("part {part}: gear data of vertex {i}: {why}"))
    };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let ([ax, ay], [rate, wrap], [kind, channel]) = (a[i], b[i], c[i]);
        if ![ax, ay, rate, wrap, kind, channel]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err(bad(i, "not finite"));
        }
        if kind != kind.round() || !(0.0..=3.0).contains(&kind) {
            return Err(bad(i, &format!("kind {kind} is not 0, 1, 2 or 3")));
        }
        if kind == 0.0 {
            out.push(crate::gear::NONE);
            continue;
        }
        if channel != channel.round() || !(0.0..=2.0).contains(&channel) {
            return Err(bad(i, &format!("channel {channel} is not 0, 1 or 2")));
        }
        if rate.abs() > 1000.0 || !(0.0..=1000.0).contains(&wrap) {
            return Err(bad(i, "rate beyond +-1000 or wrap_m outside 0 to 1000"));
        }
        match kind as u32 {
            1 if rate == 0.0 => return Err(bad(i, "a spin needs a rate (1 / radius) above 0")),
            2 => {
                if ((ax * ax + ay * ay).sqrt() - 1.0).abs() > 1e-3 {
                    return Err(bad(i, "a slide needs a unit direction (ax, ay)"));
                }
                if wrap <= 0.0 {
                    return Err(bad(i, "a slide needs wrap_m (the pitch) above 0"));
                }
            }
            3 if rate == 0.0 => return Err(bad(i, "a scroll needs a rate (u per metre)")),
            _ => {}
        }
        out.push(frame.map(&[ax, ay, rate, wrap, kind, channel]));
    }
    Ok(Some(out))
}

/// Whether the primitive's `COLOR_0` accessor has an alpha channel (`VEC4`).
fn prim_colors_have_alpha(prim: &gltf::Primitive<'_>) -> bool {
    prim.get(&gltf::Semantic::Colors(0))
        .is_some_and(|a| a.dimensions() == gltf::accessor::Dimensions::Vec4)
}

/// A set of loaded models as a [`ModelSet`]: model `i` is chain `i`, every
/// (part, level) its own mesh id, so one draw call each. `switch_px` are the
/// switch sizes (at least `levels - 1` of them).
pub fn model_set(models: &[LoadedModel], switch_px: &[f32]) -> Result<ModelSet, ModelError> {
    model_set_with(models, |_| switch_px)
}

/// [`model_set`] with the switch sizes of model `i` given by `switch_px(i)` (WP11.20w-1: a tree leaves its finest
/// level at another size than a tank).
///
/// # Errors
/// As [`model_set`].
pub fn model_set_with<'a>(
    models: &[LoadedModel],
    switch_px: impl Fn(usize) -> &'a [f32],
) -> Result<ModelSet, ModelError> {
    let mut extra = Vec::new();
    let mut chains = Vec::new();
    for (i, model) in models.iter().enumerate() {
        let switch_px = switch_px(i);
        let mut levels = Vec::new();
        let mut anchors = Vec::new();
        for level in &model.levels {
            anchors.push(
                level
                    .anchors
                    .iter()
                    .map(|a| RigAnchor {
                        name: a.name.clone(),
                        parent: a.parent.map(|p| p as u8),
                        local: a.local,
                    })
                    .collect::<Vec<_>>(),
            );
            let mut parts = Vec::new();
            for part in &level.parts {
                let mesh = MeshId(
                    u16::try_from(BUILTIN_MESHES + extra.len())
                        .map_err(|_| ModelError::UnknownMesh)?,
                );
                extra.push(part.mesh.clone());
                parts.push(RigPart {
                    mesh,
                    parent: part.parent.map(|p| p as u8),
                    rest: part.rest,
                    joint: part.joint,
                });
            }
            levels.push(parts);
        }
        let n = levels.len();
        if switch_px.len() + 1 < n {
            return Err(ModelError::SwitchCount);
        }
        let bounds = bounds_of(model);
        chains.push(
            ModelLods::with_parts(levels, switch_px[..n - 1].to_vec(), bounds)?
                .with_anchors(anchors),
        );
    }
    ModelSet::new(extra, chains)
}

/// The box of the finest level (rest pose; a skinned part in every pose of its clips), the box of its rest pose
/// alone, and the farthest any vertex of any level can get from the origin with the joints turned.
pub fn bounds_of(model: &LoadedModel) -> ModelBounds {
    let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let (mut rest_min, mut rest_max) = (min, max);
    let mut reach: f32 = 0.0;
    for (li, level) in model.levels.iter().enumerate() {
        let rig: Vec<RigPart> = level
            .parts
            .iter()
            .map(|p| RigPart {
                mesh: MeshId(0),
                parent: p.parent.map(|q| q as u8),
                rest: p.rest,
                joint: p.joint,
            })
            .collect();
        let mut world = [Mat4::IDENTITY; MAX_PARTS];
        pose_parts(Mat4::IDENTITY, &rig, PartAngles::default(), &mut world);
        // Upper bound of a part's origin distance under any joint angles.
        let mut origin_reach = [0.0_f32; MAX_PARTS];
        for (i, part) in level.parts.iter().enumerate().take(MAX_PARTS) {
            let up = part.parent.map_or(0.0, |p| origin_reach[p]);
            let linear = Mat3::from_mat4(part.rest);
            let stretch = linear
                .col(0)
                .length()
                .max(linear.col(1).length())
                .max(linear.col(2).length());
            // A barrel slides back along its own -X by up to the longest recoil the look accepts
            // (WP11.8b), which moves its origin and everything under it.
            // A load sinks by up to the most the look accepts (and only narrows).
            let slide = match part.joint {
                Joint::Pitch => stretch * sf_data::vehicle_look::MAX_RECOIL_M,
                Joint::Load => stretch * sf_data::vehicle_look::MAX_LOAD_SINK_M,
                Joint::Yaw | Joint::Fixed => 0.0,
            };
            origin_reach[i] = up + part.rest.w_axis.truncate().length() + slide;
            // A skinned part (WP11.7e-1) is bounded over every baked frame of every clip, not by
            // its rest pose: the corners of that box stand in for its vertices.
            let posed: Vec<Vec3>;
            let points: Box<dyn Iterator<Item = Vec3>> = match &part.mesh.animation {
                Some(anim) if part.mesh.is_skinned() => {
                    let positions: Vec<[f32; 3]> =
                        part.mesh.vertices.iter().map(|v| v.position).collect();
                    posed = match anim.pose_bounds(&positions, &part.mesh.skin) {
                        Some((lo, hi)) => (0..8)
                            .map(|c| {
                                Vec3::new(
                                    if c & 1 == 0 { lo.x } else { hi.x },
                                    if c & 2 == 0 { lo.y } else { hi.y },
                                    if c & 4 == 0 { lo.z } else { hi.z },
                                )
                            })
                            .collect(),
                        None => Vec::new(),
                    };
                    Box::new(posed.iter().copied())
                }
                _ => Box::new(part.mesh.vertices.iter().map(|v| Vec3::from(v.position))),
            };
            if li == 0 {
                for (v, vertex) in part.mesh.vertices.iter().enumerate() {
                    let at = match &part.mesh.animation {
                        Some(anim) if part.mesh.is_skinned() => crate::skin::skin_point(
                            anim,
                            &part.mesh.skin[v],
                            vertex.position,
                            crate::skin::AnimInstance::REST,
                        ),
                        _ => Vec3::from(vertex.position),
                    };
                    let w = world[i].transform_point3(at);
                    rest_min = rest_min.min(w);
                    rest_max = rest_max.max(w);
                }
            }
            for p in points {
                reach = reach.max(origin_reach[i] + stretch * p.length());
                if li == 0 {
                    let w = world[i].transform_point3(p);
                    min = min.min(w);
                    max = max.max(w);
                }
            }
        }
    }
    if min.x > max.x {
        (min, max) = (Vec3::ZERO, Vec3::ZERO);
        (rest_min, rest_max) = (min, max);
    }
    ModelBounds {
        min,
        max,
        rest_min,
        rest_max,
        reach,
    }
}

/// A minimal glTF 2.0 binary writer for test fixtures (the orientation
/// model, broken files): nodes with a name, a translation and at most one
/// mesh of one triangle-list primitive with positions, normals and a
/// material colour. Not a general exporter.
pub mod writer {
    /// A mesh primitive: corners, normals, triangle indices and a material.
    #[derive(Clone, Debug, Default)]
    pub struct Prim {
        pub positions: Vec<[f32; 3]>,
        pub normals: Vec<[f32; 3]>,
        pub indices: Vec<u32>,
        /// Index into [`Scene::materials`].
        pub material: usize,
        /// glTF primitive mode; `None` = triangles (tests write others).
        pub mode: Option<u32>,
        /// Written as `COLOR_0` when set (tests: baked shading).
        pub colors: Option<Colors>,
        /// Written as `TEXCOORD_0` when set (tests: textures, WP11.7b).
        pub uvs: Option<Vec<[f32; 2]>>,
    }

    /// An image of [`Scene::images`]: PNG (or other) bytes in the `BIN`
    /// chunk with a mime type, or an external URI (tests: refused).
    #[derive(Clone, Debug)]
    pub enum Image {
        Embedded { bytes: Vec<u8>, mime: String },
        Uri(String),
    }

    /// A `COLOR_0` accessor: float `VEC3` or normalised unsigned byte `VEC4`.
    #[derive(Clone, Debug)]
    pub enum Colors {
        F32(Vec<[f32; 3]>),
        U8(Vec<[u8; 4]>),
    }

    /// A node: name, translation, optional mesh primitive, children.
    #[derive(Clone, Debug, Default)]
    pub struct Node {
        pub name: String,
        pub translation: [f32; 3],
        /// Written as `scale` when set (tests: mirrors, non-uniform scale).
        pub scale: Option<[f32; 3]>,
        /// Written as a raw `matrix` (16 numbers, column-major as in glTF)
        /// instead of `translation` and `scale` when set (tests: a shear).
        pub matrix: Option<[f32; 16]>,
        pub prim: Option<Prim>,
        pub children: Vec<usize>,
    }

    /// The whole file: materials `(name, linear rgb)`, nodes, root nodes.
    #[derive(Clone, Debug, Default)]
    pub struct Scene {
        pub materials: Vec<(String, [f32; 3])>,
        pub nodes: Vec<Node>,
        pub roots: Vec<usize>,
        /// Written as `asset.version` (normally `"2.0"`).
        pub version: String,
        /// Extra top-level JSON members, e.g. `"skins":[...]` (tests).
        pub extra_json: String,
        /// Images; texture `i` is image `i` with one shared sampler.
        pub images: Vec<Image>,
        /// `(material, texture)`: the material's `baseColorTexture`.
        pub base_textures: Vec<(usize, usize)>,
        /// `(material, texture)`: the material's `normalTexture` (WP11.11h: the packed detail image).
        pub normal_textures: Vec<(usize, usize)>,
        /// `(image, name)`: the glTF `name` of an image (a detail image is named `sf_detail...`).
        pub image_names: Vec<(usize, String)>,
        /// `(material, alphaCutoff)`: the material is written `alphaMode` `MASK` (WP11.11g), with the
        /// cutoff when given (glTF's default 0.5 otherwise).
        pub masks: Vec<(usize, Option<f32>)>,
        /// Materials written `alphaMode` `BLEND` (tests: refused).
        pub blends: Vec<usize>,
    }

    fn list<T: std::fmt::Display>(v: impl IntoIterator<Item = T>) -> String {
        v.into_iter()
            .map(|x| x.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }

    fn f(v: f32) -> String {
        // Debug keeps a decimal point and round-trips exactly.
        format!("{v:?}")
    }

    /// The `.glb` bytes of `scene`.
    pub fn write(scene: &Scene) -> Vec<u8> {
        write_with_gear(scene, &[])
    }

    /// The `.glb` bytes of `scene` with gear data (WP11.11o, `docs/rules/gear_data.md`): for each
    /// `(node, vertices)` the node's primitive also gets `TEXCOORD_1` = `(ax, ay)`, `TEXCOORD_2` =
    /// `(rate, wrap_m)` and `TEXCOORD_3` = `(kind, channel)`, one entry per vertex.
    pub fn write_with_gear(
        scene: &Scene,
        gear: &[(usize, Vec<crate::gear::GearVertex>)],
    ) -> Vec<u8> {
        let mut bin: Vec<u8> = Vec::new();
        let (mut views, mut accessors, mut meshes) = (Vec::new(), Vec::new(), Vec::new());
        let mut nodes_json = Vec::new();
        for (node_index, node) in scene.nodes.iter().enumerate() {
            let mut members = vec![format!("\"name\":\"{}\"", node.name)];
            if let Some(m) = node.matrix {
                members.push(format!("\"matrix\":[{}]", list(m.map(f))));
            } else {
                members.push(format!(
                    "\"translation\":[{},{},{}]",
                    f(node.translation[0]),
                    f(node.translation[1]),
                    f(node.translation[2])
                ));
                if let Some(s) = node.scale {
                    members.push(format!("\"scale\":[{},{},{}]", f(s[0]), f(s[1]), f(s[2])));
                }
            }
            if !node.children.is_empty() {
                members.push(format!("\"children\":[{}]", list(&node.children)));
            }
            if let Some(p) = &node.prim {
                let mut attr = Vec::new();
                for (data, kind) in [(&p.positions, "POSITION"), (&p.normals, "NORMAL")] {
                    let offset = bin.len();
                    for v in data.iter() {
                        for c in v {
                            bin.extend_from_slice(&c.to_le_bytes());
                        }
                    }
                    views.push(format!(
                        "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{}}}",
                        data.len() * 12
                    ));
                    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
                    for v in data.iter() {
                        for k in 0..3 {
                            lo[k] = lo[k].min(v[k]);
                            hi[k] = hi[k].max(v[k]);
                        }
                    }
                    let bounds = if kind == "POSITION" {
                        format!(
                            ",\"min\":[{}],\"max\":[{}]",
                            list(lo.map(f)),
                            list(hi.map(f))
                        )
                    } else {
                        String::new()
                    };
                    accessors.push(format!(
                        "{{\"bufferView\":{},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\"{bounds}}}",
                        views.len() - 1,
                        data.len()
                    ));
                    attr.push(format!("\"{kind}\":{}", accessors.len() - 1));
                }
                if let Some(colors) = &p.colors {
                    let offset = bin.len();
                    let (count, kind) = match colors {
                        Colors::F32(c) => {
                            for v in c {
                                for x in v {
                                    bin.extend_from_slice(&x.to_le_bytes());
                                }
                            }
                            (c.len(), "\"componentType\":5126,\"type\":\"VEC3\"")
                        }
                        Colors::U8(c) => {
                            for v in c {
                                bin.extend_from_slice(v);
                            }
                            (
                                c.len(),
                                "\"componentType\":5121,\"normalized\":true,\"type\":\"VEC4\"",
                            )
                        }
                    };
                    views.push(format!(
                        "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{}}}",
                        bin.len() - offset
                    ));
                    accessors.push(format!(
                        "{{\"bufferView\":{},\"count\":{count},{kind}}}",
                        views.len() - 1
                    ));
                    attr.push(format!("\"COLOR_0\":{}", accessors.len() - 1));
                }
                if let Some(uvs) = &p.uvs {
                    let offset = bin.len();
                    for v in uvs {
                        for x in v {
                            bin.extend_from_slice(&x.to_le_bytes());
                        }
                    }
                    views.push(format!(
                        "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{}}}",
                        uvs.len() * 8
                    ));
                    accessors.push(format!(
                        "{{\"bufferView\":{},\"componentType\":5126,\"count\":{},\"type\":\"VEC2\"}}",
                        views.len() - 1,
                        uvs.len()
                    ));
                    attr.push(format!("\"TEXCOORD_0\":{}", accessors.len() - 1));
                }
                if let Some((_, g)) = gear.iter().find(|(n, _)| *n == node_index) {
                    for set in 0..3 {
                        let offset = bin.len();
                        for v in g {
                            for x in &v[set * 2..set * 2 + 2] {
                                bin.extend_from_slice(&x.to_le_bytes());
                            }
                        }
                        views.push(format!(
                            "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{}}}",
                            g.len() * 8
                        ));
                        accessors.push(format!(
                            "{{\"bufferView\":{},\"componentType\":5126,\"count\":{},\"type\":\"VEC2\"}}",
                            views.len() - 1,
                            g.len()
                        ));
                        attr.push(format!("\"TEXCOORD_{}\":{}", set + 1, accessors.len() - 1));
                    }
                }
                let offset = bin.len();
                for i in &p.indices {
                    bin.extend_from_slice(&i.to_le_bytes());
                }
                views.push(format!(
                    "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{}}}",
                    p.indices.len() * 4
                ));
                accessors.push(format!(
                    "{{\"bufferView\":{},\"componentType\":5125,\"count\":{},\"type\":\"SCALAR\"}}",
                    views.len() - 1,
                    p.indices.len()
                ));
                let mode = p.mode.map_or(String::new(), |m| format!(",\"mode\":{m}"));
                meshes.push(format!(
                    "{{\"primitives\":[{{\"attributes\":{{{}}},\"indices\":{},\"material\":{}{mode}}}]}}",
                    attr.join(","),
                    accessors.len() - 1,
                    p.material
                ));
                members.push(format!("\"mesh\":{}", meshes.len() - 1));
            }
            nodes_json.push(format!("{{{}}}", members.join(",")));
        }
        let mut images_json = Vec::new();
        for image in &scene.images {
            match image {
                Image::Embedded { bytes, mime } => {
                    while !bin.len().is_multiple_of(4) {
                        bin.push(0);
                    }
                    let offset = bin.len();
                    bin.extend_from_slice(bytes);
                    views.push(format!(
                        "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{}}}",
                        bytes.len()
                    ));
                    let name = scene
                        .image_names
                        .iter()
                        .find(|(i, _)| *i == images_json.len())
                        .map_or(String::new(), |(_, n)| format!(",\"name\":\"{n}\""));
                    images_json.push(format!(
                        "{{\"bufferView\":{},\"mimeType\":\"{mime}\"{name}}}",
                        views.len() - 1
                    ));
                }
                Image::Uri(uri) => images_json.push(format!("{{\"uri\":\"{uri}\"}}")),
            }
        }
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let materials = scene
            .materials
            .iter()
            .enumerate()
            .map(|(m, (name, c))| {
                let tex = scene
                    .base_textures
                    .iter()
                    .find(|(mat, _)| *mat == m)
                    .map_or(String::new(), |(_, t)| {
                        format!(",\"baseColorTexture\":{{\"index\":{t}}}")
                    });
                let normal = scene
                    .normal_textures
                    .iter()
                    .find(|(mat, _)| *mat == m)
                    .map_or(String::new(), |(_, t)| {
                        format!(",\"normalTexture\":{{\"index\":{t}}}")
                    });
                let alpha = if let Some((_, cutoff)) = scene.masks.iter().find(|(mat, _)| *mat == m) {
                    cutoff.map_or(",\"alphaMode\":\"MASK\"".to_string(), |c| {
                        format!(",\"alphaMode\":\"MASK\",\"alphaCutoff\":{}", f(c))
                    })
                } else if scene.blends.contains(&m) {
                    ",\"alphaMode\":\"BLEND\"".to_string()
                } else {
                    String::new()
                };
                format!(
                    "{{\"name\":\"{name}\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":[{},{},{},1.0]{tex}}}{normal}{alpha}}}",
                    f(c[0]),
                    f(c[1]),
                    f(c[2])
                )
            })
            .collect::<Vec<_>>();
        let textures_json = if scene.images.is_empty() {
            String::new()
        } else {
            format!(
                ",\"samplers\":[{{}}],\"images\":[{}],\"textures\":[{}]",
                images_json.join(","),
                (0..scene.images.len())
                    .map(|i| format!("{{\"sampler\":0,\"source\":{i}}}"))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        };
        let mut json = format!(
            "{{\"asset\":{{\"version\":\"{}\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[{}]}}],\"nodes\":[{}],\"meshes\":[{}],\"materials\":[{}],\"accessors\":[{}],\"bufferViews\":[{}],\"buffers\":[{{\"byteLength\":{}}}]{}{}}}",
            scene.version,
            list(&scene.roots),
            nodes_json.join(","),
            meshes.join(","),
            materials.join(","),
            accessors.join(","),
            views.join(","),
            bin.len(),
            textures_json,
            scene.extra_json
        )
        .into_bytes();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let total = 12 + 8 + json.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&json);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
        out
    }

    /// Material colours of the [`orientation`] model.
    pub const FRONT_RED: [f32; 3] = [0.80, 0.04, 0.04];
    pub const TOP_GREEN: [f32; 3] = [0.04, 0.70, 0.04];
    pub const RIGHT_BLUE: [f32; 3] = [0.04, 0.08, 0.85];
    pub const STEEL: [f32; 3] = [0.30, 0.30, 0.30];
    pub const DARK: [f32; 3] = [0.05, 0.05, 0.05];

    /// The orientation test model, written in the source axes `axes`: in
    /// engine axes a hull box `x -1..1, y 0..1, z -0.5..0.5` whose front
    /// (`+X`) face is red, top (`+Y`) green and right (`+Z`) blue, the other
    /// three steel grey, each face its own mesh node (so the loader has to
    /// merge them); a team-coloured turret box on top at `(0, 1, 0)` and a
    /// dark barrel along the front at `(0.3, 0.2, 0)` from the turret. One
    /// level, `orient_LOD0`. Loading it with the same `axes` must give back
    /// exactly that.
    pub fn orientation(axes: &super::AxisConvention) -> Scene {
        use glam::Vec3;
        let c = axes.rotation().expect("a valid convention");
        let s = axes.metres_per_unit;
        // Engine -> source: the inverse of `s * C`.
        let to_source = |v: Vec3| (c.transpose() * v) / s;
        let source_box = |lo: [f32; 3], hi: [f32; 3]| {
            let (a, b) = (to_source(Vec3::from(lo)), to_source(Vec3::from(hi)));
            (a.min(b).to_array(), a.max(b).to_array())
        };
        let materials = vec![
            ("front".to_owned(), FRONT_RED),
            ("top".to_owned(), TOP_GREEN),
            ("right".to_owned(), RIGHT_BLUE),
            ("steel".to_owned(), STEEL),
            ("team".to_owned(), [0.9, 0.9, 0.9]),
            ("dark".to_owned(), DARK),
        ];
        // Material of a box face by where its normal points in engine axes.
        let face_material = |normal: [f32; 3]| {
            let n = c * Vec3::from(normal);
            if n.x > 0.5 {
                0
            } else if n.y > 0.5 {
                1
            } else if n.z > 0.5 {
                2
            } else {
                3
            }
        };
        let mut nodes = vec![
            Node {
                name: "orient_LOD0".into(),
                children: vec![1],
                ..Node::default()
            },
            Node {
                name: "hull_LOD0".into(),
                ..Node::default()
            },
        ];
        let (lo, hi) = source_box([-1.0, 0.0, -0.5], [1.0, 1.0, 0.5]);
        for (i, mut prim) in box_faces(lo, hi, [0; 6]).into_iter().enumerate() {
            prim.material = face_material(prim.normals[0]);
            nodes.push(Node {
                name: format!("hull_face{i}_LOD0"),
                prim: Some(prim),
                ..Node::default()
            });
            let last = nodes.len() - 1;
            nodes[1].children.push(last);
        }
        let turret = nodes.len();
        nodes.push(Node {
            name: "turret_LOD0".into(),
            translation: to_source(Vec3::new(0.0, 1.0, 0.0)).to_array(),
            ..Node::default()
        });
        nodes[1].children.push(turret);
        let (lo, hi) = source_box([-0.3, 0.0, -0.3], [0.3, 0.4, 0.3]);
        for (i, prim) in box_faces(lo, hi, [4; 6]).into_iter().enumerate() {
            nodes.push(Node {
                name: format!("turret_team{i}_LOD0"),
                prim: Some(prim),
                ..Node::default()
            });
            let last = nodes.len() - 1;
            nodes[turret].children.push(last);
        }
        let barrel = nodes.len();
        nodes.push(Node {
            name: "barrel_LOD0".into(),
            translation: to_source(Vec3::new(0.3, 0.2, 0.0)).to_array(),
            ..Node::default()
        });
        nodes[turret].children.push(barrel);
        let (lo, hi) = source_box([0.0, -0.05, -0.05], [0.8, 0.05, 0.05]);
        for (i, prim) in box_faces(lo, hi, [5; 6]).into_iter().enumerate() {
            nodes.push(Node {
                name: format!("barrel_dark{i}_LOD0"),
                prim: Some(prim),
                ..Node::default()
            });
            let last = nodes.len() - 1;
            nodes[barrel].children.push(last);
        }
        Scene {
            materials,
            nodes,
            roots: vec![0],
            version: "2.0".into(),
            extra_json: String::new(),
            ..Scene::default()
        }
    }

    /// Flat-shaded box `lo..hi` with one material per face, in the order
    /// `+X, -X, +Y, -Y, +Z, -Z` (counter-clockwise from outside).
    pub fn box_faces(lo: [f32; 3], hi: [f32; 3], materials: [usize; 6]) -> Vec<Prim> {
        let c = |x: bool, y: bool, z: bool| {
            [
                if x { hi[0] } else { lo[0] },
                if y { hi[1] } else { lo[1] },
                if z { hi[2] } else { lo[2] },
            ]
        };
        let faces: [([[f32; 3]; 4], [f32; 3]); 6] = [
            (
                [
                    c(true, false, false),
                    c(true, true, false),
                    c(true, true, true),
                    c(true, false, true),
                ],
                [1.0, 0.0, 0.0],
            ),
            (
                [
                    c(false, false, false),
                    c(false, false, true),
                    c(false, true, true),
                    c(false, true, false),
                ],
                [-1.0, 0.0, 0.0],
            ),
            (
                [
                    c(false, true, false),
                    c(false, true, true),
                    c(true, true, true),
                    c(true, true, false),
                ],
                [0.0, 1.0, 0.0],
            ),
            (
                [
                    c(false, false, false),
                    c(true, false, false),
                    c(true, false, true),
                    c(false, false, true),
                ],
                [0.0, -1.0, 0.0],
            ),
            (
                [
                    c(false, false, true),
                    c(true, false, true),
                    c(true, true, true),
                    c(false, true, true),
                ],
                [0.0, 0.0, 1.0],
            ),
            (
                [
                    c(false, false, false),
                    c(false, true, false),
                    c(true, true, false),
                    c(true, false, false),
                ],
                [0.0, 0.0, -1.0],
            ),
        ];
        faces
            .iter()
            .zip(materials)
            .map(|((corners, n), material)| Prim {
                positions: corners.to_vec(),
                normals: vec![*n; 4],
                indices: vec![0, 1, 2, 0, 2, 3],
                material,
                mode: None,
                colors: None,
                uvs: None,
            })
            .collect()
    }
}

/// The models of a pack as listed in `assets/config/models.ron`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackFile {
    pub packs: std::collections::BTreeMap<String, PackSpec>,
}

/// One pack: a directory under `assets/`, its axes, switch sizes and models.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackSpec {
    pub dir: String,
    pub axes: AxisConvention,
    /// Switch sizes between the levels in pixels (one fewer than the levels).
    pub lod_px: Vec<f32>,
    /// Model `i` is the look of unit kind `i` (wrapping around).
    pub models: Vec<PackModel>,
}

/// One model of a pack: the `.glb` file and the strategic icon of its kind.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackModel {
    pub file: String,
    pub icon: crate::icons::IconShape,
    /// The switch sizes of this model alone, in place of the pack's (WP11.20w-1). Empty: the pack's. They are
    /// pixels of the *diameter of the model's box*, as the pack's are, not of its height.
    #[serde(default)]
    pub lod_px: Vec<f32>,
}

impl PackSpec {
    /// The switch sizes of the model in `file` (a name inside the pack's directory): its own, or the pack's.
    pub fn lod_px_of(&self, file: &str) -> &[f32] {
        self.models
            .iter()
            .find(|m| m.file == file && !m.lod_px.is_empty())
            .map_or(&self.lod_px, |m| &m.lod_px)
    }
}

/// A pack loaded: the models in kind order with their icons.
pub struct LoadedPack {
    /// The models as loaded, each once.
    pub models: Vec<LoadedModel>,
    /// The icon of each *shape* of [`LoadedPack::set`]; the same length as
    /// `set.models()`. For a pack from `models.ron` that is one per model; a
    /// roster (`sf_game`) may list a model under several icons (the same
    /// meshes, one shape per icon).
    pub icons: Vec<crate::icons::IconId>,
    pub set: ModelSet,
}

impl LoadedPack {
    /// One shape per model: its real size (finest level) and the icon of its
    /// kind.
    fn shapes(&self) -> Vec<crate::style::Shape> {
        self.set
            .models()
            .iter()
            .zip(&self.icons)
            .map(|(chain, &icon)| {
                let b = chain.bounds().copied().unwrap_or(ModelBounds {
                    min: Vec3::ZERO,
                    max: Vec3::ONE,
                    rest_min: Vec3::ZERO,
                    rest_max: Vec3::ONE,
                    reach: 1.0,
                });
                let size = (b.max - b.min).max(Vec3::splat(0.01));
                crate::style::Shape {
                    mesh: crate::scene::MeshKind::Cube,
                    size: [size.x, b.max.y.max(0.01), size.z],
                    icon,
                }
            })
            .collect()
    }

    /// `base` (palette, icon and level settings) with one shape per model:
    /// its real size (finest level) and the icon of its kind.
    pub fn style(&self, base: &crate::Style) -> Result<crate::Style, crate::style::StyleError> {
        base.with_shapes(self.shapes())
    }

    /// The placeholder shapes of `base` followed by one shape per model:
    /// shape `base.shape_count() + i` is model `i`. Goes with the set
    /// `ModelSet::from_style(base).concat(&pack.set)`; this is how the demo
    /// draws cubes, cylinders, cones and glTF models in one scene.
    pub fn style_after(
        &self,
        base: &crate::Style,
    ) -> Result<crate::Style, crate::style::StyleError> {
        let mut shapes = base.shapes().to_vec();
        shapes.extend(self.shapes());
        base.with_shapes(shapes)
    }
}

/// The path of `models.ron` under the assets root.
pub const MODELS_CONFIG: &str = "config/models.ron";

/// Load pack `name` from the text of `models.ron`, with the `.glb` paths
/// relative to `assets`.
pub fn load_pack(config: &str, name: &str, assets: &Path) -> Result<LoadedPack, GlbError> {
    let file: PackFile =
        ron::from_str(config).map_err(|e| GlbError::Invalid(format!("models.ron: {e}")))?;
    let spec = file.packs.get(name).ok_or_else(|| {
        GlbError::Invalid(format!(
            "no model pack {name:?} (known: {})",
            file.packs.keys().cloned().collect::<Vec<_>>().join(", ")
        ))
    })?;
    if spec.models.is_empty() || spec.models.len() > 255 {
        return Err(GlbError::Invalid("a pack needs 1 to 255 models".into()));
    }
    let dir = assets.join(&spec.dir);
    let mut models = Vec::new();
    for m in &spec.models {
        let path = dir.join(&m.file);
        let model = load_glb_file_cached(&path, &spec.axes).map_err(|e| match e {
            GlbError::Io(e) => GlbError::Io(e),
            other => GlbError::Invalid(format!("{}: {other}", path.display())),
        })?;
        let mut model = (*model).clone();
        crate::windows::mark_file(&mut model, &format!("{}/{}", spec.dir, m.file));
        models.push(model);
    }
    let set = model_set_with(&models, |i| spec.lod_px_of(&spec.models[i].file))
        .map_err(|e| GlbError::Invalid(format!("pack {name}: {e}")))?;
    Ok(LoadedPack {
        icons: spec.models.iter().map(|m| m.icon.into()).collect(),
        models,
        set,
    })
}

/// Load one `.glb` file by its path under `assets/` (WP3.2): the model of a
/// unit definition. The file must lie in the directory (`dir`) of a pack in
/// `models.ron`, which says how to read it (axes) and where its levels of
/// detail switch; `icon` is the strategic icon the model's shape gets (an atlas
/// layer, see [`crate::icon_atlas::IconAtlas`]). The
/// result is a pack of one model, so several of them can be joined with
/// [`ModelSet::concat`] without the models having to be one pack's list.
///
/// With `fit` set to `(along x, along z)` metres the model is scaled, the
/// same in every direction, until its finest level just fits a box of that
/// size on the ground (it may grow or shrink, by no more than a factor of 4
/// either way): a building then stands on its footprint of 4 m cells.
pub fn load_pack_model(
    config: &str,
    path: &str,
    icon: crate::icons::IconId,
    assets: &Path,
    fit: Option<(f32, f32)>,
) -> Result<LoadedPack, GlbError> {
    load_pack_model_in(&parse_pack_file(config)?, path, icon, assets, fit)
}

/// `models.ron` read once, for a caller that loads many models ([`load_pack_model_in`]).
///
/// # Errors
/// [`GlbError::Invalid`] when the text is not a pack file.
pub fn parse_pack_file(config: &str) -> Result<PackFile, GlbError> {
    ron::from_str(config).map_err(|e| GlbError::Invalid(format!("models.ron: {e}")))
}

/// [`load_pack_model`] with `models.ron` already parsed ([`parse_pack_file`]).
pub fn load_pack_model_in(
    file: &PackFile,
    path: &str,
    icon: crate::icons::IconId,
    assets: &Path,
    fit: Option<(f32, f32)>,
) -> Result<LoadedPack, GlbError> {
    let (name, spec, inside) = file
        .packs
        .iter()
        .find_map(|(name, spec)| {
            let inside = path.strip_prefix(spec.dir.as_str())?.strip_prefix('/')?;
            Some((name, spec, inside))
        })
        .ok_or_else(|| {
            GlbError::Invalid(format!(
                "{path}: no model pack in models.ron has this directory"
            ))
        })?;
    let file = assets.join(path);
    let model = load_glb_file_cached(&file, &spec.axes).map_err(|e| match e {
        GlbError::Io(e) => GlbError::Io(e),
        other => GlbError::Invalid(format!("{}: {other}", file.display())),
    })?;
    let mut marked = (*model).clone();
    crate::windows::mark_file(&mut marked, path);
    let model = std::sync::Arc::new(marked);
    let model = match fit {
        Some((x, z)) => {
            let b = bounds_of(&model);
            let (have_x, have_z) = (b.max.x - b.min.x, b.max.z - b.min.z);
            if have_x > 0.0 && have_z > 0.0 && x > 0.0 && z > 0.0 {
                model.scaled((x / have_x).min(z / have_z).clamp(0.25, 4.0))
            } else {
                (*model).clone()
            }
        }
        None => (*model).clone(),
    };
    let set = model_set(std::slice::from_ref(&model), spec.lod_px_of(inside))
        .map_err(|e| GlbError::Invalid(format!("pack {name}: {e}")))?;
    Ok(LoadedPack {
        models: vec![model],
        icons: vec![icon],
        set,
    })
}

mod cache;
pub use cache::{CacheStats, cache_stats, load_glb_file_cached};

#[cfg(test)]
mod anchor_tests;
pub mod rifleman_clips;
#[cfg(test)]
mod tests;

/// A minimal writer of skinned test models (WP11.7e-1): one skinned mesh of one primitive under
/// the level root, a chain or tree of joint nodes, the skin and its clips. For fixtures only (the
/// engine's tests and `sf_asset_check`'s); not a general exporter.
pub mod skinned_writer {
    /// A joint node: name, parent joint (`None` = under the level root), translation and an
    /// optional rotation quaternion `[x, y, z, w]`.
    #[derive(Clone, Debug, Default)]
    pub struct JointNode {
        pub name: String,
        pub parent: Option<usize>,
        pub translation: [f32; 3],
        pub rotation: Option<[f32; 4]>,
        /// Written as `scale` when set (refusal tests).
        pub scale: Option<[f32; 3]>,
    }

    /// One channel: the joint it moves, `"translation"`, `"rotation"`, `"scale"` or `"weights"`,
    /// the interpolation (`"LINEAR"`, `"STEP"`, `"CUBICSPLINE"`), the key times and the values
    /// flat (3 or 4 per key).
    #[derive(Clone, Debug, Default)]
    pub struct ChannelSpec {
        pub joint: usize,
        pub path: String,
        pub interpolation: String,
        pub times: Vec<f32>,
        pub values: Vec<f32>,
    }

    #[derive(Clone, Debug, Default)]
    pub struct ClipSpec {
        pub name: String,
        pub channels: Vec<ChannelSpec>,
    }

    /// The whole model, written as `<name>_LOD0` with a skinned `body` mesh node.
    #[derive(Clone, Debug, Default)]
    pub struct SkinnedSpec {
        pub name: String,
        pub color: [f32; 3],
        pub positions: Vec<[f32; 3]>,
        pub normals: Vec<[f32; 3]>,
        pub indices: Vec<u32>,
        pub joints_attr: Vec<[u16; 4]>,
        pub weights: Vec<[f32; 4]>,
        pub joints: Vec<JointNode>,
        /// Column-major, one per joint; `None` writes the skin without them.
        pub inverse_bind: Option<Vec<[f32; 16]>>,
        pub clips: Vec<ClipSpec>,
        /// Also write a morph target on the primitive (a refusal test).
        pub morph_target: bool,
        /// Also write `JOINTS_1`/`WEIGHTS_1` (a refusal test).
        pub second_influences: bool,
        /// Levels of detail: every level is a root `<name>_LOD<n>` with its own skinned `body`
        /// mesh node on the one skin; the joints hang under `_LOD0` only. 0 is read as 1.
        pub lods: usize,
        /// The triangles from this index on (a multiple of 3) are a second primitive with a
        /// second material named `team` (`None` = one primitive, one material).
        pub team_from: Option<usize>,
        /// Translation of every level root (`[0; 3]` = none).
        pub root_translation: [f32; 3],
        /// Translation of the skinned mesh nodes, which glTF ignores (`[0; 3]` = none).
        pub body_translation: [f32; 3],
        /// The skin's joint list as indices into `joints` (`None` = `joints` in order). Joint
        /// attributes and inverse bind matrices follow this list, as in glTF.
        pub skin_order: Option<Vec<usize>>,
        /// Also write a second skin (a refusal test).
        pub second_skin: bool,
        /// Put the mesh and the skin on the level root itself (a refusal test).
        pub skin_on_root: bool,
    }

    struct Bin {
        bin: Vec<u8>,
        views: Vec<String>,
        accessors: Vec<String>,
    }

    impl Bin {
        /// An accessor of `component` (glTF component type) and `kind` over `bytes`.
        fn push(
            &mut self,
            bytes: &[u8],
            component: u32,
            count: usize,
            kind: &str,
            extra: &str,
        ) -> usize {
            while !self.bin.len().is_multiple_of(4) {
                self.bin.push(0);
            }
            let offset = self.bin.len();
            self.bin.extend_from_slice(bytes);
            self.views.push(format!(
                "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{}}}",
                bytes.len()
            ));
            self.accessors.push(format!(
                "{{\"bufferView\":{},\"componentType\":{component},\"count\":{count},\"type\":\"{kind}\"{extra}}}",
                self.views.len() - 1
            ));
            self.accessors.len() - 1
        }

        fn floats(&mut self, v: &[f32], per: usize, kind: &str, extra: &str) -> usize {
            let bytes: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
            self.push(&bytes, 5126, v.len() / per, kind, extra)
        }
    }

    fn f(v: f32) -> String {
        format!("{v:?}")
    }

    /// The `.glb` bytes of `spec`.
    pub fn write(spec: &SkinnedSpec) -> Vec<u8> {
        let mut b = Bin {
            bin: Vec::new(),
            views: Vec::new(),
            accessors: Vec::new(),
        };
        let flat3 = |v: &[[f32; 3]]| v.iter().flatten().copied().collect::<Vec<f32>>();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in &spec.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let bounds = format!(
            ",\"min\":[{}],\"max\":[{}]",
            lo.map(f).join(","),
            hi.map(f).join(",")
        );
        let pos = b.floats(&flat3(&spec.positions), 3, "VEC3", &bounds);
        let nor = b.floats(&flat3(&spec.normals), 3, "VEC3", "");
        let joint_bytes: Vec<u8> = spec
            .joints_attr
            .iter()
            .flatten()
            .flat_map(|j| j.to_le_bytes())
            .collect();
        let jnt = b.push(&joint_bytes, 5123, spec.joints_attr.len(), "VEC4", "");
        let wflat: Vec<f32> = spec.weights.iter().flatten().copied().collect();
        let wgt = b.floats(&wflat, 4, "VEC4", "");
        let split = spec.team_from.unwrap_or(spec.indices.len());
        let mut index_accessors = Vec::new();
        for part in [&spec.indices[..split], &spec.indices[split..]] {
            if part.is_empty() {
                continue;
            }
            let bytes: Vec<u8> = part.iter().flat_map(|i| i.to_le_bytes()).collect();
            index_accessors.push(b.push(&bytes, 5125, part.len(), "SCALAR", ""));
        }
        let mut attributes =
            format!("\"POSITION\":{pos},\"NORMAL\":{nor},\"JOINTS_0\":{jnt},\"WEIGHTS_0\":{wgt}");
        if spec.second_influences {
            attributes.push_str(&format!(",\"JOINTS_1\":{jnt},\"WEIGHTS_1\":{wgt}"));
        }
        let targets = if spec.morph_target {
            format!(",\"targets\":[{{\"POSITION\":{pos}}}]")
        } else {
            String::new()
        };
        // Nodes: per level its root (2n) and its skinned mesh (2n + 1), then the joints.
        let lods = spec.lods.max(1);
        let first = 2 * lods;
        let mut nodes = Vec::new();
        for n in 0..lods {
            let mut root_children = vec![2 * n + 1];
            if n == 0 {
                for (i, j) in spec.joints.iter().enumerate() {
                    if j.parent.is_none() {
                        root_children.push(i + first);
                    }
                }
            }
            let on_root = if spec.skin_on_root {
                ",\"mesh\":0,\"skin\":0"
            } else {
                ""
            };
            nodes.push(format!(
                "{{\"name\":\"{}_LOD{n}\",\"translation\":[{}],\"children\":[{}]{on_root}}}",
                spec.name,
                spec.root_translation.map(f).join(","),
                root_children
                    .iter()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            ));
            nodes.push(format!(
                "{{\"name\":\"body_LOD{n}\",\"translation\":[{}],\"mesh\":0,\"skin\":0}}",
                spec.body_translation.map(f).join(",")
            ));
        }
        for (i, j) in spec.joints.iter().enumerate() {
            let children: Vec<String> = spec
                .joints
                .iter()
                .enumerate()
                .filter(|(_, c)| c.parent == Some(i))
                .map(|(k, _)| (k + first).to_string())
                .collect();
            let mut members = vec![
                format!("\"name\":\"{}\"", j.name),
                format!("\"translation\":[{}]", j.translation.map(f).join(",")),
            ];
            if let Some(r) = j.rotation {
                members.push(format!("\"rotation\":[{}]", r.map(f).join(",")));
            }
            if let Some(s) = j.scale {
                members.push(format!("\"scale\":[{}]", s.map(f).join(",")));
            }
            if !children.is_empty() {
                members.push(format!("\"children\":[{}]", children.join(",")));
            }
            nodes.push(format!("{{{}}}", members.join(",")));
        }
        let order: Vec<usize> = spec
            .skin_order
            .clone()
            .unwrap_or_else(|| (0..spec.joints.len()).collect());
        let joint_list: Vec<String> = order.iter().map(|i| (i + first).to_string()).collect();
        let second_skin = if spec.second_skin {
            format!(",{{\"joints\":[{first}]}}")
        } else {
            String::new()
        };
        let ibm = match &spec.inverse_bind {
            Some(m) => {
                let flat: Vec<f32> = m.iter().flatten().copied().collect();
                let at = b.floats(&flat, 16, "MAT4", "");
                format!(",\"inverseBindMatrices\":{at}")
            }
            None => String::new(),
        };
        let mut animations = Vec::new();
        for clip in &spec.clips {
            let (mut channels, mut samplers) = (Vec::new(), Vec::new());
            for (k, ch) in clip.channels.iter().enumerate() {
                let t_max = ch.times.iter().copied().fold(0.0, f32::max);
                let t_min = ch.times.iter().copied().fold(f32::MAX, f32::min);
                let input = b.floats(
                    &ch.times,
                    1,
                    "SCALAR",
                    &format!(",\"min\":[{}],\"max\":[{}]", f(t_min), f(t_max)),
                );
                let (per, kind) = match ch.path.as_str() {
                    "rotation" => (4, "VEC4"),
                    "weights" => (1, "SCALAR"),
                    _ => (3, "VEC3"),
                };
                let output = b.floats(&ch.values, per, kind, "");
                samplers.push(format!(
                    "{{\"input\":{input},\"output\":{output},\"interpolation\":\"{}\"}}",
                    ch.interpolation
                ));
                channels.push(format!(
                    "{{\"sampler\":{k},\"target\":{{\"node\":{},\"path\":\"{}\"}}}}",
                    ch.joint + first,
                    ch.path
                ));
            }
            animations.push(format!(
                "{{\"name\":\"{}\",\"channels\":[{}],\"samplers\":[{}]}}",
                clip.name,
                channels.join(","),
                samplers.join(",")
            ));
        }
        let animations = if animations.is_empty() {
            String::new()
        } else {
            format!(",\"animations\":[{}]", animations.join(","))
        };
        while !b.bin.len().is_multiple_of(4) {
            b.bin.push(0);
        }
        let [r, g, bl] = spec.color;
        let primitives: Vec<String> = index_accessors
            .iter()
            .enumerate()
            .map(|(m, idx)| {
                format!(
                    "{{\"attributes\":{{{attributes}}},\"indices\":{idx},\"material\":{m}{targets}}}"
                )
            })
            .collect();
        let scene_nodes: Vec<String> = (0..lods).map(|n| (2 * n).to_string()).collect();
        let mut json = format!(
            "{{\"asset\":{{\"version\":\"2.0\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[{}]}}],\
             \"nodes\":[{}],\"meshes\":[{{\"primitives\":[{}]}}],\
             \"materials\":[{{\"name\":\"paint\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":[{},{},{},1.0]}}}},\
             {{\"name\":\"team\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":[1.0,1.0,1.0,1.0]}}}}],\
             \"skins\":[{{\"joints\":[{}]{ibm}}}{second_skin}]{animations},\
             \"accessors\":[{}],\"bufferViews\":[{}],\"buffers\":[{{\"byteLength\":{}}}]}}",
            scene_nodes.join(","),
            nodes.join(","),
            primitives.join(","),
            f(r),
            f(g),
            f(bl),
            joint_list.join(","),
            b.accessors.join(","),
            b.views.join(","),
            b.bin.len()
        )
        .into_bytes();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let total = 12 + 8 + json.len() + 8 + b.bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&json);
        out.extend_from_slice(&(b.bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&b.bin);
        out
    }

    /// A box `x, z in [-w, w]`, `y in [y0, y1]`, all its vertices on `joint` with weight 1:
    /// 24 vertices (flat faces), 36 indices, appended to `spec`.
    pub fn push_box(spec: &mut SkinnedSpec, w: f32, y0: f32, y1: f32, joint: u16) {
        push_cuboid(spec, [-w, y0, -w], [w, y1, w], joint);
    }

    /// The box `lo..hi` on `joint` with weight 1 (24 vertices, 36 indices).
    pub fn push_cuboid(spec: &mut SkinnedSpec, lo: [f32; 3], hi: [f32; 3], joint: u16) {
        let ([x0, y0, z0], [x1, y1, z1]) = (lo, hi);
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            (
                [0.0, 1.0, 0.0],
                [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
            ),
            (
                [0.0, -1.0, 0.0],
                [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            ),
            (
                [1.0, 0.0, 0.0],
                [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
            ),
            (
                [-1.0, 0.0, 0.0],
                [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
            ),
            (
                [0.0, 0.0, 1.0],
                [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            ),
            (
                [0.0, 0.0, -1.0],
                [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
            ),
        ];
        for (n, corners) in faces {
            let base = spec.positions.len() as u32;
            for c in corners {
                spec.positions.push(c);
                spec.normals.push(n);
                spec.joints_attr.push([joint, 0, 0, 0]);
                spec.weights.push([1.0, 0.0, 0.0, 0.0]);
            }
            spec.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    /// The column-major translation matrix by `t`.
    pub fn translation(t: [f32; 3]) -> [f32; 16] {
        [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, t[0], t[1], t[2], 1.0,
        ]
    }

    /// The test bar (WP11.7e-1): two joints, `root` at the origin and `tip` at `(0, 1, 0)` under
    /// it; a box `y 0..1` on `root` and a box `y 1..2` on `tip`, both 0.2 wide, in `color`. Clips:
    /// - `bend` (1 s, LINEAR): `tip` turns from 0 to 90 degrees about `+Z`;
    /// - `jump` (2/30 s, LINEAR): `root` moves `x` 0 -> 1 -> 0 over its keys, two frames;
    /// - `lift` (0.5 s, STEP): `root` at `y` 0 until 0.25 s, then 0.5.
    pub fn bar(color: [f32; 3]) -> SkinnedSpec {
        let mut spec = SkinnedSpec {
            name: "bar".into(),
            color,
            joints: vec![
                JointNode {
                    name: "root".into(),
                    ..JointNode::default()
                },
                JointNode {
                    name: "tip".into(),
                    parent: Some(0),
                    translation: [0.0, 1.0, 0.0],
                    ..JointNode::default()
                },
            ],
            inverse_bind: Some(vec![translation([0.0; 3]), translation([0.0, -1.0, 0.0])]),
            ..SkinnedSpec::default()
        };
        push_box(&mut spec, 0.1, 0.0, 1.0, 0);
        push_box(&mut spec, 0.1, 1.0, 2.0, 1);
        let half = std::f32::consts::FRAC_PI_4;
        spec.clips = vec![
            ClipSpec {
                name: "bend".into(),
                channels: vec![ChannelSpec {
                    joint: 1,
                    path: "rotation".into(),
                    interpolation: "LINEAR".into(),
                    times: vec![0.0, 1.0],
                    values: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, half.sin(), half.cos()],
                }],
            },
            ClipSpec {
                name: "jump".into(),
                channels: vec![ChannelSpec {
                    joint: 0,
                    path: "translation".into(),
                    interpolation: "LINEAR".into(),
                    times: vec![0.0, 1.0 / 30.0, 2.0 / 30.0],
                    values: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                }],
            },
            ClipSpec {
                name: "lift".into(),
                channels: vec![ChannelSpec {
                    joint: 0,
                    path: "translation".into(),
                    interpolation: "STEP".into(),
                    times: vec![0.0, 0.25, 0.5],
                    values: vec![0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.5, 0.0],
                }],
            },
        ];
        spec
    }

    /// The trial rig of WP11.7e-2: a blocky figure of seven joints with the four clips of the unit
    /// animation convention (`idle`, `walk`, `fire`, `die`; `docs/conventions.md` section 12),
    /// written by this code and by nothing else (no external mesh, no Blender): the dev look entry
    /// `sf_game --anim-trial` drew a rifleman with it until WP11.7f-0 (now the generated MakeHuman
    /// rifleman; this rig stays for the engine tests), `assets/dev_anim_v1/trial_rig.glb` is its
    /// output byte for byte (a test compares them).
    ///
    /// Metres, the front along `+X`, the right side `+Z`, the feet at `y = 0` in the bind pose, about
    /// 1.74 m tall. The chest plate is the `team` material (the player colour), the rest `paint`.
    ///
    /// Joints: `hips` (root, 0.95 m up), `chest` (child of hips), `head` (chest), `arm_r`, `arm_l`
    /// (chest), `leg_r`, `leg_l` (hips). Every vertex has weight 1 on one joint. A joint turns about
    /// `+Z` by a positive angle swings what hangs below it forward (`+X`).
    ///
    /// - `idle`: 2.0 s loop, a breath (the chest tips 2 degrees, the hips sink 5 mm).
    /// - `walk`: 1.0 s loop, two steps; the legs swing 30 degrees either way, the arms 20, the hips sit
    ///   at the height that keeps the planted foot on the ground. One step is `2 * 0.95 * sin(30)` =
    ///   0.95 m, so the clip is planted at 1.9 m/s (`stride_speed` of `anim_look.ron`).
    /// - `fire`: 0.5 s once: the arms come up to 80 degrees and the chest recoils, back to the bind
    ///   pose at the end.
    /// - `die`: 1.2 s once: the hips turn 90 degrees about `+Z` and drop to 0.2 m, the figure lies
    ///   on its back (head towards `-X`) and holds.
    pub fn trial_figure() -> SkinnedSpec {
        const COLOR: [f32; 3] = [0.30, 0.36, 0.22];
        // name, parent, local translation.
        let joints: [(&str, Option<usize>, [f32; 3]); 7] = [
            ("hips", None, [0.0, 0.95, 0.0]),
            ("chest", Some(0), [0.0, 0.15, 0.0]),
            ("head", Some(1), [0.0, 0.45, 0.0]),
            ("arm_r", Some(1), [0.0, 0.30, 0.25]),
            ("arm_l", Some(1), [0.0, 0.30, -0.25]),
            ("leg_r", Some(0), [0.0, 0.0, 0.12]),
            ("leg_l", Some(0), [0.0, 0.0, -0.12]),
        ];
        // World position of every joint in the bind pose (no rotations in the rest pose).
        let mut world = [[0.0_f32; 3]; 7];
        for (i, (_, parent, t)) in joints.iter().enumerate() {
            let base = parent.map_or([0.0; 3], |p| world[p]);
            world[i] = [base[0] + t[0], base[1] + t[1], base[2] + t[2]];
        }
        let mut spec = SkinnedSpec {
            name: "trial_rig".into(),
            color: COLOR,
            joints: joints
                .iter()
                .map(|(name, parent, t)| JointNode {
                    name: (*name).into(),
                    parent: *parent,
                    translation: *t,
                    ..JointNode::default()
                })
                .collect(),
            inverse_bind: Some(
                world
                    .iter()
                    .map(|w| translation([-w[0], -w[1], -w[2]]))
                    .collect(),
            ),
            ..SkinnedSpec::default()
        };
        // Paint first, then the team plate (the second primitive starts at `team_from`).
        push_cuboid(&mut spec, [-0.14, 0.85, -0.20], [0.14, 1.00, 0.20], 0);
        push_cuboid(&mut spec, [-0.16, 1.00, -0.22], [0.16, 1.50, 0.22], 1);
        push_cuboid(&mut spec, [-0.11, 1.50, -0.11], [0.11, 1.74, 0.11], 2);
        push_cuboid(&mut spec, [-0.05, 0.95, 0.20], [0.05, 1.45, 0.30], 3);
        push_cuboid(&mut spec, [-0.05, 0.95, -0.30], [0.05, 1.45, -0.20], 4);
        push_cuboid(&mut spec, [-0.07, 0.00, 0.05], [0.07, 0.95, 0.19], 5);
        push_cuboid(&mut spec, [-0.07, 0.00, -0.19], [0.07, 0.95, -0.05], 6);
        spec.team_from = Some(spec.indices.len());
        push_cuboid(&mut spec, [-0.175, 1.18, -0.235], [0.175, 1.48, 0.235], 1);

        let turn = |joint: usize, degrees: &[f32], times: &[f32]| ChannelSpec {
            joint,
            path: "rotation".into(),
            interpolation: "LINEAR".into(),
            times: times.to_vec(),
            values: degrees
                .iter()
                .flat_map(|d| {
                    let h = d.to_radians() * 0.5;
                    [0.0, 0.0, h.sin(), h.cos()]
                })
                .collect(),
        };
        let lift = |joint: usize, ys: &[f32], times: &[f32]| ChannelSpec {
            joint,
            path: "translation".into(),
            interpolation: "LINEAR".into(),
            times: times.to_vec(),
            values: ys.iter().flat_map(|y| [0.0, *y, 0.0]).collect(),
        };
        let clip = |name: &str, channels: Vec<ChannelSpec>| ClipSpec {
            name: name.into(),
            channels,
        };
        // A step lands the planted foot on the ground: the hips sit where the corner of the leg box, 0.07 m
        // in front of the leg's axis, touches it at 30 degrees.
        let low = 0.95 * 30.0_f32.to_radians().cos() + 0.07 * 30.0_f32.to_radians().sin();
        let quarter = [0.0, 0.25, 0.5, 0.75, 1.0];
        spec.clips = vec![
            clip(
                "idle",
                vec![
                    turn(1, &[0.0, -2.0, 0.0], &[0.0, 1.0, 2.0]),
                    lift(0, &[0.95, 0.945, 0.95], &[0.0, 1.0, 2.0]),
                ],
            ),
            clip(
                "walk",
                vec![
                    turn(5, &[30.0, 0.0, -30.0, 0.0, 30.0], &quarter),
                    turn(6, &[-30.0, 0.0, 30.0, 0.0, -30.0], &quarter),
                    turn(3, &[-20.0, 0.0, 20.0, 0.0, -20.0], &quarter),
                    turn(4, &[20.0, 0.0, -20.0, 0.0, 20.0], &quarter),
                    lift(0, &[low, 0.95, low, 0.95, low], &quarter),
                ],
            ),
            clip(
                "fire",
                vec![
                    turn(3, &[0.0, 80.0, 80.0, 0.0], &[0.0, 0.08, 0.4, 0.5]),
                    turn(4, &[0.0, 80.0, 80.0, 0.0], &[0.0, 0.08, 0.4, 0.5]),
                    turn(1, &[0.0, -6.0, -3.0, 0.0], &[0.0, 0.08, 0.4, 0.5]),
                ],
            ),
            clip(
                "die",
                vec![
                    turn(0, &[0.0, 20.0, 90.0, 90.0], &[0.0, 0.3, 0.9, 1.2]),
                    lift(0, &[0.95, 0.90, 0.20, 0.20], &[0.0, 0.3, 0.9, 1.2]),
                ],
            ),
        ];
        spec
    }
}
