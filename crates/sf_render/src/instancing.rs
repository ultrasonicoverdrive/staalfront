//! Instanced drawing of many small objects (units): interpolation between two
//! sim ticks, bucketing by map tile, frustum culling per tile, one instance
//! list per mesh kind.
//!
//! # Data flow (PLAN.md section 1: sim -> render is one way)
//! * Once per **sim tick** the game hands the [`Instancer`] one [`Motion`] per
//!   entity ([`Instancer::update_tick`]). A `Motion` holds the previous and
//!   current position and facing already converted to `f32` through
//!   `sf_math::render_bridge` (the only fixed-point to float conversion), so
//!   this crate never needs `sf_sim` and the per-frame work is float-only.
//!   The motions are bucketed by map tile (counting sort, O(n)).
//! * Once per **frame** [`Instancer::build`] takes the frustum of the camera
//!   and the interpolation factor `alpha`; tiles whose bounding box is
//!   outside the frustum are skipped, the entities of the visible tiles are
//!   interpolated (`lerp(prev, current, alpha)`, facing along the shortest
//!   arc), put on the ground (display only: the sim stays 2D) and appended
//!   to the instance list of their mesh kind.
//! * The caller uploads the lists with `Renderer::upload_units`: one
//!   instance buffer and one draw call per list.
//!
//! # Levels of detail, icons and picking (WP1.9)
//! [`Instancer::build_frame`] takes a [`FrameView`]: besides the frustum and
//! `alpha` it carries the camera (for the level selection) and the
//! model/icon [`Blend`] of the frame. For every visible unit it
//! * picks the level of its model's chain by projected size, with
//!   hysteresis (the unit's last level is kept in a byte per entity slot),
//!   and appends it to the list of that level's mesh: **one list, one
//!   buffer and one draw call per (mesh kind, level)**, see [`crate::model`];
//! * appends a model instance whose alpha is the model weight of the blend
//!   (1 in play; the dither threshold below 1) unless the weight is 0, drawn
//!   `FrameView::model_scale` times larger, and an [`IconInstance`] carrying
//!   the icon opacity unless that is 0, see [`crate::icons`];
//! * records what it drew (id, the interpolated position it stands at, the
//!   facing, where its instances went) so that [`Instancer::pick`] answers
//!   from exactly the frame on the screen and [`Instancer::highlight`] can
//!   tint the picked unit's instances before they are uploaded.
//!
//! # Tiles
//! The map is divided into square tiles of [`DEFAULT_TILE_SIZE`] m (32 m, the
//! same as a terrain chunk, so one tile's units sit on one chunk). An
//! entity belongs to the tile of its *current* position. The tile's box is
//! not the nominal tile square but the box around the previous and current
//! positions of all its members, grown by the largest shape footprint; since
//! an interpolated position always lies between the two, no member can
//! stick out of its tile's box. Its height range is the terrain relief
//! (`set_height_range`) plus the tallest shape, so units standing on hills
//! are never culled wrongly. Culling therefore never drops a unit that
//! would be (even partly) visible.

use std::f32::consts::TAU;

use glam::{Mat4, Vec3};
use sf_math::render_bridge::vec2_cells_to_metres;
use sf_math::{Facing, Vec2};

use crate::anim::{AnimPose, AnimSource, AnimState, SkinClips};
use crate::frustum::{Aabb, Frustum};
use crate::icons::{
    Blend, Dominant, ICON_HIGHLIGHT, ICON_SELECTED, IconConfig, IconInstance, IconParams,
    snap_icon_center,
};
use crate::model::{
    EyeView, Joint, MAX_LODS, MAX_PARTS, MeshId, ModelSet, PartAngles, RigPart, WreckPose,
    pose_parts,
};
use crate::pick::{
    Pick, PickVia, RectQuery, UnitId, click_margin, click_reach, icon_hit, project_px,
    ray_hits_aabb, ray_obb, rect_hits_icon, rect_hits_model,
};
use crate::scene::{Instance, MeshKind};
use crate::shadow::{ShadowClass, ShadowInstance, ShadowSpec};
use crate::skin::AnimInstance;
use crate::style::Style;

/// Tile edge in metres; equals the terrain chunk size (32 terrain cells of
/// 1 m, which is 8 gameplay cells of 4 m).
pub const DEFAULT_TILE_SIZE: f32 = 32.0;

/// Marks "no level yet" in the per-entity hysteresis state.
const NO_LEVEL: u8 = u8::MAX;

/// Entity slots above this get no hysteresis state (a guard against a huge
/// id allocating gigabytes; real worlds have a few ten thousand slots).
const MAX_LOD_STATE: usize = 1 << 22;

/// One entity's motion over the last sim tick, in render units (metres,
/// facing in 1/256 turns).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// Index into the style's shapes (wraps around).
    pub shape: u16,
    /// Index into the style's palette (wraps around): the owner.
    pub player: u8,
    /// The handle [`Instancer::pick`] returns for this unit. Left at
    /// [`UnitId::NONE`], [`Instancer::update_tick`] numbers the unit by its
    /// place in the list.
    pub id: UnitId,
    prev: [f32; 2],
    pos: [f32; 2],
    prev_facing: u8,
    facing: u8,
    /// The turret's facing in the world (not relative to the hull), previous and
    /// current tick, in 1/256 turns, for a unit whose simulation has a turret
    /// (WP4.5); `None` for the rest, whose turret part (if any) keeps the
    /// instancer's demo aim.
    turret: Option<(u8, u8)>,
    /// The barrel's pitch in radians (positive = muzzle up). Presentation only:
    /// the simulation has no say in it yet, so it is zero unless the caller sets
    /// it; this is the hook for the ballistics of phase 5.
    barrel_pitch: f32,
    /// A structure (or its wreck or ghost): drawn at [`FrameView::structure_scale`]
    /// instead of [`FrameView::model_scale`] (zoom fix round 3).
    structure: bool,
    /// Which class of contact shadow the unit gets (WP11.7a); a vehicle unless the caller says.
    shadow_class: ShadowClass,
    /// A unit that lies dying (WP11.7e-2): drawn and shadowed, but never picked, highlighted or
    /// drawn as an icon.
    inert: bool,
    /// A model that never turns into an icon (WP11.14i, map props): drawn and picked as a model while
    /// models are drawn, left out of the icon band, the icon picking and the icon part of a drag.
    no_icon: bool,
    /// How far the model has tipped and sunk, previous and current tick (WP11.14j): a falling tree or a
    /// house going down. Zero for everything that stands.
    fall: (FallPose, FallPose),
    /// The model's own size, times that of its kind (WP11.14g: no two trees of a wood are as big); 1 for the rest.
    size: f32,
    /// Drawn at its true size at every zoom ([`Motion::with_true_size`]).
    true_size: bool,
    /// The share of its light it shows ([`Motion::with_dim`]).
    dim: f32,
    /// Its window panes stay dark ([`Motion::with_dark_windows`]).
    dark_windows: bool,
    /// Fire has singed it ([`Motion::with_singe`]): the colour it goes to, how far, and the share of leaves left.
    singe: Option<([f32; 3], f32, f32)>,
    /// How the turret and the guns lie, for a wreck ([`Motion::with_wreck`]).
    wreck: Option<WreckPose>,
}

/// How far a model that falls has gone (WP11.14j, map props): tipped over about its foot and sunk into the
/// ground. Presentation only; the default is a model that stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FallPose {
    /// Radians the top has tipped toward the facing (0 = upright, a quarter turn = lying along the facing).
    pub tilt: f32,
    /// Radians it has tipped to its side, toward the way a quarter turn on from the facing (WP11.14l-3: a building may
    /// lean any way).
    pub roll: f32,
    /// Metres the model has sunk below the ground.
    pub sink: f32,
}

impl FallPose {
    /// Whether this is a model that stands.
    pub fn is_upright(&self) -> bool {
        self.tilt == 0.0 && self.roll == 0.0 && self.sink == 0.0
    }
}

/// The most `model[3][3]` of a model with dark windows ([`Motion::with_dark_windows`]): `scene.wgsl` lights no
/// pane under 0.99999, and so near to 1 the picture does not differ otherwise. An engine constant (the two
/// numbers belong to each other), not a look setting.
pub const DARK_WINDOWS_DIM: f32 = 1.0 - 1.0 / 65536.0;

/// The value of `model[3][3]`: the dim, or for a singed model `-(steps + keep)` with the share in 64 steps.
fn singe_code(singe: Option<([f32; 3], f32, f32)>, dim: f32) -> f32 {
    match singe {
        Some((_, share, keep)) => -((share * 64.0).round() + keep.min(0.99)),
        None => dim,
    }
}

impl Motion {
    /// From the fixed-point state of the previous and current tick. The
    /// positions are in simulation **cells**; this is where they become
    /// metres (`sf_math::CELL_METRES` per cell, decision B12). The sim's `y`
    /// is the render `z`.
    pub fn from_fixed(
        shape: u16,
        player: u8,
        prev_pos: Vec2,
        pos: Vec2,
        prev_facing: Facing,
        facing: Facing,
    ) -> Self {
        Self {
            shape,
            player,
            id: UnitId::NONE,
            prev: vec2_cells_to_metres(prev_pos),
            pos: vec2_cells_to_metres(pos),
            prev_facing: prev_facing.raw(),
            facing: facing.raw(),
            turret: None,
            barrel_pitch: 0.0,
            structure: false,
            shadow_class: ShadowClass::default(),
            inert: false,
            no_icon: false,
            fall: (FallPose::default(), FallPose::default()),
            size: 1.0,
            true_size: false,
            dim: 1.0,
            dark_windows: false,
            singe: None,
            wreck: None,
        }
    }

    /// The same motion for a wreck whose turret and guns lie like this (WP11.12n-4). A wreck never aims, recoils or
    /// turns its running gear, whatever its slot was before.
    pub fn with_wreck(mut self, pose: WreckPose) -> Self {
        self.wreck = Some(pose);
        self
    }

    /// The pose of a wreck ([`Motion::with_wreck`]); `None` for what lives.
    pub fn wreck(&self) -> Option<WreckPose> {
        self.wreck
    }

    /// Metres the turret of a wreck has gone from its ring; 0 for everything else.
    fn wreck_reach(&self) -> f32 {
        self.wreck.map_or(0.0, |w| w.shift.length())
    }

    /// The same motion drawn at its true size at every zoom (WP11.19c): a piece of the ground, like the side of a bridge, that has to
    /// meet what lies beside it, where units and structures grow towards the far end.
    pub fn with_true_size(mut self, true_size: bool) -> Self {
        self.true_size = true_size;
        self
    }

    /// The same motion showing this share of its light, 0 to 1 (WP11.19c): a piece of the ground in the
    /// fog of war, a building that comes down (WP11.14l-3). All parts of a model show the same.
    pub fn with_dim(mut self, dim: f32) -> Self {
        self.dim = dim.clamp(0.0, 1.0);
        self
    }

    /// The same motion with dark window panes (WP11.11r): what is only remembered in the fog, or comes down.
    pub fn with_dark_windows(mut self) -> Self {
        self.dark_windows = true;
        self
    }

    /// Whether its window panes stay dark ([`Motion::with_dark_windows`]).
    pub fn dark_windows(&self) -> bool {
        self.dark_windows
    }

    /// The share of light the instance is drawn with: the dim, held just under 1 for dark windows.
    fn shown_dim(&self) -> f32 {
        if self.dark_windows {
            self.dim.min(DARK_WINDOWS_DIM)
        } else {
            self.dim
        }
    }

    /// The same motion singed by fire (WP11.12u): its materials go `share` of the way to `colour` (linear), and of
    /// the leaves (vertices that sway) the share `keep` is drawn. A `share` of 0 is no singe. It replaces the dim.
    pub fn with_singe(mut self, colour: [f32; 3], share: f32, keep: f32) -> Self {
        let share = share.clamp(0.0, 1.0);
        self.singe = (share > 0.0).then_some((colour, share, keep.clamp(0.0, 1.0)));
        self
    }

    /// The colour, share and leaves left of [`Motion::with_singe`].
    pub fn singe(&self) -> Option<([f32; 3], f32, f32)> {
        self.singe
    }

    /// The share of its light the model shows ([`Motion::with_dim`]).
    pub fn dim(&self) -> f32 {
        self.dim
    }

    /// The same motion with the pose of a model that is falling, at the end of the previous and of the current
    /// tick (WP11.14j); the instancer interpolates between them with the position.
    pub fn with_fall(mut self, prev: FallPose, now: FallPose) -> Self {
        self.fall = (prev, now);
        self
    }

    /// The same motion this far off its place, metres, at the end of the previous and of the current tick (WP11.14l-3: a
    /// building that shakes). Presentation only.
    pub fn with_shift(mut self, prev: [f32; 2], now: [f32; 2]) -> Self {
        for k in 0..2 {
            self.prev[k] += prev[k];
            self.pos[k] += now[k];
        }
        self
    }

    /// The same motion with a size of its own, times that of its kind (WP11.14g): the drawn model, the box that is
    /// picked and the choice of the level of detail go along. A number that is no size counts as 1.
    pub fn with_size(mut self, size: f32) -> Self {
        self.size = clean_scale(size);
        self
    }

    /// The model's own size ([`Motion::with_size`]).
    pub fn size(&self) -> f32 {
        self.size
    }

    /// The fall pose at fraction `alpha` of the way from the previous to the current tick.
    pub fn fall_at(&self, alpha: f32) -> FallPose {
        let a = alpha.clamp(0.0, 1.0);
        let (p, c) = self.fall;
        FallPose {
            tilt: p.tilt * (1.0 - a) + c.tilt * a,
            roll: p.roll * (1.0 - a) + c.roll * a,
            sink: p.sink * (1.0 - a) + c.sink * a,
        }
    }

    /// The same motion marked as a model that is never drawn as an icon (WP11.14i: a tree or a wall is
    /// no strategic symbol). It is still picked as a model.
    pub fn with_no_icon(mut self, no_icon: bool) -> Self {
        self.no_icon = no_icon;
        self
    }

    /// Whether this motion never becomes an icon ([`Motion::with_no_icon`]).
    pub fn has_no_icon(&self) -> bool {
        self.no_icon
    }

    /// The same motion marked inert (or not): a model only, which the picking, the hover highlight
    /// and the icon band leave out. The corpse of a unit that died (WP11.7e-2).
    pub fn with_inert(mut self, inert: bool) -> Self {
        self.inert = inert;
        self
    }

    /// Whether this motion is inert ([`Motion::with_inert`]).
    pub fn is_inert(&self) -> bool {
        self.inert
    }

    /// The same motion with the class of its contact shadow (WP11.7a): the factors of
    /// `shadow_look.ron` for infantry, vehicles or vessels. Structures get no shadow whatever this says.
    pub fn with_shadow_class(mut self, class: ShadowClass) -> Self {
        self.shadow_class = class;
        self
    }

    /// The class of the unit's contact shadow ([`Motion::with_shadow_class`]).
    pub fn shadow_class(&self) -> ShadowClass {
        self.shadow_class
    }

    /// The same motion for a unit whose turret turns apart from the hull (WP4.5):
    /// the turret's facing in the world at the end of the previous and of the
    /// current tick. The renderer drives the yaw joint of the model's `turret`
    /// part from it, interpolated between the ticks.
    pub fn with_turret(mut self, prev_facing: Facing, facing: Facing) -> Self {
        self.turret = Some((prev_facing.raw(), facing.raw()));
        self
    }

    /// The same motion marked as a structure (or not): structures are drawn and
    /// picked at the frame's structure scale, units at its model scale.
    pub fn with_structure(mut self, structure: bool) -> Self {
        self.structure = structure;
        self
    }

    /// Whether this motion is drawn as a structure ([`Motion::with_structure`]).
    pub fn is_structure(&self) -> bool {
        self.structure
    }

    /// The same motion with the pitch of the barrel, in radians (the hook for the
    /// barrel's elevation; the simulation does not decide it yet).
    pub fn with_barrel_pitch(mut self, radians: f32) -> Self {
        self.barrel_pitch = radians;
        self
    }

    /// The pitch of the barrel in radians ([`Motion::with_barrel_pitch`]).
    pub fn barrel_pitch(&self) -> f32 {
        self.barrel_pitch
    }

    /// The turret's angle relative to the hull, in radians, at fraction `alpha` of
    /// the way from the previous to the current tick: the turret's facing and the
    /// hull's facing are both interpolated the shortest way, then subtracted.
    /// `None` for a unit without a simulated turret. Positive turns the turret's
    /// front from the hull's front toward `+z`, the sense of the facings.
    pub fn turret_yaw(&self, alpha: f32) -> Option<f32> {
        let (prev, cur) = self.turret?;
        let a = alpha.clamp(0.0, 1.0);
        let turn = Facing::new(prev).signed_diff(Facing::new(cur));
        let turret_steps = f32::from(prev) + f32::from(turn) * a;
        let (_, hull_steps) = self.at(a);
        Some((turret_steps - hull_steps) * (TAU / 256.0))
    }

    /// The same motion with the handle that picking returns for it (the
    /// entity id, packed with [`UnitId::from_parts`]).
    pub fn with_id(mut self, id: UnitId) -> Self {
        self.id = id;
        self
    }

    /// Position `(x, z)` and facing in steps at fraction `alpha` of the way
    /// from the previous to the current tick (clamped to `0..=1`). The
    /// returned facing is unwrapped (it may leave `0..256`): the previous
    /// facing plus the shortest signed turn times `alpha`, so 255 -> 1
    /// passes through 0, not through 128. `alpha = 0` is exactly the
    /// previous state, `alpha = 1` exactly the current one.
    pub fn at(&self, alpha: f32) -> ([f32; 2], f32) {
        let a = alpha.clamp(0.0, 1.0);
        let lerp = |p: f32, c: f32| p * (1.0 - a) + c * a;
        let pos = [
            lerp(self.prev[0], self.pos[0]),
            lerp(self.prev[1], self.pos[1]),
        ];
        let turn = Facing::new(self.prev_facing).signed_diff(Facing::new(self.facing));
        // Facing steps are small integers (0..=255): exact in f32.
        let steps = f32::from(self.prev_facing) + f32::from(turn) * a;
        (pos, steps)
    }

    /// How far the unit moved over the last tick, in metres (zero when its position did not change).
    /// What the animation's walk state reads (WP11.7e-2).
    pub fn moved_metres(&self) -> f32 {
        (self.pos[0] - self.prev[0]).hypot(self.pos[1] - self.prev[1])
    }

    /// What the running gear needs of the last tick (WP11.11o): the metres the unit drove along its
    /// facing (negative = backwards; the facing in the middle of the tick) and the turn it made in
    /// radians (positive = to the right, the sense of the facings: `+x` towards `+z`).
    pub fn gear_step(&self) -> (f32, f32) {
        let turn_steps =
            f32::from(Facing::new(self.prev_facing).signed_diff(Facing::new(self.facing)));
        let mid = (f32::from(self.prev_facing) + 0.5 * turn_steps) * (TAU / 256.0);
        let (s, c) = mid.sin_cos();
        let (dx, dz) = (self.pos[0] - self.prev[0], self.pos[1] - self.prev[1]);
        (dx * c + dz * s, turn_steps * (TAU / 256.0))
    }

    /// The same motion with the unit standing where it ended the tick: no movement and no turn over
    /// it, no turret. Where a unit that was destroyed lies down (WP11.7e-2).
    pub fn standing(&self) -> Motion {
        Motion {
            prev: self.pos,
            prev_facing: self.facing,
            turret: None,
            ..*self
        }
    }

    /// The tile-box corner points: previous and current position.
    fn extent(&self) -> ([f32; 2], [f32; 2]) {
        (self.prev, self.pos)
    }
}

/// Model matrix of a shape standing at `(x, y, z)` facing `steps`
/// (1/256 turns; 0 = along `+x`, increasing turns towards `+z`), scaled by
/// `size` = `(along the facing, height, across)`.
pub fn model_matrix(x: f32, y: f32, z: f32, steps: f32, size: [f32; 3]) -> [[f32; 4]; 4] {
    let (s, c) = (steps * (TAU / 256.0)).sin_cos();
    [
        [c * size[0], 0.0, s * size[0], 0.0],
        [0.0, size[1], 0.0, 0.0],
        [-s * size[2], 0.0, c * size[2], 0.0],
        [x, y, z, 1.0],
    ]
}

/// [`model_matrix`] for a model in the fall pose `pose` (WP11.14j): the same matrix for a model that stands; else the
/// model tipped about its foot toward its facing and sunk, and then scaled (the tip is a rotation, so it comes before
/// the scale).
pub fn posed_matrix(
    x: f32,
    y: f32,
    z: f32,
    steps: f32,
    size: [f32; 3],
    pose: FallPose,
) -> [[f32; 4]; 4] {
    if pose.is_upright() {
        return model_matrix(x, y, z, steps, size);
    }
    let placed = Mat4::from_cols_array_2d(&model_matrix(x, y - pose.sink, z, steps, [1.0; 3]));
    // About the model's own across axis: +y turns toward +x, the facing; the roll turns it toward +z.
    let tipped = Mat4::from_rotation_z(-pose.tilt) * Mat4::from_rotation_x(pose.roll);
    (placed * tipped * Mat4::from_scale(Vec3::from(size))).to_cols_array_2d()
}

/// `size` times the presentation scale `factor`.
fn scaled(size: [f32; 3], factor: f32) -> [f32; 3] {
    [size[0] * factor, size[1] * factor, size[2] * factor]
}

/// Puts the clip and time of one instance of mesh `mesh` into `lists` when the mesh is skinned; true
/// when it did. `pose` is what the game knows of the unit (`None`: its idle clip from time zero).
fn push_anim(
    clips: &[Option<SkinClips>],
    lists: &mut [Vec<AnimInstance>],
    mesh: usize,
    pose: Option<AnimPose>,
    clock: f64,
) -> bool {
    let Some(Some(c)) = clips.get(mesh) else {
        return false;
    };
    let (state, seconds) = match pose {
        Some(p) => p.resolve(clock, c.table.seconds(AnimState::Fire)),
        None => (AnimState::Idle, 0.0),
    };
    let mut drawn = c.table.pose(&c.baked, state, seconds);
    drawn.tone = pose.map_or(0.0, |p| p.tone);
    lists[mesh].push(drawn);
    true
}

/// What one [`Instancer::build`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InstanceStats {
    /// All entities known to the instancer.
    pub total: u32,
    /// Entities that went into the instance lists (inside visible tiles).
    pub visible: u32,
    /// Non-empty tiles.
    pub tiles_total: u32,
    /// Non-empty tiles that passed the frustum test.
    pub tiles_visible: u32,
    /// Visible entities per [`MeshKind::index`].
    pub per_mesh: [u32; MeshKind::ALL.len()],
    /// All entities per [`MeshKind::index`] (visible or not).
    pub total_per_mesh: [u32; MeshKind::ALL.len()],
    /// Visible units drawn as models, per level of detail (index 0 = finest).
    /// Their sum is `models`; the rest of `visible` is drawn as icons only.
    pub per_lod: [u32; MAX_LODS],
    /// Visible units drawn as models (any level).
    pub models: u32,
    /// Visible units drawn as icons.
    pub icons: u32,
    /// Triangles of the model instances submitted.
    pub model_triangles: u64,
    /// Draw calls of the model lists: one per non-empty (mesh kind, level).
    pub model_draw_calls: u32,
    /// Draw calls of the icons: 1 when there are any.
    pub icon_draw_calls: u32,
    /// Model instances submitted (one per part of a unit drawn as a model;
    /// equal to `models` for single-mesh models).
    pub part_instances: u32,
    /// Contact shadows submitted (WP11.7a): one per unit drawn as a model, none for structures. They
    /// are drawn in one call.
    pub shadows: u32,
    /// Instances of skinned meshes submitted (WP11.7e-2): each carries a clip and a time in a second
    /// instance buffer. Zero when no model is skinned.
    pub animated: u32,
}

impl InstanceStats {
    /// Draw calls needed for the visible instances: one per non-empty
    /// instance list (a mesh kind at a level of detail) plus one for the icons.
    ///
    /// **The contact shadows (WP11.7a) are not in it**: they are one more call, made by the renderer
    /// (`DrawStats::shadow_draw_calls`), which `DrawStats::total_draw_calls` counts and this does not.
    /// `shadows` says how many instances that call draws.
    pub fn draw_calls(&self) -> u32 {
        self.model_draw_calls + self.icon_draw_calls
    }
}

/// What one [`Instancer::build_frame`] needs to know about the frame.
#[derive(Clone, Copy, Debug)]
pub struct FrameView<'a> {
    /// The camera's view frustum (tile culling).
    pub frustum: &'a Frustum,
    /// Interpolation factor between the previous and the current tick.
    pub alpha: f32,
    /// The camera for the level selection and the click volumes; `None` =
    /// every model at its finest level.
    pub eye: Option<EyeView>,
    /// How much of the picture is models and how much is icons.
    pub blend: Blend,
    /// UI scale (window DPI factor times `ui.ron` scale): icons, their
    /// zoom thresholds and the minimum click size scale with it.
    pub ui_scale: f32,
    /// The factor the models are drawn larger by (1 = true size): the far-zoom
    /// readability scale of `camera.ron` for the units. Presentation only. The click
    /// volume, ring and bars follow the drawn size; the level selection keeps the true size.
    pub model_scale: f32,
    /// The same for the structures (a motion [`Motion::with_structure`]); the units
    /// use [`FrameView::model_scale`].
    pub structure_scale: f32,
    /// The animation of the units (WP11.7e-2) and the clock it counts on; `None` draws every skinned
    /// unit in its `idle` clip from time zero.
    pub anims: Option<&'a dyn AnimSource>,
    /// The animation clock in seconds ([`FrameView::with_anim_clock`]).
    pub anim_clock: f64,
}

impl<'a> FrameView<'a> {
    /// Models only, all at their finest level: the view of WP1.6.
    pub fn models_only(frustum: &'a Frustum, alpha: f32) -> Self {
        Self {
            frustum,
            alpha,
            eye: None,
            blend: Blend::MODELS,
            ui_scale: 1.0,
            model_scale: 1.0,
            structure_scale: 1.0,
            anims: None,
            anim_clock: 0.0,
        }
    }

    /// The full view: levels of detail by `eye`, models and icons by `blend`.
    pub fn new(
        frustum: &'a Frustum,
        alpha: f32,
        eye: EyeView,
        blend: Blend,
        ui_scale: f32,
    ) -> Self {
        Self {
            frustum,
            alpha,
            eye: Some(eye),
            blend,
            ui_scale,
            model_scale: 1.0,
            structure_scale: 1.0,
            anims: None,
            anim_clock: 0.0,
        }
    }

    /// The same view with the models drawn `scale` times larger (clamped to be
    /// finite and at least a tenth), units and structures alike; see
    /// [`FrameView::with_structure_scale`] for a scale of the structures' own.
    pub fn with_model_scale(mut self, scale: f32) -> Self {
        self.model_scale = clean_scale(scale);
        self.structure_scale = self.model_scale;
        self
    }

    /// The same view with the structures drawn `scale` times larger (clamped as
    /// [`FrameView::with_model_scale`]); call it after that.
    pub fn with_structure_scale(mut self, scale: f32) -> Self {
        self.structure_scale = clean_scale(scale);
        self
    }

    /// The same view with the animation of the units: `source` says what each unit does and `clock` is
    /// the animation clock in seconds that its times are on (the game's interpolation clock, so a
    /// paused game holds its clips). Presentation only.
    pub fn with_anim_clock(mut self, source: &'a dyn AnimSource, clock: f64) -> Self {
        self.anims = Some(source);
        self.anim_clock = clock;
        self
    }

    /// The scale a record is drawn at.
    fn scale_for(&self, structure: bool) -> f32 {
        if structure {
            self.structure_scale
        } else {
            self.model_scale
        }
    }
}

fn clean_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.max(0.1)
    } else {
        1.0
    }
}

/// What a frame was built with, kept for the picking.
#[derive(Clone, Copy, Debug)]
struct FrameState {
    blend: Blend,
    ui_scale: f32,
    /// [`FrameView::model_scale`] of the frame: the models' drawn size, which the
    /// click volume, the ring and the bars follow.
    model_scale: f32,
    /// [`FrameView::structure_scale`] of the frame.
    structure_scale: f32,
}

/// Marks a record without a model or icon instance.
const NO_INSTANCE: u32 = u32::MAX;

/// What one visible unit looked like in the last frame.
#[derive(Clone, Copy, Debug)]
struct Drawn {
    id: UnitId,
    /// Where the model stands: interpolated `x`, terrain height, `z`.
    pos: [f32; 3],
    /// Interpolated facing in 1/256 turns.
    steps: f32,
    shape: u16,
    /// Drawn at the structure scale ([`Motion::with_structure`]).
    structure: bool,
    /// Left out of the picking ([`Motion::with_inert`]).
    inert: bool,
    /// Never an icon ([`Motion::with_no_icon`]).
    no_icon: bool,
    /// The model's own size ([`Motion::with_size`]).
    size: f32,
    /// The mesh list and the index in it of the unit's model instance (its
    /// first part).
    model_mesh: u16,
    model_index: u32,
    /// The instances of the further parts (`extra_parts` of them).
    extra: [(u16, u32); MAX_PARTS - 1],
    extra_parts: u8,
    /// Index in the icon list.
    icon_index: u32,
}

/// The running-gear phases of one unit (WP11.11o): metres driven by its left side, its right side and
/// its aux channel (the scoop roller) at the end of the previous and of the current tick, in the
/// world's metres. The instancer interpolates them with the frame's `alpha` like the position, and
/// writes them into the instances of the unit's meshes that carry gear data
/// ([`ModelSet::mesh_has_gear`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GearPhase {
    /// The unit's slot ([`UnitId::index`]).
    pub slot: u32,
    /// The generation of the unit in that slot ([`UnitId::generation`]): a slot a new unit took
    /// starts over instead of inheriting the drawn phases of the dead one.
    pub generation: u32,
    pub prev: [f32; 3],
    pub cur: [f32; 3],
}

impl GearPhase {
    /// The phases drawn at fraction `alpha` (clamped to `0..=1`) of the way through the current tick:
    /// `base` (the drawn phases at the end of the previous tick, in the model's own metres) plus this
    /// tick's step so far divided by `scale` (the model's drawn size along its facing: a model drawn
    /// twice as large turns its wheels half as fast, or they would slip on the ground). Only the step
    /// is divided, never the phase driven so far: a zoom that changes `scale` does not turn the wheels
    /// of a vehicle that stands still.
    pub fn at(&self, base: [f32; 3], alpha: f32, scale: f32) -> [f32; 3] {
        let a = alpha.clamp(0.0, 1.0);
        let k = if scale > 0.0 { 1.0 / scale } else { 0.0 };
        std::array::from_fn(|i| base[i] + (self.cur[i] - self.prev[i]) * a * k)
    }

    /// The drawn phases at the end of this tick, from `base` at its start, at `scale`.
    fn end(&self, base: [f32; 3], scale: f32) -> [f32; 3] {
        self.at(base, 1.0, scale).map(crate::gear::wrap_phase)
    }
}

/// The drawn state of one unit's gear next to its [`GearPhase`]: the drawn phases at the start of the
/// tick and the scale it was last drawn at (a `Cell`: the frame build reads the instancer shared).
#[derive(Clone, Debug)]
struct GearDrawn {
    base: [f32; 3],
    scale: std::cell::Cell<f32>,
}

/// A unit of the last frame as it was drawn, for the selection feedback
/// (WP3.3): where it stands, how it is turned and the box of its model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnUnit {
    pub id: UnitId,
    /// The point on the ground under the middle of the model's drawn box:
    /// interpolated `x`, terrain height, `z`, in metres.
    pub centre: [f32; 3],
    /// Interpolated facing in 1/256 turns.
    pub steps: f32,
    /// The model's box as drawn (times the frame's model scale): along the
    /// facing, height, across, in metres.
    pub size: [f32; 3],
    /// World position of the unit's icon (the ground point lifted by the
    /// icon settings).
    pub icon_anchor: [f32; 3],
}

/// The records of one visible tile.
#[derive(Clone, Copy, Debug)]
struct VisibleTile {
    tile: u32,
    start: u32,
    end: u32,
}

/// Buckets motions by tile, culls tiles against a frustum and builds the
/// per-mesh instance lists. Buffers are reused between frames.
pub struct Instancer {
    style: Style,
    models: ModelSet,
    lod_hysteresis: f32,
    icon_config: IconConfig,
    tile_size: f32,
    tiles_x: usize,
    tiles_z: usize,
    motions: Vec<Motion>,
    /// Entity indices grouped by tile (`tile_start[t]..tile_start[t + 1]`).
    order: Vec<u32>,
    tile_start: Vec<u32>,
    tile_boxes: Vec<Aabb>,
    footprint: f32,
    tallest: f32,
    /// The largest [`Motion::with_size`] of the tick, at least 1: the tiles and the click volumes allow for it.
    largest_size: f32,
    /// The farthest a turret lies from the ring of its wreck, metres (WP11.12n-4); 0 without such a wreck.
    wreck_reach: f32,
    ground: (f32, f32),
    /// One list per mesh of the model set (a mesh kind at a level of detail).
    lists: Vec<Vec<Instance>>,
    /// Per mesh: whether each instance of `lists` is hazed like the ground (WP11.11t: a structure or an object
    /// without a contact shadow), and how many hazed instances head the list once the build has put them first.
    hazed: Vec<Vec<bool>>,
    hazed_counts: Vec<u32>,
    icons: Vec<IconInstance>,
    /// Last level of each entity slot, for the hysteresis.
    lod_state: Vec<u8>,
    /// Entities per mesh kind, counted when the tick is bucketed.
    total_per_mesh: [u32; MeshKind::ALL.len()],
    stats: InstanceStats,
    frame: Option<FrameState>,
    records: Vec<Drawn>,
    visible_tiles: Vec<VisibleTile>,
    /// Where the turrets aim (`x`, `z`), the WP1.10 demo; `None` = straight ahead.
    aim: Option<[f32; 2]>,
    /// How far the barrels of some units have slid back this frame, by slot (WP11.8b), sorted by slot.
    /// Empty unless the caller sets it ([`Instancer::set_recoils`]).
    recoils: Vec<(u32, f32)>,
    /// How full the bins are, `(slot, 0..=1)` in ascending slot order ([`Instancer::set_loads`]).
    loads: Vec<(u32, f32)>,
    load_look: sf_data::vehicle_look::LoadLook,
    /// The gear phases of the units that have any (WP11.11o), ascending by slot. Empty unless the caller
    /// sets it ([`Instancer::set_gear_phases`]): then every instance has the bottom row (0, 0, 0, 1).
    gear_phases: Vec<GearPhase>,
    /// By index of `gear_phases`: where each unit's drawn phases stand (see [`GearPhase::at`]).
    gear_drawn: Vec<GearDrawn>,
    /// The coarsest level of detail whose meshes get their phases (the rest stands still).
    gear_max_lod: u8,
    /// The slots of `motions` rise strictly from first to last (true for the game's entities followed by
    /// its wrecks), so [`Instancer::anchor_world`] can search them by halving.
    slots_ascending: bool,
    /// The look of the contact shadows (WP11.7a) and the ones of the last build.
    shadow_look: sf_data::shadow_look::ShadowLook,
    shadows: Vec<ShadowInstance>,
    /// Per mesh of the model set: the clips of a skinned mesh (WP11.7e-2), `None` for a rigid one.
    skin_clips: Vec<Option<SkinClips>>,
    /// Per mesh: the clip and time of each instance of `lists`, filled for a skinned mesh only.
    anim_lists: Vec<Vec<AnimInstance>>,
    /// Whether any mesh of the model set is skinned: false in the default game, and then
    /// [`Instancer::build_frame`] skips the clip bookkeeping per instance and part.
    any_skinned: bool,
}

/// The clips of every skinned mesh of `models`, by mesh index.
fn skin_clips_of(models: &ModelSet) -> Vec<Option<SkinClips>> {
    let builtin = crate::model::BUILTIN_MESHES;
    (0..models.mesh_count())
        .map(|i| {
            let mesh = i
                .checked_sub(builtin)
                .and_then(|k| models.extra_meshes().get(k))?;
            if mesh.is_skinned() {
                mesh.animation.clone().map(SkinClips::new)
            } else {
                None
            }
        })
        .collect()
}

/// `(footprint, tallest)` of a style and its models: half the diagonal of
/// the widest footprint (covers any rotation) and the tallest shape; a model
/// with parts counts with its reach (the farthest a vertex can get from the
/// unit's origin with the joints turned).
fn style_extent(style: &Style, models: &ModelSet) -> (f32, f32) {
    let footprint = style
        .shapes()
        .iter()
        .map(|s| 0.5 * s.size[0].hypot(s.size[2]))
        .fold(0.0, f32::max);
    let tallest = style.shapes().iter().map(|s| s.size[1]).fold(0.0, f32::max);
    let reach = models
        .models()
        .iter()
        .filter_map(|m| m.bounds())
        .map(|b| b.reach)
        .fold(0.0, f32::max);
    (footprint.max(reach), tallest.max(reach))
}

/// What a unit's model looks like to the level selection, the picking, the
/// selection marks and the contact shadow: a box in the unit's frame, and the scale of its mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ShapeGeom {
    /// `(along the facing, height from the ground, across)` of the click box.
    size: [f32; 3],
    /// Centre of the box's footprint in the unit's frame (along, across).
    offset: [f32; 2],
    /// Diameter for the level selection.
    diameter: f32,
    /// Scale of the mesh in the model matrix: the shape size for the unit
    /// placeholder meshes, 1 for glTF models (real metres).
    scale: [f32; 3],
}

/// The world position of a point `offset` (along, across) in the frame of a
/// unit at `pos` facing `steps`.
fn offset_point(pos: Vec3, steps: f32, offset: [f32; 2]) -> Vec3 {
    if offset == [0.0, 0.0] {
        return pos;
    }
    let (s, c) = (steps * (TAU / 256.0)).sin_cos();
    pos + Vec3::new(
        offset[0] * c - offset[1] * s,
        0.0,
        offset[0] * s + offset[1] * c,
    )
}

/// The turret and barrel angles of the demo: the turret turns towards
/// `aim`, the barrel rises a little with the distance to it.
pub fn aim_angles(x: f32, z: f32, steps: f32, aim: Option<[f32; 2]>) -> PartAngles {
    let Some([ax, az]) = aim else {
        return PartAngles::default();
    };
    let (dx, dz) = (ax - x, az - z);
    if dx == 0.0 && dz == 0.0 {
        return PartAngles::default();
    }
    let facing = steps * (TAU / 256.0);
    PartAngles {
        yaw: dz.atan2(dx) - facing,
        pitch: (dx.hypot(dz) / 400.0).clamp(0.03, 0.35),
        ..PartAngles::default()
    }
}

impl Instancer {
    /// For a map of `map_size` metres (x, z) with the default 32 m tiles.
    pub fn new(style: Style, map_size: (f32, f32)) -> Self {
        Self::with_tile_size(style, map_size, DEFAULT_TILE_SIZE)
    }

    pub fn with_tile_size(style: Style, map_size: (f32, f32), tile_size: f32) -> Self {
        assert!(tile_size > 0.0, "tile size must be positive");
        let tiles_x = (map_size.0 / tile_size).ceil().max(1.0) as usize;
        let tiles_z = (map_size.1 / tile_size).ceil().max(1.0) as usize;
        let models = ModelSet::from_style(&style);
        let (footprint, tallest) = style_extent(&style, &models);
        let skin_clips = skin_clips_of(&models);
        Self {
            lod_hysteresis: style.lod_settings().hysteresis,
            icon_config: *style.icons(),
            lists: vec![Vec::new(); models.mesh_count()],
            hazed: vec![Vec::new(); models.mesh_count()],
            hazed_counts: vec![0; models.mesh_count()],
            any_skinned: skin_clips.iter().any(Option::is_some),
            skin_clips,
            anim_lists: vec![Vec::new(); models.mesh_count()],
            models,
            style,
            tile_size,
            tiles_x,
            tiles_z,
            motions: Vec::new(),
            order: Vec::new(),
            tile_start: vec![0; tiles_x * tiles_z + 1],
            tile_boxes: vec![Aabb::new(Vec3::ZERO, Vec3::ZERO); tiles_x * tiles_z],
            footprint,
            tallest,
            largest_size: 1.0,
            wreck_reach: 0.0,
            ground: (0.0, 0.0),
            icons: Vec::new(),
            lod_state: Vec::new(),
            total_per_mesh: [0; MeshKind::ALL.len()],
            stats: InstanceStats::default(),
            frame: None,
            records: Vec::new(),
            visible_tiles: Vec::new(),
            aim: None,
            recoils: Vec::new(),
            loads: Vec::new(),
            load_look: sf_data::vehicle_look::VehicleLook::embedded().load,
            gear_phases: Vec::new(),
            gear_drawn: Vec::new(),
            gear_max_lod: (MAX_LODS - 1) as u8,
            slots_ascending: true,
            shadow_look: sf_data::shadow_look::ShadowLook::embedded(),
            shadows: Vec::new(),
        }
    }

    /// Swap the look of the contact shadows (WP11.7a), e.g. to switch them off or to try a table of
    /// one's own; the next build uses it. The shipped one is `assets/config/shadow_look.ron`.
    pub fn set_shadow_look(&mut self, look: sf_data::shadow_look::ShadowLook) {
        self.shadow_look = look;
    }

    /// The look of the contact shadows in use.
    pub fn shadow_look(&self) -> &sf_data::shadow_look::ShadowLook {
        &self.shadow_look
    }

    /// The contact shadows of the last build: one per unit drawn as a model, one draw call.
    pub fn shadow_instances(&self) -> &[ShadowInstance] {
        &self.shadows
    }

    /// The WP1.10 demo of the part hierarchy: every turret turns towards
    /// the point `(x, z)` and its barrel rises a little; `None` = turrets
    /// straight ahead. Takes effect in the next build.
    pub fn set_aim(&mut self, aim: Option<[f32; 2]>) {
        self.aim = aim;
    }

    /// The barrel recoil of the units that have one this frame (WP11.8b): `(slot, metres the barrel
    /// has slid back along its own `-X`)`. Replaces the last list; the draw and
    /// [`Instancer::anchor_world`] both use it, so a muzzle anchor follows the sliding barrel. Takes
    /// effect in the next build. A unit not in the list has none, and so has every unit while the list
    /// is empty (the default). The list must be in ascending slot order (the lookup is a binary
    /// search); a debug build checks it.
    pub fn set_recoils(&mut self, recoils: impl IntoIterator<Item = (u32, f32)>) {
        self.recoils.clear();
        self.recoils.extend(recoils);
        debug_assert!(
            self.recoils.windows(2).all(|w| w[0].0 < w[1].0),
            "recoils must be in ascending slot order"
        );
    }

    /// How full the bin of every harvester is this frame: `(slot, share of the capacity)`. Replaces the last list;
    /// the part `load` of the model sinks with it (`LoadLook` of `vehicle_look.ron`) and is not drawn at 0. A unit
    /// not in the list is drawn with the full bin of its model. Takes effect in the next build. In ascending slot
    /// order, like [`Instancer::set_recoils`].
    pub fn set_loads(&mut self, loads: impl IntoIterator<Item = (u32, f32)>) {
        self.loads.clear();
        self.loads.extend(loads);
        debug_assert!(
            self.loads.windows(2).all(|w| w[0].0 < w[1].0),
            "loads must be in ascending slot order"
        );
    }

    /// How full the bin of the unit in `slot` is, as last set; `None` when it is not in the list.
    pub fn load_share(&self, slot: u32) -> Option<f32> {
        let i = self.loads.binary_search_by_key(&slot, |l| l.0).ok()?;
        Some(self.loads[i].1)
    }

    /// Where the load of the unit in `slot` is drawn: `None` = its bin is empty, nothing to draw.
    fn load_of(&self, slot: u32) -> Option<sf_data::vehicle_look::LoadPose> {
        match self.load_share(slot) {
            Some(fill) => self.load_look.pose(fill),
            None => Some(sf_data::vehicle_look::LoadPose::default()),
        }
    }

    /// Whether any mesh of the model of `shape` (at any level) carries running gear (WP11.11o): the game
    /// keeps phases for these shapes only.
    pub fn shape_has_gear(&self, shape: u16) -> bool {
        self.models
            .model(shape)
            .meshes()
            .any(|mesh| self.models.mesh_has_gear(mesh))
    }

    /// How wide (across its facing) the model of `shape` is, metres, as the picture scales it:
    /// the bounds of the model, or the shape's own size for a placeholder. The track gauge of the
    /// running gear is a share of it.
    pub fn model_width(&self, shape: u16) -> f32 {
        self.geom(shape).size[2]
    }

    /// Whether the model of the unit in `slot` has an anchor whose name starts with `prefix`: a count
    /// over the model's few anchors and no pose work, so a caller can ask before
    /// [`Instancer::anchor_world`]. `false` when there is no such unit this tick.
    pub fn has_anchor(&self, slot: u32, prefix: &str) -> bool {
        self.motion_at_slot(slot)
            .is_some_and(|m| self.models.model(m.shape).anchor_count(prefix) > 0)
    }

    /// The running-gear phases of the units that have any this frame (WP11.11o), in ascending slot
    /// order. A unit not listed has phase 0 everywhere (its gear stands as authored). Replaces the
    /// previous list; give an empty one to stop all gear.
    ///
    /// Called once per tick: the drawn phases of a unit move on by the step of the tick that ended, at the
    /// scale it was last drawn at; a unit seen for the first time (or a new unit in a reused slot) starts at its phases at scale 1.
    pub fn set_gear_phases(&mut self, phases: impl IntoIterator<Item = GearPhase>) {
        let (old, old_drawn) = (
            std::mem::take(&mut self.gear_phases),
            std::mem::take(&mut self.gear_drawn),
        );
        self.gear_phases.extend(phases);
        debug_assert!(
            self.gear_phases.windows(2).all(|w| w[0].slot < w[1].slot),
            "gear phases must be in ascending slot order"
        );
        self.gear_drawn.extend(self.gear_phases.iter().map(|g| {
            match old.binary_search_by_key(&g.slot, |o| o.slot) {
                Ok(i) if old[i].generation == g.generation => {
                    let scale = old_drawn[i].scale.get();
                    GearDrawn {
                        base: old[i].end(old_drawn[i].base, scale),
                        scale: std::cell::Cell::new(scale),
                    }
                }
                _ => GearDrawn {
                    base: g.prev,
                    scale: std::cell::Cell::new(1.0),
                },
            }
        }));
    }

    /// The coarsest level of detail (0 = finest) whose gear moves; a unit drawn coarser stands still.
    /// Default: every level.
    pub fn set_gear_max_lod(&mut self, level: u8) {
        self.gear_max_lod = level;
    }

    /// The phases of the unit in `slot` at `alpha`, in model metres; zero if it has none.
    fn gear_of(&self, slot: u32, alpha: f32, scale: f32) -> [f32; 3] {
        match self.gear_phases.binary_search_by_key(&slot, |g| g.slot) {
            Ok(i) => {
                let drawn = &self.gear_drawn[i];
                drawn.scale.set(scale);
                self.gear_phases[i].at(drawn.base, alpha, scale)
            }
            Err(_) => [0.0; 3],
        }
    }

    /// `model` with the unit's gear phases in the `w` of its first three columns, when `mesh` carries
    /// gear data and the level is not too coarse ([`Instancer::set_gear_max_lod`]).
    fn with_gear(
        &self,
        mut model: [[f32; 4]; 4],
        mesh: MeshId,
        level: u8,
        slot: u32,
        alpha: f32,
        scale: f32,
    ) -> [[f32; 4]; 4] {
        if !self.gear_phases.is_empty()
            && level <= self.gear_max_lod
            && self.models.mesh_has_gear(mesh)
        {
            let p = self.gear_of(slot, alpha, scale);
            model[0][3] = p[0];
            model[1][3] = p[1];
            model[2][3] = p[2];
        }
        model
    }

    /// The recoil of the unit in `slot` ([`Instancer::set_recoils`]), metres; 0 if it has none.
    fn recoil_of(&self, slot: u32) -> f32 {
        match self.recoils.binary_search_by_key(&slot, |r| r.0) {
            Ok(i) => self.recoils[i].1,
            Err(_) => 0.0,
        }
    }

    /// The turret yaw, barrel pitch and barrel recoil a unit is drawn with at `alpha`: the simulated
    /// turret's if it has one, else the demo aim. The one place both the draw and
    /// [`Instancer::anchor_world`] get them from.
    fn joint_angles(&self, m: &Motion, at: [f32; 2], steps: f32, alpha: f32) -> PartAngles {
        if m.wreck.is_some() {
            return PartAngles {
                wreck: m.wreck,
                ..PartAngles::default()
            };
        }
        let angles = match m.turret_yaw(alpha) {
            Some(yaw) => PartAngles {
                yaw,
                pitch: m.barrel_pitch,
                ..PartAngles::default()
            },
            // No simulated turret: the demo aim, but a pitch the caller set (WP11.8b) wins over its
            // guess, so a gun that does not turn (a gunboat's) is raised like one that does.
            None => {
                let demo = aim_angles(at[0], at[1], steps, self.aim);
                PartAngles {
                    pitch: if m.barrel_pitch != 0.0 {
                        m.barrel_pitch
                    } else {
                        demo.pitch
                    },
                    ..demo
                }
            }
        };
        if self.recoils.is_empty() {
            angles
        } else {
            PartAngles {
                recoil: self.recoil_of(m.id.index()),
                ..angles
            }
        }
    }

    /// Lay the turret of a wreck that lies beside its hull on the ground under itself (WP11.12n-4): `unit` is the
    /// matrix of the hull. Nothing happens to any other pose.
    fn on_the_ground(
        angles: &mut PartAngles,
        unit: &[[f32; 4]; 4],
        parts: &[RigPart],
        ground: impl Fn(f32, f32) -> f32,
    ) {
        let Some(pose) = angles.wreck.as_mut().filter(|w| w.grounded) else {
            return;
        };
        let (Some(at), high) = (pose.turret_at(parts), unit[1][1]) else {
            return;
        };
        let world = Mat4::from_cols_array_2d(unit).transform_point3(at);
        let step = ground(world.x, world.z) - ground(unit[3][0], unit[3][2]);
        if high > 0.0 && step.is_finite() {
            pose.shift.y += step / high;
        }
    }

    /// The unit that was given slot `slot` (the index half of its [`UnitId`]) in the last
    /// [`Instancer::update_tick`], whether it is on screen or not. Wrecks are drawn as units with slots
    /// above every entity's, so a slot names one or the other and never both.
    fn motion_at_slot(&self, slot: u32) -> Option<&Motion> {
        if self.slots_ascending {
            let at = self
                .motions
                .binary_search_by_key(&slot, |m| m.id.index())
                .ok()?;
            Some(&self.motions[at])
        } else {
            self.motions.iter().find(|m| m.id.index() == slot)
        }
    }

    /// Where an anchor of a unit's model is in the world (WP5.6b): the `n`-th anchor, in the order of the
    /// model file, whose name starts with `prefix` (`"muzzle"`, `"fx_smoke"`); `n` wraps around, so a
    /// burst that counts its shots alternates between `muzzle_l` and `muzzle_r`. The unit is posed
    /// exactly as [`Instancer::build_frame`] draws it at `alpha`: the same interpolated position and
    /// hull facing, the same turret yaw and barrel pitch, the same part matrices (`pose_parts`), on
    /// the terrain height `ground` gives. The finest level's anchors are used (they are the same
    /// points at every level). `slot` is the index of the unit's [`UnitId`]. `None` when there is no
    /// such unit this tick or its model has no such anchor; the caller then falls back to a rule of
    /// its own.
    pub fn anchor_world(
        &self,
        slot: u32,
        prefix: &str,
        n: usize,
        alpha: f32,
        ground: impl Fn(f32, f32) -> f32,
    ) -> Option<[f32; 3]> {
        self.anchor_pose_world(slot, prefix, n, alpha, ground)
            .map(|(p, _)| p)
    }

    /// [`Instancer::anchor_world`] with the way the part of the anchor points as it is drawn, a unit vector: for a muzzle
    /// the barrel, with the turret's turn, the barrel's pitch and the hull's facing (WP11.11q1c).
    pub fn anchor_pose_world(
        &self,
        slot: u32,
        prefix: &str,
        n: usize,
        alpha: f32,
        ground: impl Fn(f32, f32) -> f32,
    ) -> Option<([f32; 3], [f32; 3])> {
        let m = self.motion_at_slot(slot)?;
        let chain = self.models.model(m.shape);
        let anchors = chain.anchors(0);
        if anchors.is_empty() {
            return None;
        }
        let ([x, z], steps) = m.at(alpha);
        // At the scale the last frame drew it at, so a muzzle flash or tracer starts at the drawn
        // barrel end (zoom fix round 4).
        let k = self.frame.map_or(1.0, |f| {
            if m.structure {
                f.structure_scale
            } else {
                f.model_scale
            }
        });
        let unit = model_matrix(
            x,
            ground(x, z),
            z,
            steps,
            scaled(self.geom(m.shape).scale, k * m.size),
        );
        let mut angles = self.joint_angles(m, [x, z], steps, alpha);
        Self::on_the_ground(&mut angles, &unit, chain.parts(0), &ground);
        crate::model::anchor_pose(
            Mat4::from_cols_array_2d(&unit),
            chain.parts(0),
            anchors,
            angles,
            prefix,
            n,
        )
        .map(|(p, axis)| (p.to_array(), axis.to_array()))
    }

    /// The model's box as drawn in the last frame: [`Instancer::geom`]'s size and
    /// footprint offset times the frame's model scale (1 before any frame). The model
    /// is scaled about the unit's origin, so the offset grows with it.
    fn drawn_box(&self, shape: u16, structure: bool, own_size: f32) -> ([f32; 3], [f32; 2]) {
        let geom = self.geom(shape);
        let k = self.frame.map_or(1.0, |f| {
            if structure {
                f.structure_scale
            } else {
                f.model_scale
            }
        }) * own_size;
        (
            scaled(geom.size, k),
            [geom.offset[0] * k, geom.offset[1] * k],
        )
    }

    /// The look of shape `shape` to the level selection, the picking, the selection marks and the contact shadow: the
    /// model's real box (finest level) in its rest pose if it has one, else the style's shape size. A skinned model
    /// is a man in his stance here, not the box of all his clips (WP11.13c). The culling does not go by it: its
    /// margins come from [`ModelBounds::reach`](crate::model::ModelBounds::reach) (`style_extent`).
    fn geom(&self, shape: u16) -> ShapeGeom {
        let s = self.style.shape(shape);
        match self.models.model(shape).bounds() {
            Some(b) => ShapeGeom {
                size: [
                    b.rest_max.x - b.rest_min.x,
                    b.rest_max.y.max(0.01),
                    b.rest_max.z - b.rest_min.z,
                ],
                offset: [
                    0.5 * (b.rest_min.x + b.rest_max.x),
                    0.5 * (b.rest_min.z + b.rest_max.z),
                ],
                diameter: b.rest_diameter(),
                scale: [1.0; 3],
            },
            None => ShapeGeom {
                size: s.size,
                offset: [0.0, 0.0],
                diameter: s.bounding_diameter(),
                scale: s.size,
            },
        }
    }

    /// Swap the look (palette, shapes, level-of-detail chains, icon
    /// settings), e.g. after `units.ron` was edited. The entities are
    /// re-bucketed because the culling margins depend on the shape sizes; the
    /// next [`Instancer::build_frame`] uses the new look. The model set
    /// changes, so [`Renderer::upload_units`](crate::Renderer::upload_units)
    /// registers its meshes again.
    pub fn set_style(&mut self, style: Style) {
        self.lod_hysteresis = style.lod_settings().hysteresis;
        self.icon_config = *style.icons();
        self.style = style;
        self.set_models(ModelSet::from_style(&self.style));
    }

    /// Swap the look and the models together (a style whose shapes go with
    /// glTF models, see [`Instancer::set_models`]).
    pub fn set_style_and_models(&mut self, style: Style, models: ModelSet) {
        self.lod_hysteresis = style.lod_settings().hysteresis;
        self.icon_config = *style.icons();
        self.style = style;
        self.set_models(models);
    }

    /// Use another set of models (meshes and chains per shape), for example
    /// with glTF meshes (WP1.10). The set must have a chain for every shape
    /// of the style that is in use (indices wrap around).
    pub fn set_models(&mut self, models: ModelSet) {
        self.lists = vec![Vec::new(); models.mesh_count()];
        self.hazed = vec![Vec::new(); models.mesh_count()];
        self.hazed_counts = vec![0; models.mesh_count()];
        self.anim_lists = vec![Vec::new(); models.mesh_count()];
        self.skin_clips = skin_clips_of(&models);
        self.any_skinned = self.skin_clips.iter().any(Option::is_some);
        self.icons.clear();
        self.lod_state.fill(NO_LEVEL);
        self.records.clear();
        self.visible_tiles.clear();
        self.frame = None;
        self.models = models;
        // The culling margins depend on the model extents.
        (self.footprint, self.tallest) = style_extent(&self.style, &self.models);
        self.rebucket();
    }

    pub fn style(&self) -> &Style {
        &self.style
    }

    /// Put another set of player colours over the first colours of the style (WP11.5a). The colour of
    /// a unit is read from the style each frame, so this changes the next
    /// [`Instancer::build_frame`] and nothing is re-bucketed. Refused as [`Style::with_palette`] is.
    pub fn set_palette(
        &mut self,
        colours: &[(String, [u8; 3])],
    ) -> Result<(), crate::style::StyleError> {
        self.style = self.style.with_palette(colours)?;
        Ok(())
    }

    /// The models: their chains, and the meshes the renderer needs.
    pub fn models(&self) -> &ModelSet {
        &self.models
    }

    /// The icon settings of the style.
    pub fn icon_config(&self) -> &IconConfig {
        &self.icon_config
    }

    pub fn tile_size(&self) -> f32 {
        self.tile_size
    }

    /// Lowest and highest terrain height (metres): the tile boxes get this
    /// vertical range so relief cannot hide a unit. Entities already known
    /// are re-bucketed, so the order of this call and
    /// [`Instancer::update_tick`] does not matter (found by the relief
    /// culling test: the boxes used to keep the old range until the next
    /// tick).
    pub fn set_height_range(&mut self, min: f32, max: f32) {
        self.ground = (min.min(max), max.max(min));
        if !self.motions.is_empty() {
            self.rebucket();
        }
    }

    pub fn len(&self) -> usize {
        self.motions.len()
    }

    /// The most instances each mesh of the model set can ever get from the
    /// entities now known (index = [`MeshId`]): per entity, the most times its
    /// model uses the mesh in one level (a model whose two parts share a mesh
    /// counts it twice), summed over the entities. A frame never exceeds it, so
    /// a renderer can allocate that much once, at load, instead of growing
    /// the buffers on the frame a crowd first comes into view.
    pub fn mesh_capacity(&self) -> Vec<u32> {
        let chains = self.models.models();
        let mut per_shape = vec![0_u32; chains.len()];
        for m in &self.motions {
            per_shape[usize::from(m.shape) % chains.len()] += 1;
        }
        let mut bound = vec![0_u32; self.models.mesh_count()];
        for (chain, &count) in chains.iter().zip(&per_shape) {
            for (mesh, uses) in chain.peak_mesh_uses() {
                bound[mesh.index()] += count * uses;
            }
        }
        bound
    }

    pub fn is_empty(&self) -> bool {
        self.motions.is_empty()
    }

    /// Replace the entities (call once per sim tick) and bucket them. A
    /// motion without an id is numbered by its place in the list.
    pub fn update_tick(&mut self, motions: impl IntoIterator<Item = Motion>) {
        self.motions.clear();
        self.motions.extend(motions);
        self.largest_size = self.motions.iter().map(|m| m.size).fold(1.0, f32::max);
        let far = self.motions.iter().map(Motion::wreck_reach);
        self.wreck_reach = far.fold(0.0, f32::max);
        let mut highest = 0;
        for (i, m) in self.motions.iter_mut().enumerate() {
            if m.id == UnitId::NONE {
                m.id = UnitId::from_parts(i as u32, 0);
            }
            highest = highest.max(m.id.index() as usize);
        }
        // One byte of hysteresis state per entity slot, kept between ticks
        // (slots are stable in the simulation, so are the levels).
        self.slots_ascending = self
            .motions
            .windows(2)
            .all(|w| w[0].id.index() < w[1].id.index());
        let wanted = (highest + 1).min(MAX_LOD_STATE);
        if self.lod_state.len() < wanted && !self.motions.is_empty() {
            self.lod_state.resize(wanted, NO_LEVEL);
        }
        self.rebucket();
    }

    fn tile_of(&self, p: [f32; 2]) -> usize {
        let tx = ((p[0] / self.tile_size).max(0.0) as usize).min(self.tiles_x - 1);
        let tz = ((p[1] / self.tile_size).max(0.0) as usize).min(self.tiles_z - 1);
        tz * self.tiles_x + tx
    }

    fn rebucket(&mut self) {
        let tiles = self.tiles_x * self.tiles_z;
        self.tile_start.clear();
        self.tile_start.resize(tiles + 1, 0);
        self.total_per_mesh = [0; MeshKind::ALL.len()];
        for m in &self.motions {
            let t = self.tile_of(m.pos);
            self.tile_start[t + 1] += 1;
            self.total_per_mesh[self.style.shape(m.shape).mesh.index()] += 1;
        }
        for t in 0..tiles {
            self.tile_start[t + 1] += self.tile_start[t];
        }
        // Fill with a moving cursor per tile.
        let mut cursor: Vec<u32> = self.tile_start[..tiles].to_vec();
        self.order.clear();
        self.order.resize(self.motions.len(), 0);
        let (lo_y, hi_y) = (self.ground.0, self.ground.1 + self.tallest);
        let mut lo = vec![[f32::MAX; 2]; tiles];
        let mut hi = vec![[f32::MIN; 2]; tiles];
        for (i, m) in self.motions.iter().enumerate() {
            let t = self.tile_of(m.pos);
            self.order[cursor[t] as usize] = i as u32;
            cursor[t] += 1;
            let (a, b) = m.extent();
            // The turret of a wreck may lie beside it (WP11.12n-4); 0 for everything else.
            let r = m.wreck_reach();
            for p in [a, b] {
                lo[t] = [lo[t][0].min(p[0] - r), lo[t][1].min(p[1] - r)];
                hi[t] = [hi[t][0].max(p[0] + r), hi[t][1].max(p[1] + r)];
            }
        }
        for t in 0..tiles {
            if self.tile_start[t] == self.tile_start[t + 1] {
                continue;
            }
            let r = self.footprint;
            self.tile_boxes[t] = Aabb::new(
                Vec3::new(lo[t][0] - r, lo_y, lo[t][1] - r),
                Vec3::new(hi[t][0] + r, hi_y, hi[t][1] + r),
            );
        }
    }

    /// Cull tiles against `frustum` and rebuild the instance lists for the
    /// interpolation factor `alpha`, models only and all at their finest
    /// level (the WP1.6 picture). `ground(x, z)` is the terrain height the
    /// unit stands on (display only). Returns the counters. See
    /// [`Instancer::build_frame`] for levels of detail and icons.
    pub fn build(
        &mut self,
        frustum: &Frustum,
        alpha: f32,
        ground: impl Fn(f32, f32) -> f32,
    ) -> InstanceStats {
        self.build_frame(&FrameView::models_only(frustum, alpha), ground)
    }

    /// Cull tiles, select the level of detail of every visible model, and
    /// rebuild the model lists and the icon list for `view`. `ground(x, z)`
    /// is the terrain height the unit stands on (display only). Returns the
    /// counters.
    pub fn build_frame(
        &mut self,
        view: &FrameView<'_>,
        ground: impl Fn(f32, f32) -> f32,
    ) -> InstanceStats {
        self.build_lists(view, &ground, &|x, z, _| ground(x, z))
    }

    /// [`Instancer::build_frame`] on a [`Ground`], which also knows how a contact shadow lies at the edge of a bridge
    /// ([`Ground::height_beside`]).
    ///
    /// [`Ground`]: crate::ground::Ground
    /// [`Ground::height_beside`]: crate::ground::Ground::height_beside
    pub fn build_frame_on(
        &mut self,
        view: &FrameView<'_>,
        ground: &dyn crate::ground::Ground,
    ) -> InstanceStats {
        self.build_lists(
            view,
            &|x, z| ground.height(f64::from(x), f64::from(z)) as f32,
            &|x, z, [a, b]| {
                ground.height_beside(f64::from(x), f64::from(z), (f64::from(a), f64::from(b)))
                    as f32
            },
        )
    }

    /// `beside(x, z, from)`: the height at `(x, z)` for a shadow with its middle at `from`.
    fn build_lists(
        &mut self,
        view: &FrameView<'_>,
        ground: &impl Fn(f32, f32) -> f32,
        beside: &impl Fn(f32, f32, [f32; 2]) -> f32,
    ) -> InstanceStats {
        for list in &mut self.lists {
            list.clear();
        }
        for list in &mut self.hazed {
            list.clear();
        }
        if self.any_skinned {
            for list in &mut self.anim_lists {
                list.clear();
            }
        }
        self.icons.clear();
        self.shadows.clear();
        self.records.clear();
        self.visible_tiles.clear();
        let blend = view.blend;
        let (models_on, icons_on) = (blend.models_drawn(), blend.icons_drawn());
        let weight = blend.model();
        let lift = self.icon_config.lift;
        let mut stats = InstanceStats {
            total: self.motions.len() as u32,
            total_per_mesh: self.total_per_mesh,
            ..InstanceStats::default()
        };
        // A unit drawn larger than its true size can reach out of its tile: grow the tile box by
        // the most a model can grow, as the picking's tile pre-test does.
        let grown = (view.model_scale.max(view.structure_scale) * self.largest_size - 1.0).max(0.0)
            * (self.footprint.max(self.tallest) + self.wreck_reach);
        let grow = Vec3::splat(grown);
        for t in 0..self.tiles_x * self.tiles_z {
            let (start, end) = (self.tile_start[t] as usize, self.tile_start[t + 1] as usize);
            if start == end {
                continue;
            }
            stats.tiles_total += 1;
            let tile = &self.tile_boxes[t];
            if !view
                .frustum
                .intersects(&Aabb::new(tile.min - grow, tile.max + grow))
            {
                continue;
            }
            stats.tiles_visible += 1;
            let first = self.records.len() as u32;
            for &i in &self.order[start..end] {
                let m = &self.motions[i as usize];
                let ([x, z], steps) = m.at(view.alpha);
                let y = ground(x, z);
                let shape = self.style.shape(m.shape);
                let geom = self.geom(m.shape);
                let [r, g, b] = self.style.linear(m.player);
                let anim_pose = view.anims.and_then(|s| s.pose(m.id));
                let mut drawn = Drawn {
                    id: m.id,
                    pos: [x, y, z],
                    steps,
                    shape: m.shape,
                    structure: m.structure,
                    inert: m.inert,
                    no_icon: m.no_icon,
                    size: m.size,
                    model_mesh: 0,
                    model_index: NO_INSTANCE,
                    extra: [(0, NO_INSTANCE); MAX_PARTS - 1],
                    extra_parts: 0,
                    icon_index: NO_INSTANCE,
                };
                if models_on {
                    let chain = self.models.model(m.shape);
                    let level = match view.eye {
                        Some(eye) if chain.len() > 1 => {
                            let middle = offset_point(
                                Vec3::new(x, y + 0.5 * geom.size[1], z),
                                steps,
                                geom.offset,
                            );
                            let px = eye
                                .projected_px(geom.diameter * m.size, (middle - eye.eye).length());
                            let slot = m.id.index() as usize;
                            let previous =
                                self.lod_state.get(slot).copied().filter(|&l| l != NO_LEVEL);
                            let level = chain.select(px, previous, self.lod_hysteresis);
                            if let Some(state) = self.lod_state.get_mut(slot) {
                                *state = level;
                            }
                            level
                        }
                        _ => 0,
                    };
                    // The alpha is the model weight (1 in play, below 1 only for the
                    // debug display): the fragment shader keeps that share of the pixels.
                    // A singed model sends its colour where the player's goes (a tree has no team vertices), and the
                    // shares where the dim goes, below zero (`singe_code`, read by `scene.wgsl`).
                    let color = match m.singe {
                        Some(([r, g, b], _, _)) => [r, g, b, weight],
                        None => [r, g, b, weight],
                    };
                    // Hazed like the ground (WP11.11t): a structure, or an object without a contact shadow
                    // and so without a clear island of the haze (an ore field).
                    let hazed = m.structure || m.shadow_class == ShadowClass::None;
                    let grown = match m.true_size {
                        true => 1.0,
                        false => view.scale_for(m.structure),
                    };
                    let drawn_size = scaled(geom.scale, grown * m.size);
                    let unit = posed_matrix(x, y, z, steps, drawn_size, m.fall_at(view.alpha));
                    let slot = m.id.index();
                    let parts = chain.parts(level);
                    if parts.is_empty() {
                        let mesh = chain.level(level).mesh;
                        let mut model = unit;
                        if m.wreck.is_none() {
                            model =
                                self.with_gear(unit, mesh, level, slot, view.alpha, drawn_size[0]);
                        }
                        model[3][3] = singe_code(m.singe, model[3][3] * m.shown_dim());
                        let list = &mut self.lists[mesh.index()];
                        drawn.model_mesh = mesh.0;
                        drawn.model_index = list.len() as u32;
                        list.push(Instance { model, color });
                        self.hazed[mesh.index()].push(hazed);
                        stats.part_instances += 1;
                        if self.any_skinned {
                            stats.animated += u32::from(push_anim(
                                &self.skin_clips,
                                &mut self.anim_lists,
                                mesh.index(),
                                anim_pose,
                                view.anim_clock,
                            ));
                        }
                    } else {
                        // Hull, turret, barrel: one instance in each part's list.
                        let mut world = [Mat4::IDENTITY; MAX_PARTS];
                        // A turret the simulation turns is drawn at its angle; any other
                        // turret part follows the demo aim (if there is one).
                        let mut angles = self.joint_angles(m, [x, z], steps, view.alpha);
                        Self::on_the_ground(&mut angles, &unit, parts, ground);
                        // Only a model with a load part looks its load up.
                        let load = if parts.iter().any(|p| p.joint == Joint::Load) {
                            self.load_of(slot)
                        } else {
                            Some(sf_data::vehicle_look::LoadPose::default())
                        };
                        angles.load = load.unwrap_or_default();
                        pose_parts(Mat4::from_cols_array_2d(&unit), parts, angles, &mut world);
                        for (i, part) in parts.iter().enumerate().take(MAX_PARTS) {
                            // A part kept only as the frame of its children
                            // has nothing to draw.
                            if i > 0 && self.models.mesh_triangles(part.mesh) == 0 {
                                continue;
                            }
                            // An empty bin has no load to draw.
                            if part.joint == Joint::Load && load.is_none() {
                                continue;
                            }
                            let mut model = world[i].to_cols_array_2d();
                            if m.wreck.is_none() {
                                model = self.with_gear(
                                    model,
                                    part.mesh,
                                    level,
                                    slot,
                                    view.alpha,
                                    drawn_size[0],
                                );
                            }
                            model[3][3] = singe_code(m.singe, model[3][3] * m.shown_dim());
                            let list = &mut self.lists[part.mesh.index()];
                            let at = (part.mesh.0, list.len() as u32);
                            list.push(Instance { model, color });
                            self.hazed[part.mesh.index()].push(hazed);
                            if self.any_skinned {
                                stats.animated += u32::from(push_anim(
                                    &self.skin_clips,
                                    &mut self.anim_lists,
                                    part.mesh.index(),
                                    anim_pose,
                                    view.anim_clock,
                                ));
                            }
                            if i == 0 {
                                (drawn.model_mesh, drawn.model_index) = at;
                            } else {
                                drawn.extra[usize::from(drawn.extra_parts)] = at;
                                drawn.extra_parts += 1;
                            }
                            stats.part_instances += 1;
                        }
                    }
                    stats.per_lod[usize::from(level).min(MAX_LODS - 1)] += 1;
                    stats.models += 1;
                    // The contact shadow (WP11.7a): under every unit drawn as a model, none under a
                    // structure. The ellipse is the model's drawn box (bounds times the model scale),
                    // centred on the box's middle, on the ground there, its corners on the terrain under them.
                    if !m.structure && self.shadow_look.enabled && m.shadow_class.casts() {
                        let k = view.scale_for(false) * m.size;
                        let footprint = [geom.size[0] * k, geom.size[2] * k];
                        let mid = offset_point(
                            Vec3::new(x, y, z),
                            steps,
                            [geom.offset[0] * k, geom.offset[1] * k],
                        );
                        let gy = ground(mid.x, mid.z);
                        // The terrain under the four corners of the ellipse's bounding rectangle, in the
                        // shader's corner order: the decal is laid on it, slope and bumps alike.
                        let [along, across] = crate::shadow::half_extents(
                            &self.shadow_look,
                            m.shadow_class,
                            footprint,
                        );
                        let (sn, cs) = (steps * (TAU / 256.0)).sin_cos();
                        let corner = |a: f32, c: f32| {
                            let (la, lc) = (a * along, c * across);
                            let at = (mid.x + cs * la - sn * lc, mid.z + sn * la + cs * lc);
                            beside(at.0, at.1, [mid.x, mid.z])
                        };
                        let corners = crate::shadow::CORNERS.map(|[a, c]| corner(a, c));
                        if let Some(s) = crate::shadow::make(
                            &self.shadow_look,
                            &ShadowSpec {
                                class: m.shadow_class,
                                centre: [mid.x, gy, mid.z],
                                steps,
                                footprint,
                                corners,
                                weight,
                            },
                        ) {
                            self.shadows.push(s);
                            stats.shadows += 1;
                        }
                    }
                }
                if icons_on && !m.inert && !m.no_icon {
                    drawn.icon_index = self.icons.len() as u32;
                    self.icons.push(IconInstance::new(
                        [x, y + lift, z],
                        shape.icon,
                        [r, g, b],
                        blend,
                    ));
                    stats.icons += 1;
                }
                self.records.push(drawn);
                stats.per_mesh[shape.mesh.index()] += 1;
                stats.visible += 1;
            }
            self.visible_tiles.push(VisibleTile {
                tile: t as u32,
                start: first,
                end: self.records.len() as u32,
            });
        }
        self.put_hazed_first();
        for (mesh, list) in self.lists.iter().enumerate() {
            if !list.is_empty() {
                stats.model_draw_calls += 1;
                stats.model_triangles +=
                    list.len() as u64 * u64::from(self.models.mesh_triangles(MeshId(mesh as u16)));
            }
        }
        stats.icon_draw_calls = u32::from(!self.icons.is_empty());
        self.frame = Some(FrameState {
            blend,
            ui_scale: view.ui_scale,
            model_scale: view.model_scale,
            structure_scale: view.structure_scale,
        });
        self.stats = stats;
        stats
    }

    /// Puts the hazed instances of every mesh list first (WP11.11t), keeping the order within each group, and
    /// moves their clips and the drawn records' indices with them; counts them in `hazed_counts`. A list
    /// of one kind only is left as it is.
    fn put_hazed_first(&mut self) {
        for mesh in 0..self.lists.len() {
            let flags = &self.hazed[mesh];
            let n = flags.iter().filter(|&&h| h).count();
            self.hazed_counts[mesh] = n as u32;
            if n == 0 || n == flags.len() {
                continue;
            }
            let mut new_of = Vec::with_capacity(flags.len());
            let (mut head, mut tail) = (0u32, n as u32);
            for &h in flags {
                let at = if h { &mut head } else { &mut tail };
                new_of.push(*at);
                *at += 1;
            }
            let list = &self.lists[mesh];
            let mut sorted = vec![list[0]; list.len()];
            for (i, inst) in list.iter().enumerate() {
                sorted[new_of[i] as usize] = *inst;
            }
            self.lists[mesh] = sorted;
            let anims = &self.anim_lists[mesh];
            if anims.len() == new_of.len() {
                let mut sorted = anims.clone();
                for (i, a) in anims.iter().enumerate() {
                    sorted[new_of[i] as usize] = *a;
                }
                self.anim_lists[mesh] = sorted;
            }
            let mesh_id = mesh as u16;
            for r in &mut self.records {
                if r.model_mesh == mesh_id && r.model_index != NO_INSTANCE {
                    r.model_index = new_of[r.model_index as usize];
                }
                for (m, i) in r.extra.iter_mut().take(usize::from(r.extra_parts)) {
                    if *m == mesh_id && *i != NO_INSTANCE {
                        *i = new_of[*i as usize];
                    }
                }
            }
            let flags = &mut self.hazed[mesh];
            flags.clear();
            flags.extend((0..new_of.len()).map(|i| i < n));
        }
    }

    /// How many instances at the head of [`Instancer::mesh_instances`] for `mesh` are hazed like the ground
    /// (WP11.11t): the structures and the objects without a contact shadow, put first by the build. The
    /// renderer draws them with the haze mask's static value, the rest as units.
    pub fn mesh_hazed(&self, mesh: MeshId) -> u32 {
        self.hazed_counts.get(mesh.index()).copied().unwrap_or(0)
    }

    /// The instances of the last build for one mesh kind at its finest
    /// level, if the style's chains start with the built-in meshes (the
    /// default). Use [`Instancer::mesh_instances`] for any mesh.
    pub fn instances(&self, mesh: MeshKind) -> &[Instance] {
        &self.lists[mesh.index()]
    }

    /// The instances of the last build that use `mesh` (a mesh kind at one
    /// level of detail): one draw call.
    pub fn mesh_instances(&self, mesh: MeshId) -> &[Instance] {
        self.lists.get(mesh.index()).map_or(&[], Vec::as_slice)
    }

    /// The clip and time of each instance of [`Instancer::mesh_instances`] for `mesh` (WP11.7e-2):
    /// as many entries as instances for a skinned mesh, none for a rigid one.
    pub fn mesh_anims(&self, mesh: MeshId) -> &[AnimInstance] {
        self.anim_lists.get(mesh.index()).map_or(&[], Vec::as_slice)
    }

    /// Whether any mesh of the model set is skinned (WP11.7e-2): false for a rigid set, and then no
    /// clip list is touched per frame.
    pub fn any_skinned(&self) -> bool {
        self.any_skinned
    }

    /// The clips of the skinned model drawn for `shape` (the first skinned mesh of its finest level),
    /// or `None` for a rigid model: what the game asks to know which states the model has.
    pub fn skin_clips_of_shape(&self, shape: u16) -> Option<&SkinClips> {
        let chain = self.models.model(shape);
        chain
            .meshes()
            .find_map(|m| self.skin_clips.get(m.index()).and_then(Option::as_ref))
    }

    /// The icons of the last build: one draw call.
    pub fn icon_instances(&self) -> &[IconInstance] {
        &self.icons
    }

    /// The icon sizes of the last build in physical pixels (the settings
    /// times the frame's UI scale).
    pub fn icon_params(&self) -> IconParams {
        self.icon_config
            .params(self.frame.map_or(1.0, |f| f.ui_scale))
    }

    /// The model/icon blend of the last build.
    pub fn blend(&self) -> Blend {
        self.frame.map_or(Blend::MODELS, |f| f.blend)
    }

    /// The counters of the last build.
    pub fn stats(&self) -> InstanceStats {
        self.stats
    }

    /// The unit under the cursor in the frame of the last
    /// [`Instancer::build_frame`], or `None`. Which representation is
    /// tested depends on the blend: the model's bounding box while models
    /// are at least half of the picture, the icon's screen quad beyond. See
    /// [`crate::pick`] for the rules and the tie-breaks.
    pub fn pick(&self, query: &crate::pick::PickQuery) -> Option<Pick> {
        let frame = self.frame?;
        let eye = EyeView::from_view_proj(query.view_proj, query.viewport[1]);
        let ray = query.ray()?;
        let best = match frame.blend.dominant() {
            Dominant::Model => self.pick_model(query, &ray, &eye, frame.ui_scale),
            Dominant::Icon => self.pick_icon(query, &ray, &eye, frame.ui_scale),
        };
        best.map(|c| Pick {
            id: c.id,
            via: c.via,
            distance: c.distance,
            cursor_distance: c.cursor_distance,
            record: c.record,
        })
    }

    fn pick_model(
        &self,
        query: &crate::pick::PickQuery,
        ray: &crate::pick::PickRay,
        eye: &EyeView,
        ui_scale: f32,
    ) -> Option<Candidate> {
        let click_px = self.icon_config.click_min_px * ui_scale;
        // The models' drawn scale grows their boxes beyond the tile's.
        let grown = (self
            .frame
            .map_or(1.0, |f| f.model_scale.max(f.structure_scale))
            * self.largest_size
            - 1.0)
            .max(0.0)
            * self.footprint.max(self.tallest);
        let mut best: Option<Candidate> = None;
        for vt in &self.visible_tiles {
            let tile = &self.tile_boxes[vt.tile as usize];
            // The tile box, grown by the most any of its units' click volumes can grow.
            let (centre, half) = ((tile.min + tile.max) * 0.5, (tile.max - tile.min) * 0.5);
            let far = (centre - eye.eye).length() + half.length();
            let reach = Vec3::splat(click_reach(far, eye, click_px) + grown);
            if !ray_hits_aabb(ray, tile.min - reach, tile.max + reach) {
                continue;
            }
            for (r, rec) in
                (vt.start..vt.end).zip(&self.records[vt.start as usize..vt.end as usize])
            {
                if rec.inert {
                    continue;
                }
                // The box as drawn (scaled with the model); its footprint centre
                // (a model's real bounds need not be centred on the unit's origin).
                let (size, offset) = self.drawn_box(rec.shape, rec.structure, rec.size);
                let pos = offset_point(Vec3::from(rec.pos), rec.steps, offset);
                let middle = pos + Vec3::new(0.0, 0.5 * size[1], 0.0);
                let distance = (middle - eye.eye).length();
                // The smaller side of the footprint is what has to be wide
                // enough to hit, whatever way the unit faces.
                let footprint = size[0].min(size[2]);
                let margin = click_margin(footprint, distance, eye.focal_px, click_px);
                let Some(t) = ray_obb(ray, pos, rec.steps, size, margin) else {
                    continue;
                };
                // Entered behind the terrain the ray meets first: hidden by the ground.
                if query
                    .terrain_t
                    .is_some_and(|ground_t| t > ground_t + margin + 0.05)
                {
                    continue;
                }
                let candidate = Candidate {
                    id: rec.id,
                    via: PickVia::Model,
                    distance: t,
                    cursor_distance: 0.0,
                    // Models rank by depth only.
                    rank: 0.0,
                    record: r,
                };
                if best.is_none_or(|b| candidate.beats(&b)) {
                    best = Some(candidate);
                }
            }
        }
        let mut best = best?;
        // For the readout: how far the box centre is from the cursor on the screen.
        let rec = &self.records[best.record as usize];
        let (size, offset) = self.drawn_box(rec.shape, rec.structure, rec.size);
        let middle = offset_point(Vec3::from(rec.pos), rec.steps, offset)
            + Vec3::new(0.0, 0.5 * size[1], 0.0);
        best.cursor_distance = project_px(&query.view_proj, middle, query.viewport)
            .map_or(0.0, |(p, _)| {
                (p[0] - query.cursor[0]).hypot(p[1] - query.cursor[1])
            });
        Some(best)
    }

    fn pick_icon(
        &self,
        query: &crate::pick::PickQuery,
        ray: &crate::pick::PickRay,
        eye: &EyeView,
        ui_scale: f32,
    ) -> Option<Candidate> {
        let size = self.icon_config.icon_px(ui_scale);
        let lift = self.icon_config.lift;
        let mut best: Option<Candidate> = None;
        for vt in &self.visible_tiles {
            let tile = &self.tile_boxes[vt.tile as usize];
            // Everything whose icon quad can reach the cursor is within a
            // few pixels' worth of metres of the cursor ray.
            let (centre, half) = ((tile.min + tile.max) * 0.5, (tile.max - tile.min) * 0.5);
            let far = (centre - eye.eye).length() + half.length();
            let reach = Vec3::splat((0.75 * size + 1.0) * far / eye.focal_px.max(1.0) + lift);
            if !ray_hits_aabb(ray, tile.min - reach, tile.max + reach) {
                continue;
            }
            for (r, rec) in
                (vt.start..vt.end).zip(&self.records[vt.start as usize..vt.end as usize])
            {
                if rec.inert || rec.no_icon {
                    continue;
                }
                let anchor = Vec3::new(rec.pos[0], rec.pos[1] + lift, rec.pos[2]);
                let Some((px, _)) = project_px(&query.view_proj, anchor, query.viewport) else {
                    continue;
                };
                // The quad the shader draws: centre snapped to the pixel grid.
                let centre = [snap_icon_center(px[0], size), snap_icon_center(px[1], size)];
                let Some(cursor_distance) = icon_hit(query.cursor, centre, size) else {
                    continue;
                };
                let candidate = Candidate {
                    id: rec.id,
                    via: PickVia::Icon,
                    distance: (anchor - eye.eye).length(),
                    cursor_distance,
                    rank: cursor_distance,
                    record: r,
                };
                if best.is_none_or(|b| candidate.beats(&b)) {
                    best = Some(candidate);
                }
            }
        }
        best
    }

    /// The units of the last frame whose picture shares a point with the
    /// rectangle (the drag selection of WP3.3), appended to `out` in
    /// ascending [`UnitId`] order. Which picture counts is decided as in
    /// [`Instancer::pick`]: the model's box on the screen while models are at
    /// least half of the picture, the icon's quad beyond. A box counts at
    /// least `icons.click_min_px` wide and tall. Units outside the visible
    /// tiles are not in the frame and are not found.
    ///
    /// `out` is cleared first and reused by the caller, so a drag does not
    /// allocate once it has grown.
    pub fn pick_rect(&self, query: &RectQuery, out: &mut Vec<UnitId>) {
        out.clear();
        let Some(frame) = self.frame else {
            return;
        };
        let click_px = self.icon_config.click_min_px * frame.ui_scale;
        let size = self.icon_config.icon_px(frame.ui_scale);
        let lift = self.icon_config.lift;
        let models = frame.blend.dominant() == Dominant::Model;
        for rec in self.records.iter().filter(|r| !r.inert) {
            let hit = if models {
                let (size, offset) = self.drawn_box(rec.shape, rec.structure, rec.size);
                let pos = offset_point(Vec3::from(rec.pos), rec.steps, offset);
                rect_hits_model(
                    &query.rect,
                    &query.view_proj,
                    query.viewport,
                    pos,
                    rec.steps,
                    size,
                    click_px,
                )
            } else if rec.no_icon {
                false
            } else {
                let anchor = Vec3::new(rec.pos[0], rec.pos[1] + lift, rec.pos[2]);
                project_px(&query.view_proj, anchor, query.viewport).is_some_and(|(px, _)| {
                    let centre = [snap_icon_center(px[0], size), snap_icon_center(px[1], size)];
                    rect_hits_icon(&query.rect, centre, size)
                })
            };
            if hit {
                out.push(rec.id);
            }
        }
        out.sort_unstable();
    }

    /// Mark the selected units of the last frame and report where they are
    /// drawn: for every unit of the frame with `is_selected(id)`, its icon
    /// gets [`ICON_SELECTED`] (before the icons are uploaded) and `visit`
    /// receives its [`DrawnUnit`]. One pass over the frame's units, no
    /// allocation.
    pub fn mark_selected(
        &mut self,
        is_selected: impl Fn(UnitId) -> bool,
        mut visit: impl FnMut(DrawnUnit),
    ) {
        let lift = self.icon_config.lift;
        for i in 0..self.records.len() {
            let rec = self.records[i];
            if !is_selected(rec.id) {
                continue;
            }
            if rec.icon_index != NO_INSTANCE
                && let Some(icon) = self.icons.get_mut(rec.icon_index as usize)
            {
                icon.flags |= ICON_SELECTED;
            }
            visit(self.drawn_unit(&rec, lift));
        }
    }

    /// Where a record of the last frame is drawn: its box at the frame's scale for it
    /// ([`Instancer::drawn_box`]). The one place [`Instancer::mark_selected`] and
    /// [`Instancer::visit_drawn`] take it from.
    fn drawn_unit(&self, rec: &Drawn, lift: f32) -> DrawnUnit {
        let (size, offset) = self.drawn_box(rec.shape, rec.structure, rec.size);
        DrawnUnit {
            id: rec.id,
            centre: offset_point(Vec3::from(rec.pos), rec.steps, offset).to_array(),
            steps: rec.steps,
            size,
            icon_anchor: [rec.pos[0], rec.pos[1] + lift, rec.pos[2]],
        }
    }

    /// Report where the units of the last frame with `is_wanted(id)` are drawn, without marking
    /// anything (WP7.2: the cargo bars of the harvesters). One pass over the frame's units, no
    /// allocation.
    pub fn visit_drawn(
        &self,
        is_wanted: impl Fn(UnitId) -> bool,
        mut visit: impl FnMut(DrawnUnit),
    ) {
        let lift = self.icon_config.lift;
        for rec in &self.records {
            if !is_wanted(rec.id) {
                continue;
            }
            visit(self.drawn_unit(rec, lift));
        }
    }

    /// Mark the picked unit in the instance lists of the last build (before
    /// they are uploaded): every part of its model is flagged ([`HIGHLIGHT_FLAG`]), its icon gets
    /// the highlight flag (a white outline). Does nothing if the pick is
    /// from another frame.
    pub fn highlight(&mut self, pick: &Pick) {
        let Some(rec) = self.records.get(pick.record as usize).copied() else {
            return;
        };
        if rec.id != pick.id {
            return;
        }
        let parts = std::iter::once((rec.model_mesh, rec.model_index))
            .chain(rec.extra[..usize::from(rec.extra_parts)].iter().copied());
        for (mesh, index) in parts {
            if index == NO_INSTANCE {
                continue;
            }
            if let Some(instance) = self
                .lists
                .get_mut(usize::from(mesh))
                .and_then(|l| l.get_mut(index as usize))
            {
                // Not the colour: that is the team colour, and tints only the team paint.
                if instance.color[3] < HIGHLIGHT_FLAG {
                    instance.color[3] += HIGHLIGHT_FLAG;
                }
            }
        }
        if rec.icon_index != NO_INSTANCE
            && let Some(icon) = self.icons.get_mut(rec.icon_index as usize)
        {
            icon.flags |= ICON_HIGHLIGHT;
        }
    }
}

/// Added to the weight (`color[3]`, 0..=1) of a highlighted model's instances; `scene.wgsl` has the same
/// number and the brightening. An engine constant: the two belong to each other.
pub const HIGHLIGHT_FLAG: f32 = 2.0;

/// A unit that is under the cursor, with what decides between two of them.
#[derive(Clone, Copy, Debug)]
struct Candidate {
    id: UnitId,
    via: PickVia,
    distance: f32,
    cursor_distance: f32,
    /// Icons: the cursor distance, the nearest centre wins.
    rank: f32,
    record: u32,
}

impl Candidate {
    /// Nearest icon centre to the cursor first, then the nearer to the
    /// camera, then the lower id; for models the nearer hit along the ray,
    /// then the lower id. Differences below a hundredth of a pixel or a
    /// tenth of a millimetre count as equal.
    fn beats(&self, other: &Candidate) -> bool {
        if (self.rank - other.rank).abs() > 0.01 {
            return self.rank < other.rank;
        }
        if (self.distance - other.distance).abs() > 1e-4 {
            return self.distance < other.distance;
        }
        self.id < other.id
    }
}

/// Levels of detail, icons, picking and the highlight (WP1.9).
#[cfg(test)]
mod frame_tests;

/// glTF models in the instancer (WP1.10).
#[cfg(test)]
mod glb_tests;

/// The running-gear phases in the instances (WP11.11o).
#[cfg(test)]
mod gear_tests;

/// The pose of a wreck in the instances and the tiles (WP11.12n-4).
#[cfg(test)]
mod wreck_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{Camera, CameraConfig, DVec2};
    use crate::ground::{Ground, TerrainGround};
    use sf_math::Fx;

    /// A position given in metres, as the cells the sim would hold.
    fn v2(x: i32, y: i32) -> Vec2 {
        Vec2::new(
            Fx::from_ratio(i64::from(x), 4),
            Fx::from_ratio(i64::from(y), 4),
        )
    }

    fn motion(prev: Vec2, pos: Vec2, pf: u8, f: u8) -> Motion {
        Motion::from_fixed(0, 0, prev, pos, Facing::new(pf), Facing::new(f))
    }

    #[test]
    fn alpha_zero_is_previous_and_one_is_current() {
        let m = motion(v2(10, 20), v2(11, 22), 10, 30);
        assert_eq!(m.at(0.0), ([10.0, 20.0], 10.0));
        assert_eq!(m.at(1.0), ([11.0, 22.0], 30.0));
        let (p, f) = m.at(0.5);
        assert_eq!(p, [10.5, 21.0]);
        assert_eq!(f, 20.0);
        // Out-of-range alpha is clamped.
        assert_eq!(m.at(-3.0), m.at(0.0));
        assert_eq!(m.at(7.0), m.at(1.0));
    }

    #[test]
    fn fixed_point_fractions_convert_exactly() {
        // Half a cell is two metres (B12: a cell is 4 m).
        let half = Fx::from_raw(Fx::ONE.raw() / 2);
        let m = motion(Vec2::new(half, half), Vec2::new(half, half), 0, 0);
        assert_eq!(m.at(0.3).0, [2.0, 2.0]);
    }

    #[test]
    fn facing_wraps_the_short_way() {
        // 255 -> 1 is a turn of +2 through 0.
        let m = motion(v2(0, 0), v2(0, 0), 255, 1);
        let (_, mid) = m.at(0.5);
        assert_eq!(mid.rem_euclid(256.0), 0.0);
        let (_, end) = m.at(1.0);
        assert_eq!(end.rem_euclid(256.0), 1.0);
        // And the other way: 1 -> 255 passes through 0 as well.
        let m = motion(v2(0, 0), v2(0, 0), 1, 255);
        assert_eq!(m.at(0.5).1.rem_euclid(256.0), 0.0);
        // Never takes the long way: 10 -> 200 turns backwards (-66 steps).
        let m = motion(v2(0, 0), v2(0, 0), 10, 200);
        assert!((m.at(0.5).1 - (10.0 - 33.0)).abs() < 1e-4);
    }

    #[test]
    fn model_matrix_points_along_the_facing() {
        let col = |m: [[f32; 4]; 4], i: usize| Vec3::new(m[i][0], m[i][1], m[i][2]);
        // Facing 0 = +x, 64 (a quarter turn) = +z.
        let m0 = model_matrix(1.0, 2.0, 3.0, 0.0, [2.0, 1.0, 1.0]);
        assert!((col(m0, 0) - Vec3::new(2.0, 0.0, 0.0)).length() < 1e-6);
        assert_eq!(m0[3], [1.0, 2.0, 3.0, 1.0]);
        let m64 = model_matrix(0.0, 0.0, 0.0, 64.0, [2.0, 1.0, 1.0]);
        assert!((col(m64, 0) - Vec3::new(0.0, 0.0, 2.0)).length() < 1e-5);
        // A proper rotation: the across axis turns with it.
        assert!((col(m64, 2) - Vec3::new(-1.0, 0.0, 0.0)).length() < 1e-5);
    }

    /// A model that falls (WP11.14j): upright it is the plain matrix; tipped a quarter turn its up axis lies along the
    /// facing, its foot stays put, a sink moves it down, and the size scales along the tipped axes.
    #[test]
    fn a_posed_matrix_tips_about_the_foot_toward_the_facing_and_sinks() {
        let col = |m: [[f32; 4]; 4], i: usize| Vec3::new(m[i][0], m[i][1], m[i][2]);
        let size = [1.0, 6.0, 1.0];
        assert_eq!(
            posed_matrix(1.0, 2.0, 3.0, 64.0, size, FallPose::default()),
            model_matrix(1.0, 2.0, 3.0, 64.0, size)
        );
        // Facing 64 = +z. A quarter turn: the 6 m tall model's up axis points along +z, 6 m long.
        let quarter = FallPose {
            tilt: std::f32::consts::FRAC_PI_2,
            roll: 0.0,
            sink: 0.0,
        };
        let m = posed_matrix(1.0, 2.0, 3.0, 64.0, size, quarter);
        assert!(
            (col(m, 1) - Vec3::new(0.0, 0.0, 6.0)).length() < 1e-4,
            "{m:?}"
        );
        assert_eq!(m[3], [1.0, 2.0, 3.0, 1.0], "the foot stays where it was");
        // A roll tips it to its side, a quarter turn on from the facing: facing +x, toward +z.
        let side = FallPose {
            roll: std::f32::consts::FRAC_PI_2,
            ..FallPose::default()
        };
        let m = posed_matrix(1.0, 2.0, 3.0, 0.0, size, side);
        assert!((col(m, 1) - Vec3::new(0.0, 0.0, 6.0)).length() < 1e-4);
        let sunk = posed_matrix(
            1.0,
            2.0,
            3.0,
            0.0,
            size,
            FallPose {
                tilt: 0.0,
                roll: 0.0,
                sink: 1.5,
            },
        );
        assert_eq!(sunk[3], [1.0, 0.5, 3.0, 1.0]);
        // The pose is interpolated with the position.
        let moving =
            Motion::from_fixed(0, 0, Vec2::ZERO, Vec2::ZERO, Facing::new(0), Facing::new(0))
                .with_fall(
                    FallPose::default(),
                    FallPose {
                        tilt: 1.0,
                        roll: 0.0,
                        sink: 2.0,
                    },
                );
        assert_eq!(
            moving.fall_at(0.5),
            FallPose {
                tilt: 0.5,
                roll: 0.0,
                sink: 1.0
            }
        );
    }

    /// A deterministic spread of `n` entities on a `side` x `side` m map.
    fn crowd(n: usize, side: f32) -> Vec<Motion> {
        let per_row = (n as f32).sqrt().ceil() as usize;
        let step = side / per_row as f32;
        (0..n)
            .map(|i| {
                let (cx, cz) = ((i % per_row) as f32 * step, (i / per_row) as f32 * step);
                let (dx, dz) = (((i * 7) % 5) as f32 * 0.1, ((i * 3) % 5) as f32 * 0.1);
                let to_fx = |v: f32| sf_math::render_bridge::metres_to_cells(v);
                Motion::from_fixed(
                    (i % 3) as u16,
                    ((i / 3) % 4) as u8,
                    Vec2::new(to_fx(cx), to_fx(cz)),
                    Vec2::new(to_fx(cx + dx), to_fx(cz + dz)),
                    Facing::new((i % 256) as u8),
                    Facing::new(((i + 5) % 256) as u8),
                )
            })
            .collect()
    }

    fn camera(zoom: f64, focus: (f64, f64), side: f64) -> Camera {
        let cfg = CameraConfig {
            map_size: DVec2::new(side, side),
            ..CameraConfig::default()
        };
        let mut c = Camera::new(cfg, 1280, 720);
        c.set_zoom(zoom);
        c.set_focus(DVec2::new(focus.0, focus.1));
        c
    }

    fn instancer(n: usize, side: f32) -> Instancer {
        let mut inst = Instancer::new(Style::embedded(), (side, side));
        inst.set_height_range(0.0, 6.0);
        inst.update_tick(crowd(n, side));
        inst
    }

    #[test]
    fn zooming_in_culls_most_instances() {
        let mut inst = instancer(10_000, 256.0);
        let far = camera(1.0, (128.0, 128.0), 256.0);
        let near = camera(0.2, (128.0, 128.0), 256.0);
        let all = inst.build(&Frustum::from_view_proj(far.view_proj()), 0.5, |_, _| 0.0);
        assert_eq!(all.total, 10_000);
        assert_eq!(all.visible, 10_000, "whole map in view");
        assert_eq!(all.tiles_visible, all.tiles_total);
        let close = inst.build(&Frustum::from_view_proj(near.view_proj()), 0.5, |_, _| 0.0);
        assert!(close.visible > 0);
        assert!(
            close.visible * 4 < all.visible,
            "zoomed in {} vs {}",
            close.visible,
            all.visible
        );
        assert!(close.tiles_visible < close.tiles_total);
        assert_eq!(close.per_mesh.iter().sum::<u32>(), close.visible);
        // Lists match the counters.
        let listed: usize = MeshKind::ALL.iter().map(|&k| inst.instances(k).len()).sum();
        assert_eq!(listed as u32, close.visible);
    }

    #[test]
    fn culling_never_drops_an_instance_that_is_in_view() {
        let side = 256.0;
        let mut inst = instancer(4_000, side);
        let motions = crowd(4_000, side);
        for (zoom, focus) in [
            (0.2, (60.0, 90.0)),
            (0.35, (200.0, 30.0)),
            (0.1, (10.0, 10.0)),
        ] {
            let cam = camera(zoom, focus, f64::from(side));
            let frustum = Frustum::from_view_proj(cam.view_proj());
            let alpha = 0.37;
            let stats = inst.build(&frustum, alpha, |_, _| 0.0);
            let in_view = motions
                .iter()
                .filter(|m| {
                    let ([x, z], _) = m.at(alpha);
                    frustum.contains_point(Vec3::new(x, 0.5, z))
                })
                .count() as u32;
            assert!(in_view > 0, "test view shows nothing");
            assert!(stats.visible >= in_view, "{} < {in_view}", stats.visible);
        }
    }

    /// A 256 m map with hills up to about 20 m and slopes of the order of 0.5.
    fn hilly_ground() -> std::sync::Arc<TerrainGround> {
        let n = 257;
        let heights = (0..n * n)
            .map(|i| {
                let (x, z) = ((i % n) as f32, (i / n) as f32);
                let h = 10.0
                    + 6.0 * (x * 0.045).sin() * (z * 0.037).cos()
                    + 4.0 * (x * 0.021 + z * 0.033).sin();
                (h / 20.0 * 65535.0) as u16
            })
            .collect();
        let map = sf_data::map::Map::from_parts(
            256,
            256,
            20.0,
            vec!["a".into()],
            heights,
            vec![0; 256 * 256],
        )
        .expect("valid hills");
        std::sync::Arc::new(TerrainGround::new(&map))
    }

    /// Bit pattern of an instance's ground position, to find it again.
    fn key(x: f32, z: f32) -> (u32, u32) {
        (x.to_bits(), z.to_bits())
    }

    /// `(units whose centre, half a metre above the hill they stand on, is
    /// inside the frustum, how many of them are missing from the built
    /// lists)`.
    fn dropped_in_view(
        inst: &mut Instancer,
        ground: &TerrainGround,
        motions: &[Motion],
        frustum: &Frustum,
        alpha: f32,
    ) -> (usize, usize) {
        let height = |x: f32, z: f32| ground.height(f64::from(x), f64::from(z)) as f32;
        inst.build(frustum, alpha, height);
        let built: std::collections::BTreeSet<(u32, u32)> = MeshKind::ALL
            .iter()
            .flat_map(|&k| inst.instances(k))
            .map(|i| key(i.model[3][0], i.model[3][2]))
            .collect();
        let (mut in_view, mut dropped) = (0, 0);
        for m in motions {
            let ([x, z], _) = m.at(alpha);
            if frustum.contains_point(Vec3::new(x, height(x, z) + 0.5, z)) {
                in_view += 1;
                dropped += usize::from(!built.contains(&key(x, z)));
            }
        }
        (in_view, dropped)
    }

    /// The same brute-force check as above, on hills: seen through a camera
    /// that follows the relief, a unit on a 20 m hill is in view from places
    /// where the flat ground below it is not, so the tile boxes must reach up
    /// to the terrain's highest point. A wrong height range (flat) drops
    /// visible units, which shows that the test can fail.
    #[test]
    fn culling_never_drops_an_instance_that_is_in_view_on_relief() {
        let side = 256.0;
        let ground = hilly_ground();
        let motions = crowd(4_000, side);
        let views = [
            (0.2, (60.0, 90.0)),
            (0.35, (200.0, 30.0)),
            (0.1, (10.0, 10.0)),
            (0.45, (128.0, 200.0)),
            (0.0, (30.0, 220.0)),
        ];
        let mut right = instancer(4_000, side);
        right.set_height_range(0.0, 20.5);
        let mut wrong = instancer(4_000, side);
        wrong.set_height_range(0.0, 0.0);
        let (mut total, mut wrongly_dropped) = (0, 0);
        for (zoom, focus) in views {
            let mut cam = camera(zoom, focus, f64::from(side));
            cam.set_ground(ground.clone());
            let frustum = Frustum::from_view_proj(cam.view_proj());
            let (in_view, dropped) = dropped_in_view(&mut right, &ground, &motions, &frustum, 0.37);
            assert!(in_view > 0, "zoom {zoom}: the test view shows nothing");
            assert_eq!(
                dropped, 0,
                "zoom {zoom}: {dropped} of {in_view} visible units dropped"
            );
            total += in_view;
            wrongly_dropped += dropped_in_view(&mut wrong, &ground, &motions, &frustum, 0.37).1;
        }
        println!("{total} units in view; a flat height range would drop {wrongly_dropped}");
        assert!(
            wrongly_dropped > 0,
            "the relief case does not exercise the height range"
        );
    }

    /// WP11.11t: the structures and the shadowless objects head their mesh list, counted by `mesh_hazed`, in
    /// their order of before within each group; every drawn record still points at its own instance (the
    /// highlight and the pick go through those indices).
    #[test]
    fn hazed_instances_come_first_and_the_records_follow_them() {
        let motions: Vec<Motion> = crowd(24, 64.0)
            .into_iter()
            .enumerate()
            .map(|(i, m)| match i % 4 {
                1 => m.with_structure(true),
                2 => m.with_shadow_class(ShadowClass::None),
                _ => m,
            })
            .collect();
        let hazed_of: Vec<bool> = motions
            .iter()
            .map(|m| m.structure || m.shadow_class == ShadowClass::None)
            .collect();
        let mut inst = Instancer::new(Style::embedded(), (64.0, 64.0));
        inst.set_height_range(0.0, 6.0);
        inst.update_tick(motions.clone());
        let cam = camera(1.0, (32.0, 32.0), 64.0);
        inst.build(&Frustum::from_view_proj(cam.view_proj()), 0.0, |_, _| 0.0);
        let mut total_hazed = 0;
        for kind in [MeshKind::Cube, MeshKind::Cylinder, MeshKind::Cone] {
            let id = MeshId::of(kind);
            let list = inst.mesh_instances(id);
            let n = inst.mesh_hazed(id) as usize;
            // Where the hazed motions stand: the first `n` instances are those, the rest are not.
            let hazed_at = |x: f32, z: f32| {
                motions
                    .iter()
                    .zip(&hazed_of)
                    .any(|(m, &h)| h && m.at(0.0).0 == [x, z])
            };
            assert!(n > 0 && n < list.len(), "{kind:?}: {n} of {}", list.len());
            for (k, i) in list.iter().enumerate() {
                assert_eq!(
                    hazed_at(i.model[3][0], i.model[3][2]),
                    k < n,
                    "{kind:?} {k}"
                );
            }
            total_hazed += n;
        }
        assert_eq!(total_hazed, 12);
        for rec in &inst.records {
            let at = inst.lists[usize::from(rec.model_mesh)][rec.model_index as usize].model[3];
            assert_eq!([at[0], at[2]], [rec.pos[0], rec.pos[2]]);
        }
        assert_eq!(inst.records.len(), 24);
    }

    #[test]
    fn built_instances_carry_the_player_colors_and_one_list_per_mesh() {
        let mut inst = instancer(1_200, 128.0);
        let cam = camera(1.0, (64.0, 64.0), 128.0);
        let stats = inst.build(&Frustum::from_view_proj(cam.view_proj()), 0.0, |_, _| 0.0);
        assert_eq!(stats.draw_calls(), 3);
        let style = Style::embedded();
        for kind in [MeshKind::Cube, MeshKind::Cylinder, MeshKind::Cone] {
            assert_eq!(inst.instances(kind).len(), 400);
        }
        assert!(inst.instances(MeshKind::Plane).is_empty());
        for p in 0..4 {
            let lin = style.linear(p);
            assert!(
                inst.instances(MeshKind::Cube)
                    .iter()
                    .any(|i| i.color[..3] == lin),
                "player {p} missing"
            );
        }
    }

    /// WP11.5a: `set_palette` changes the colour of the very next frame, for the players it names only.
    #[test]
    fn a_new_palette_colours_the_next_frame_without_a_new_tick() {
        let mut inst = instancer(1_200, 128.0);
        let cam = camera(1.0, (64.0, 64.0), 128.0);
        let frustum = Frustum::from_view_proj(cam.view_proj());
        let has = |inst: &Instancer, lin: [f32; 3]| {
            inst.instances(MeshKind::Cube)
                .iter()
                .any(|i| i.color[..3] == lin)
        };
        inst.build(&frustum, 0.0, |_, _| 0.0);
        let style = Style::embedded();
        assert!(has(&inst, style.linear(0)) && has(&inst, style.linear(1)));
        let mine = [255u8, 128, 0];
        inst.set_palette(&[("orange".to_owned(), mine)]).unwrap();
        inst.build(&frustum, 0.0, |_, _| 0.0);
        let orange = mine.map(crate::style::srgb_to_linear);
        assert!(has(&inst, orange), "player 0 is orange now");
        assert!(!has(&inst, style.linear(0)), "and no longer red");
        assert!(has(&inst, style.linear(1)), "player 1 is as it was");
        assert!(inst.set_palette(&[]).is_err());
    }

    #[test]
    fn instances_stand_on_the_given_ground() {
        let mut inst = instancer(100, 64.0);
        let cam = camera(1.0, (32.0, 32.0), 64.0);
        inst.build(&Frustum::from_view_proj(cam.view_proj()), 0.0, |x, _| {
            x * 0.1
        });
        for i in inst.instances(MeshKind::Cube) {
            assert!((i.model[3][1] - i.model[3][0] * 0.1).abs() < 1e-5);
        }
    }

    #[test]
    fn tile_box_spans_the_relief_plus_the_tallest_shape() {
        let mut inst = Instancer::new(Style::embedded(), (64.0, 64.0));
        inst.set_height_range(-2.0, 20.0);
        inst.update_tick([motion(v2(40, 10), v2(41, 10), 0, 0)]);
        // The unit sits in tile (1, 0); its box covers both positions.
        let b = inst.tile_boxes[1];
        assert!(b.min.x < 40.0 && b.max.x > 41.0);
        assert_eq!(b.min.y, -2.0);
        assert!(b.max.y >= 20.0 + 1.4);
        // Interpolated positions stay inside the box.
        for a in [0.0, 0.25, 1.0] {
            let ([x, z], _) = inst.motions[0].at(a);
            assert!(b.min.x <= x && x <= b.max.x && b.min.z <= z && z <= b.max.z);
        }
    }

    /// A mesh used by two parts of one model gets two instances per entity,
    /// and `mesh_capacity` reserves for both (it used to count the mesh once
    /// per model, follow-up to WP1.14).
    #[test]
    fn mesh_capacity_counts_a_mesh_once_per_use() {
        use crate::mesh::MeshData;
        use crate::model::{Joint, ModelBounds, ModelLods, RigPart};
        let shared = MeshId(crate::model::BUILTIN_MESHES as u16);
        let part = |parent| RigPart {
            mesh: shared,
            parent,
            rest: Mat4::IDENTITY,
            joint: Joint::Fixed,
        };
        let bounds = ModelBounds {
            min: Vec3::splat(-1.0),
            max: Vec3::splat(1.0),
            rest_min: Vec3::splat(-1.0),
            rest_max: Vec3::splat(1.0),
            reach: 2.0,
        };
        // Shape 0: two parts over one mesh at both levels. Shape 1: a plain
        // single-mesh model over the same mesh.
        let twin = ModelLods::with_parts(
            vec![
                vec![part(None), part(Some(0))],
                vec![part(None), part(Some(0))],
            ],
            vec![50.0],
            bounds,
        )
        .unwrap();
        let single = ModelLods::single(shared);
        let models = ModelSet::new(vec![MeshData::cube()], vec![twin, single]).unwrap();
        let mut inst = Instancer::new(Style::embedded(), (64.0, 64.0));
        inst.set_models(models);
        let mut motions = Vec::new();
        for i in 0..5 {
            let mut m = motion(v2(8 + 4 * i, 8), v2(8 + 4 * i, 8), 0, 0);
            m.shape = (i % 2) as u16;
            motions.push(m);
        }
        inst.update_tick(motions);
        // Three entities of shape 0 (2 uses each) and two of shape 1 (1 use).
        let capacity = inst.mesh_capacity();
        assert_eq!(capacity[shared.index()], 3 * 2 + 2);
        // And a frame really draws that many, so the bound is tight.
        let cam = camera(1.0, (32.0, 32.0), 64.0);
        inst.build(&Frustum::from_view_proj(cam.view_proj()), 0.0, |_, _| 0.0);
        assert_eq!(inst.mesh_instances(shared).len(), 8);
    }

    /// The level of detail goes by the box of the stance, not by the box of all poses of all clips (WP11.13c): two
    /// models with one box, the second small in its stance, are drawn at different levels from the same distance.
    #[test]
    fn the_level_of_detail_goes_by_the_stance_not_by_the_box_of_all_poses() {
        use crate::mesh::MeshData;
        use crate::model::{ModelBounds, ModelLods, RigPart};
        let mesh = |n: usize| MeshId((crate::model::BUILTIN_MESHES + n) as u16);
        let chain = |near: usize, rest: f32| {
            let level = |n| {
                vec![RigPart {
                    mesh: mesh(n),
                    parent: None,
                    rest: Mat4::IDENTITY,
                    joint: crate::model::Joint::Fixed,
                }]
            };
            let bounds = ModelBounds {
                min: Vec3::splat(-1.0),
                max: Vec3::splat(1.0),
                rest_min: Vec3::splat(-rest),
                rest_max: Vec3::splat(rest),
                reach: 2.0,
            };
            ModelLods::with_parts(vec![level(near), level(near + 1)], vec![50.0], bounds).unwrap()
        };
        let set = ModelSet::new(
            vec![MeshData::cube(); 4],
            vec![chain(0, 1.0), chain(2, 0.015)],
        )
        .unwrap();
        let mut inst = Instancer::new(Style::embedded(), (64.0, 64.0));
        inst.set_models(set);
        inst.update_tick([0, 1].map(|shape| {
            let at = v2(30 + 4 * i32::from(shape), 32);
            let mut m = motion(at, at, 0, 0);
            m.shape = shape;
            m
        }));
        let cam = camera(0.0, (32.0, 32.0), 64.0);
        let frustum = Frustum::from_view_proj(cam.view_proj());
        let view = FrameView {
            eye: Some(crate::model::EyeView::from_view_proj(
                cam.view_proj(),
                720.0,
            )),
            ..FrameView::models_only(&frustum, 0.0)
        };
        inst.build_frame(&view, |_, _| 0.0);
        let drawn = [0, 1, 2, 3].map(|n| inst.mesh_instances(mesh(n)).len());
        assert_eq!(drawn, [1, 0, 0, 1], "near and far mesh of each model");
    }

    /// An instancer with the real heavy tank of set v4 as every shape (two muzzles on the barrel).
    fn tank_instancer() -> (Instancer, crate::model::ModelLods) {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/set_v4/veyran_heavy_tank.glb");
        let model = crate::glb::load_glb_file(&path, &crate::glb::AxisConvention::ENGINE).unwrap();
        let set =
            crate::glb::model_set(std::slice::from_ref(&model), &crate::glb::DEFAULT_SWITCH_PX)
                .unwrap();
        let chain = set.model(0).clone();
        // Shape 0 is the tank, shape 1 a plain cube (what a wreck of a placeholder looks like).
        let both = ModelSet::new(
            set.extra_meshes().to_vec(),
            vec![chain.clone(), crate::model::ModelLods::single(MeshId(0))],
        )
        .unwrap();
        let mut inst = Instancer::new(Style::embedded(), (256.0, 256.0));
        inst.set_models(both);
        (inst, chain)
    }

    /// A heavy tank at (160 m, 240 m) moving 8 m towards +x, hull 10 -> 30, turret 64 -> 96 (world facing).
    fn moving_tank(slot: u32) -> Motion {
        Motion::from_fixed(
            0,
            0,
            v2(160, 240),
            v2(168, 240),
            Facing::new(10),
            Facing::new(30),
        )
        .with_turret(Facing::new(64), Facing::new(96))
        .with_barrel_pitch(0.2)
        .with_id(UnitId::from_parts(slot, 0))
    }

    /// The heap of a harvester follows its load: a full bin (and one the game does not list) draws it where the model
    /// has it, a part of a load draws it lower and narrower by the numbers of `vehicle_look.ron`, an empty bin draws
    /// none, over capacity is full. Only the load moves, only in its own slot, and the demo's aim does not turn it.
    #[test]
    fn the_heap_slide_follows_the_load() {
        use crate::mesh::MeshData;
        use crate::model::{ModelBounds, ModelLods, RigPart};
        let id = |n: usize| MeshId((crate::model::BUILTIN_MESHES + n) as u16);
        let at = Vec3::new(-1.45, 2.56, 0.0);
        let parts = vec![
            RigPart {
                mesh: id(0),
                parent: None,
                rest: Mat4::IDENTITY,
                joint: Joint::Fixed,
            },
            RigPart {
                mesh: id(1),
                parent: Some(0),
                rest: Mat4::from_translation(at),
                joint: Joint::Load,
            },
        ];
        let bounds = ModelBounds {
            min: Vec3::splat(-3.0),
            max: Vec3::splat(3.0),
            rest_min: Vec3::splat(-3.0),
            rest_max: Vec3::splat(3.0),
            reach: 6.0,
        };
        let chain = ModelLods::with_parts(vec![parts], vec![], bounds).unwrap();
        let models = ModelSet::new(vec![MeshData::cube(), MeshData::cube()], vec![chain]).unwrap();
        let mut inst = Instancer::new(Style::embedded(), (64.0, 64.0));
        inst.set_models(models);
        // Facing 0: the unit's frame is the world's.
        inst.update_tick([1, 2].map(|slot| {
            let p = v2(8 + 12 * i32::try_from(slot).unwrap(), 32);
            motion(p, p, 0, 0).with_id(UnitId::from_parts(slot, 0))
        }));
        let cam = camera(1.0, (32.0, 32.0), 64.0);
        let frustum = Frustum::from_view_proj(cam.view_proj());
        let mut heaps = |loads: &[(u32, f32)], aim: Option<[f32; 2]>| -> Vec<Mat4> {
            inst.set_aim(aim);
            inst.set_loads(loads.iter().copied());
            inst.build(&frustum, 1.0, |_, _| 0.0);
            assert_eq!(inst.mesh_instances(id(0)).len(), 2, "both hulls are drawn");
            inst.mesh_instances(id(1))
                .iter()
                .map(|i| Mat4::from_cols_array_2d(&i.model))
                .collect()
        };
        let rest = heaps(&[], None);
        assert_eq!(rest.len(), 2, "a unit that is not listed has a full bin");
        assert!((rest[0].w_axis.y - 2.56).abs() < 1e-5);
        // (load, metres sunk, scale along the three axes); slot 2 is not listed and stays full.
        for (fill, sink, scale) in [
            (1.0, 0.0, [1.0, 1.0, 1.0]),
            (1.5, 0.0, [1.0, 1.0, 1.0]),
            (0.625, 0.60, [0.96, 0.925, 0.895]),
            (0.25, 1.40, [0.90, 0.80, 0.76]),
        ] {
            let got = heaps(&[(1, fill)], None);
            assert_eq!(got.len(), 2, "{fill}");
            assert_eq!(got[1], rest[1], "{fill}: the other unit");
            let d = (rest[0].w_axis - got[0].w_axis).truncate();
            assert!(
                (d - Vec3::new(0.0, sink, 0.0)).length() < 1e-4,
                "{fill}: {d}"
            );
            let ratio = |k: usize| got[0].col(k).length() / rest[0].col(k).length();
            for (k, want) in scale.into_iter().enumerate() {
                assert!(
                    (ratio(k) - want).abs() < 1e-4,
                    "{fill}: axis {k}: {}",
                    ratio(k)
                );
            }
        }
        // Empty: no heap for that unit, the other keeps its own.
        assert_eq!(heaps(&[(1, 0.0)], None), [rest[1]]);
        assert!(heaps(&[(1, 0.0), (2, 0.0)], None).is_empty());
        // The aim that turns turrets leaves the heap alone.
        assert_eq!(heaps(&[], Some([60.0, 60.0])), rest);
    }

    /// The anchor is where the drawn barrel carries it: the barrel instance the frame uploaded, times the
    /// muzzle's own matrix. Interpolated (alpha 0.37), on a sloped ground, with the turret off the hull and
    /// the barrel pitched, so a pose that differs from the draw's in any one of them fails.
    #[test]
    fn an_anchor_is_where_the_drawn_barrel_carries_it() {
        let (mut inst, chain) = tank_instancer();
        inst.update_tick([moving_tank(3)]);
        let ground = |x: f32, z: f32| 0.05 * x + 0.02 * z;
        let alpha = 0.37;
        let cam = camera(0.0, (162.0, 240.0), 256.0);
        let frustum = Frustum::from_view_proj(cam.view_proj());
        let view = FrameView::models_only(&frustum, alpha);
        inst.build_frame(&view, ground);
        let barrel = chain.parts(0)[2];
        let drawn = inst.mesh_instances(barrel.mesh);
        assert_eq!(drawn.len(), 1, "the tank is in view");
        let barrel_world = Mat4::from_cols_array_2d(&drawn[0].model);
        for (n, name) in ["muzzle_l", "muzzle_r"].iter().enumerate() {
            let local = chain
                .anchors(0)
                .iter()
                .find(|a| a.name == *name)
                .unwrap()
                .local;
            let expected = (barrel_world * local).transform_point3(Vec3::ZERO);
            let got = inst.anchor_world(3, "muzzle", n, alpha, ground).unwrap();
            assert!(
                (Vec3::from(got) - expected).length() < 1e-4,
                "{name}: {got:?} vs {expected}"
            );
        }
        // n wraps, so a burst of three alternates left, right, left.
        let l = inst.anchor_world(3, "muzzle", 0, alpha, ground).unwrap();
        assert_eq!(inst.anchor_world(3, "muzzle", 2, alpha, ground).unwrap(), l);
        // The interpolation matters: another alpha is another place (the tank drives, the turret turns).
        let other = inst.anchor_world(3, "muzzle", 0, 0.9, ground).unwrap();
        assert!((Vec3::from(other) - Vec3::from(l)).length() > 0.1);
        // Drawn at twice its size (the far-zoom scale), the muzzle is at the drawn barrel end too, twice
        // as far from the unit's origin (zoom fix round 4).
        inst.build_frame(&view.with_model_scale(2.0), ground);
        let barrel_world = Mat4::from_cols_array_2d(&inst.mesh_instances(barrel.mesh)[0].model);
        for (n, name) in ["muzzle_l", "muzzle_r"].iter().enumerate() {
            let local = chain
                .anchors(0)
                .iter()
                .find(|a| a.name == *name)
                .unwrap()
                .local;
            let expected = (barrel_world * local).transform_point3(Vec3::ZERO);
            let got = Vec3::from(inst.anchor_world(3, "muzzle", n, alpha, ground).unwrap());
            assert!(
                (got - expected).length() < 1e-3,
                "{name} at 2x: {got} vs {expected}"
            );
        }
    }

    /// The recoil slides the drawn barrel back along its own pitched `-X`, and the muzzle anchor goes with it
    /// (WP11.8b): the barrel instance and both muzzles move by `recoil` metres against the barrel's bore, for the
    /// unit in the listed slot only, and not at all with an empty list.
    #[test]
    fn recoil_slides_the_barrel_and_its_muzzles_back_along_the_pitched_bore() {
        let (mut inst, chain) = tank_instancer();
        inst.update_tick([moving_tank(3), moving_tank(4)]);
        let ground = |x: f32, z: f32| 0.05 * x + 0.02 * z;
        let alpha = 0.37;
        let cam = camera(0.0, (162.0, 240.0), 256.0);
        let frustum = Frustum::from_view_proj(cam.view_proj());
        let view = FrameView::models_only(&frustum, alpha);
        let barrel = chain.parts(0)[2];
        let drawn_of = |inst: &mut Instancer, k: usize| {
            inst.build_frame(&view, ground);
            let all = inst.mesh_instances(barrel.mesh);
            assert_eq!(all.len(), 2, "both tanks are in view");
            Mat4::from_cols_array_2d(&all[k].model)
        };
        let rest0 = drawn_of(&mut inst, 0);
        let rest1 = drawn_of(&mut inst, 1);
        let muzzle = |inst: &Instancer, slot, n| {
            Vec3::from(inst.anchor_world(slot, "muzzle", n, alpha, ground).unwrap())
        };
        let (rest_l, rest_r) = (muzzle(&inst, 3, 0), muzzle(&inst, 3, 1));
        // The barrel's own -X in the world, pitched with it (0.2 rad, so this is not the hull's -X).
        let bore_back = rest0.transform_vector3(Vec3::new(-1.0, 0.0, 0.0));
        let recoil = 0.5;
        inst.set_recoils([(3, recoil)]);
        let moved0 = drawn_of(&mut inst, 0);
        let moved1 = drawn_of(&mut inst, 1);
        let want = bore_back * recoil;
        let shift = moved0.transform_point3(Vec3::ZERO) - rest0.transform_point3(Vec3::ZERO);
        assert!(
            (shift - want).length() < 1e-4,
            "barrel moved {shift} not {want}"
        );
        assert!(want.length() > 0.4, "the move is the recoil itself");
        assert_eq!(moved1, rest1, "the other tank's barrel stays");
        for (n, rest) in [(0, rest_l), (1, rest_r)] {
            let got = muzzle(&inst, 3, n);
            assert!(
                (got - rest - want).length() < 1e-4,
                "muzzle {n}: {got} from {rest}"
            );
        }
        // An empty list is the rest pose again.
        inst.set_recoils([]);
        assert_eq!(drawn_of(&mut inst, 0), rest0);
        assert_eq!(muzzle(&inst, 3, 0), rest_l);
    }

    /// The pitch moves the muzzle anchor with the barrel (WP11.8b): a raised barrel has its muzzle higher and
    /// nearer the turret, and a level one is where it was without a pitch.
    #[test]
    fn a_raised_barrel_lifts_the_muzzle_anchor() {
        let (mut inst, _) = tank_instancer();
        let mut muzzle = |pitch: f32| {
            let m =
                Motion::from_fixed(0, 0, v2(80, 80), v2(80, 80), Facing::new(0), Facing::new(0))
                    .with_turret(Facing::new(0), Facing::new(0))
                    .with_barrel_pitch(pitch)
                    .with_id(UnitId::from_parts(0, 0));
            inst.update_tick([m]);
            Vec3::from(inst.anchor_world(0, "muzzle", 0, 0.0, |_, _| 0.0).unwrap())
        };
        let level = muzzle(0.0);
        let raised = muzzle(0.4);
        assert!(raised.y > level.y + 0.2, "{raised} over {level}");
        assert!(raised.x < level.x, "{raised} short of {level}");
        assert!(
            (raised.z - level.z).abs() < 1e-5,
            "pitch stays in the vertical plane"
        );
    }

    /// A pitch set on a motion with no simulated turret is drawn too, with or without the demo aim, and the
    /// demo's own guess stays where no pitch is set (WP11.8b).
    #[test]
    fn a_pitch_on_a_motion_without_a_turret_is_drawn() {
        let (mut inst, _) = tank_instancer();
        let muzzle = |inst: &mut Instancer, pitch: f32| {
            let m =
                Motion::from_fixed(0, 0, v2(80, 80), v2(80, 80), Facing::new(0), Facing::new(0))
                    .with_barrel_pitch(pitch)
                    .with_id(UnitId::from_parts(0, 0));
            inst.update_tick([m]);
            Vec3::from(inst.anchor_world(0, "muzzle", 0, 0.0, |_, _| 0.0).unwrap())
        };
        let level = muzzle(&mut inst, 0.0);
        let raised = muzzle(&mut inst, 0.4);
        assert!(raised.y > level.y + 0.2, "{raised} over {level}");
        // With the demo aim on, the pitch still wins; with none set the demo's own pitch shows.
        inst.set_aim(Some([200.0, 80.0]));
        let demo = muzzle(&mut inst, 0.0);
        let both = muzzle(&mut inst, 0.4);
        assert!(demo.y > level.y, "the demo raises it: {demo} over {level}");
        assert!(both.y > demo.y + 0.1, "{both} over the demo's {demo}");
    }

    /// Mutations: only the hull goes dark, or no part does; the rest of the matrix changes with it (WP11.14l-3).
    #[test]
    fn dark_windows_hold_the_instance_just_under_full_light() {
        let lit = moving_tank(0);
        assert_eq!(lit.shown_dim(), 1.0);
        let dark = lit.with_dark_windows();
        // Under the 0.99999 of `window_glow` in `scene.wgsl`, and nowhere near a visible step.
        assert_eq!(dark.shown_dim(), 0.999_984_74);
        assert_eq!(dark.dim(), 1.0);
        assert_eq!(dark.with_dim(0.45).shown_dim(), 0.45);
    }

    #[test]
    fn every_part_of_a_dimmed_model_shows_the_same_share_of_its_light() {
        let (mut inst, _) = tank_instancer();
        let cam = camera(1.0, (164.0, 240.0), 512.0);
        let frustum = Frustum::from_view_proj(cam.view_proj());
        let mut drawn = |dim: f32| -> Vec<[[f32; 4]; 4]> {
            inst.update_tick([moving_tank(0).with_dim(dim)]);
            inst.build(&frustum, 1.0, |_, _| 0.0);
            let lists = inst.lists.iter().flatten();
            lists.map(|i| i.model).collect()
        };
        let (full, dark) = (drawn(1.0), drawn(0.4));
        assert!(full.len() > 1 && full.len() == dark.len(), "hull and parts");
        for (mut a, b) in full.into_iter().zip(dark) {
            assert_eq!((a[3][3], b[3][3]), (1.0, 0.4));
            a[3][3] = 0.4;
            assert_eq!(a, b);
        }
    }

    /// `has_anchor` answers from the model alone: the muzzle prefix is there, another is not, and a slot that is not
    /// a unit has none.
    #[test]
    fn has_anchor_asks_the_model_for_a_prefix() {
        let (mut inst, _) = tank_instancer();
        inst.update_tick([moving_tank(3)]);
        assert!(inst.has_anchor(3, "muzzle"));
        assert!(!inst.has_anchor(3, "fx_exhaust"));
        assert!(!inst.has_anchor(9, "muzzle"));
    }

    /// With the turret 64 steps off the hull, the muzzle is a quarter turn about the turret pivot from where it is
    /// with the turret straight, in the world, on a hull that itself faces 20 steps off the axis.
    #[test]
    fn a_turret_64_steps_off_the_hull_swings_the_muzzle_a_quarter_turn_about_the_pivot() {
        let (mut inst, _) = tank_instancer();
        let mut at = |hull: u8, turret: u8| {
            let m = Motion::from_fixed(
                0,
                0,
                v2(80, 80),
                v2(80, 80),
                Facing::new(hull),
                Facing::new(hull),
            )
            .with_turret(Facing::new(turret), Facing::new(turret))
            .with_id(UnitId::from_parts(0, 0));
            inst.update_tick([m]);
            Vec3::from(inst.anchor_world(0, "muzzle", 0, 0.0, |_, _| 0.0).unwrap())
        };
        let straight = at(20, 20);
        let turned = at(20, 20 + 64);
        // The turret pivot in the world: 0.624 m along the hull's facing (20 steps) and 1.334 m up from the
        // unit's origin at (80, 80) m.
        let (s, c) = (20.0_f32 * std::f32::consts::TAU / 256.0).sin_cos();
        let pivot = Vec3::new(80.0 + 0.624 * c, 1.334, 80.0 + 0.624 * s);
        let (b, a) = ((straight - pivot).with_y(0.0), (turned - pivot).with_y(0.0));
        assert!((b.length() - a.length()).abs() < 1e-4);
        assert!(b.dot(a).abs() < 1e-3, "a right angle, got {}", b.dot(a));
        // Towards +Z from +X: (x, z) -> (-z, x).
        assert!(
            (a - Vec3::new(-b.z, 0.0, b.x)).length() < 1e-3,
            "{a} from {b}"
        );
        assert!((straight.y - turned.y).abs() < 1e-5);
    }

    /// A slot names a unit or a wreck and nothing else: a slot that is not there, or whose model has no
    /// anchors, gives nothing, and units are found whether their slots rise or not.
    #[test]
    fn an_anchor_is_found_by_slot_and_a_wreck_slot_is_not_a_unit() {
        let (mut inst, _) = tank_instancer();
        let rise = Motion::from_fixed(0, 0, v2(80, 80), v2(80, 80), Facing::new(0), Facing::new(0));
        // A plain cube (no parts) drawn as a wreck in slot 7, above every unit's slot.
        let mut wreck = rise.with_id(UnitId::from_parts(7, u32::MAX));
        wreck.shape = 1;
        let tank = rise.with_id(UnitId::from_parts(3, 0));
        inst.update_tick([tank, wreck]);
        let find = |inst: &Instancer, slot| inst.anchor_world(slot, "muzzle", 0, 0.0, |_, _| 0.0);
        assert!(find(&inst, 3).is_some());
        assert!(find(&inst, 5).is_none(), "no unit has slot 5");
        assert!(
            find(&inst, 7).is_none(),
            "the wreck is its own slot and has no muzzle"
        );
        // Unsorted slots are found too (the linear search).
        inst.update_tick([wreck, tank]);
        assert!(find(&inst, 3).is_some());
        assert!(find(&inst, 7).is_none());
        assert!(find(&inst, 4).is_none());
        let at = |slot| rise.with_id(UnitId::from_parts(slot, 0));
        inst.update_tick([at(9), at(2), at(5), at(1)]);
        for slot in [9, 2, 5, 1] {
            assert!(find(&inst, slot).is_some(), "slot {slot}, slots not rising");
        }
        assert!(find(&inst, 3).is_none());
        // Placeholder models answer nothing at all.
        let mut plain = Instancer::new(Style::embedded(), (64.0, 64.0));
        plain.update_tick([tank]);
        assert!(find(&plain, 3).is_none());
    }

    /// What the anchor lookup costs (a measurement, not a test that can fail): one `anchor_world` among 5,000
    /// units with ascending slots (binary search) and among 5,000 whose slots are not ascending (a scan), and
    /// what the check for ascending slots adds to `update_tick` (the only per-tick cost of the feature).
    /// Alternating runs. `cargo test --release -p sf_render --lib what_the_anchor_lookup_costs -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement, run by hand"]
    fn what_the_anchor_lookup_costs() {
        use std::time::Instant;
        let (mut inst, _) = tank_instancer();
        let tanks = |reverse_pairs: bool| -> Vec<Motion> {
            (0..5000_u32)
                .map(|i| {
                    let slot = if reverse_pairs { i ^ 1 } else { i };
                    Motion::from_fixed(
                        0,
                        0,
                        v2(8 * (i % 100) as i32, 8 * (i / 100) as i32),
                        v2(8 * (i % 100) as i32, 8 * (i / 100) as i32),
                        Facing::new(i as u8),
                        Facing::new(i as u8),
                    )
                    .with_turret(Facing::new(1), Facing::new(2))
                    .with_id(UnitId::from_parts(slot, 0))
                })
                .collect()
        };
        let (sorted, unsorted) = (tanks(false), tanks(true));
        let ground = |_: f32, _: f32| 0.0;
        for round in 0..5 {
            let mut line = format!("round {round}:");
            for (name, motions) in [("ascending", &sorted), ("not ascending", &unsorted)] {
                inst.update_tick(motions.iter().copied());
                let began = Instant::now();
                let mut sum = 0.0;
                for k in 0..200_000_u32 {
                    sum += inst
                        .anchor_world(k % 5000, "muzzle", (k % 7) as usize, 0.5, ground)
                        .map_or(0.0, |p| p[0]);
                }
                let per = began.elapsed().as_nanos() as f64 / 200_000.0;
                line += &format!(" {name}: {per:.0} ns per anchor_world ({sum:.0});");
            }
            let began = Instant::now();
            for _ in 0..2000 {
                inst.update_tick(sorted.iter().copied());
            }
            let tick = began.elapsed().as_nanos() as f64 / 2000.0;
            let ids: Vec<u32> = sorted.iter().map(|m| m.id.index()).collect();
            let began = Instant::now();
            let mut all = 0;
            for _ in 0..20_000 {
                all += usize::from(ids.windows(2).all(|w| w[0] < w[1]));
            }
            let check = began.elapsed().as_nanos() as f64 / 20_000.0;
            line += &format!(
                " update_tick {:.1} us of which the ascending check {check:.0} ns ({all})",
                tick / 1e3
            );
            println!("{line}");
        }
    }

    #[test]
    fn totals_per_mesh_count_hidden_entities_too() {
        let mut inst = instancer(3000, 256.0);
        let near = camera(0.2, (128.0, 128.0), 256.0);
        let stats = inst.build(&Frustum::from_view_proj(near.view_proj()), 0.5, |_, _| 0.0);
        assert_eq!(stats.total_per_mesh.iter().sum::<u32>(), 3000);
        assert!(stats.visible < stats.total);
        for k in 0..MeshKind::ALL.len() {
            assert!(stats.per_mesh[k] <= stats.total_per_mesh[k]);
        }
    }

    #[test]
    fn set_style_changes_the_look_and_the_per_mesh_totals() {
        let mut inst = instancer(300, 64.0);
        let cam = camera(1.0, (32.0, 32.0), 64.0);
        let frustum = Frustum::from_view_proj(cam.view_proj());
        let before = inst.build(&frustum, 0.0, |_, _| 0.0);
        assert!(before.total_per_mesh[MeshKind::Cone.index()] > 0);
        // Every shape becomes a cube, taller than any before, in one color.
        let style = Style::from_ron(
            "(palette: [(name: \"a\", srgb: (255, 0, 0))],
              shapes: [(mesh: Cube, size: (1.0, 3.0, 1.0))])",
        )
        .unwrap();
        inst.set_style(style);
        let after = inst.build(&frustum, 0.0, |_, _| 0.0);
        assert_eq!(after.total, before.total);
        assert_eq!(after.total_per_mesh[MeshKind::Cube.index()], 300);
        assert_eq!(after.total_per_mesh[MeshKind::Cone.index()], 0);
        assert_eq!(inst.instances(MeshKind::Cone).len(), 0);
        assert!(
            inst.instances(MeshKind::Cube)
                .iter()
                .all(|i| i.color[0] > 0.9 && i.color[1] == 0.0)
        );
    }
}
