//! Skinned meshes and baked animation clips (WP11.7e-1).
//!
//! A skinned model keeps instancing: at load every clip is sampled at [`BAKE_FPS`] into the joint
//! matrices of each frame, and all frames of all clips go into one texture per model
//! ([`BakedAnimation`]). Row 0 is the rest pose, the rows after it are the frames of the clips one
//! after the other; a row holds three texels per joint, the three rows of the joint's 3x4 affine
//! matrix. The vertex shader (`vs_skinned` in `scene.wgsl`) reads the four joints and weights of its
//! vertex ([`SkinVertex`]) and blends the matrices of two neighbouring frames of the instance's clip
//! ([`AnimInstance`]); [`skin_point`] is the same math on the CPU, for tests and bounds.
//!
//! **Linear blend skinning with matrices**, not dual quaternions: matrices carry a joint scale, the
//! blend between two frames and between four joints is the same linear sum the CPU reference does
//! bit for bit, and the candy-wrapper loss of volume at a twisted joint is small at the sizes a
//! figure is seen in this game (20 to 50 px). Dual quaternions can come later behind the same
//! texture rows if close-ups need them.
//!
//! Nothing here reaches `sf_sim`: the animation is render state only, driven by wall-clock or
//! render time ([`Animator`]), and never feeds back into the simulation.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3, Vec4};

/// Frames per second at which every clip is baked. Part of the texture format (a frame is a row),
/// not a look tunable: 30 is the rate the clip sources are authored at, and the shader blends
/// linearly between two rows, so a higher rate only costs texture rows.
pub const BAKE_FPS: u32 = 30;
/// Most joints of one skin. Three texels a joint make a row of at most 192 texels.
pub const MAX_JOINTS: usize = 64;
/// Most clips of one model.
pub const MAX_CLIPS: usize = 32;
/// Most rows of one baked texture, the rest pose included: 2048 is the smallest
/// `max_texture_dimension_2d` wgpu guarantees (downlevel), 68 seconds of clips at [`BAKE_FPS`].
pub const MAX_BAKED_ROWS: usize = 2048;
/// Texels per joint in a row: the three rows of a 3x4 affine matrix.
pub const TEXELS_PER_JOINT: usize = 3;

/// The fourth joint, with weight 0, of a vertex the tone of a man works on ([`AnimInstance::tone`]): his cloth and pack,
/// not his face, boots or weapon. A joint of weight 0 moves nothing. Keep in step with `TONED` of scene.wgsl.
pub const TONED: u8 = 1;

/// The skin of one vertex: up to four joints (indices into the skin's joint list) and their
/// weights as unorm8 that sum to exactly 255 ([`quantise_weights`]). An extra vertex buffer of
/// its own (slot 3), like the UVs, so the 40-byte [`crate::mesh::Vertex`] of every rigid mesh
/// stays as it is.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct SkinVertex {
    pub joints: [u8; 4],
    pub weights: [u8; 4],
}

/// Per-instance animation state, a vertex buffer of its own (slot 4, one step per instance):
/// `start` is the first row of the clip, `frames` its frame count and `pos` the position in
/// frames, `0 <= pos <= frames`. A clip has `frames + 1` rows, the last one the pose at the clip's
/// last key. The shader blends rows `start + floor(pos)` and the next one (both held at the last
/// row) by the fraction: a looping clip keeps `pos` below `frames` and wraps, a one-shot clip
/// holds `pos = frames`, its last key exactly. All zero (`frames == 0`) is the rest pose, row 0:
/// what an instance without an animation draws.
///
/// `tone` is the light or dark of the man's cloth and pack (WP11.13b-1): the colour of the vertices marked [`TONED`]
/// times `1 + tone`. 0 changes no bit.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct AnimInstance {
    pub start: u32,
    pub frames: u32,
    pub pos: f32,
    pub tone: f32,
}

impl AnimInstance {
    /// The rest pose (row 0).
    pub const REST: Self = Self {
        start: 0,
        frames: 0,
        pos: 0.0,
        tone: 0.0,
    };
}

/// One baked clip: its rows in the texture.
#[derive(Clone, Debug, PartialEq)]
pub struct BakedClip {
    pub name: String,
    /// First row (row 0 is the rest pose, so at least 1).
    pub start: u32,
    /// Frames of the clip: `max(1, round(duration * BAKE_FPS))`. The clip has `frames + 1` rows:
    /// row `i` is the pose at `i / BAKE_FPS` seconds, the last row the pose at `duration` (the last
    /// key). A looping clip goes from that row back to row 0 of the clip, so author a loop with its
    /// last key equal to its first.
    pub frames: u32,
    /// Seconds from the first to the last key of the clip.
    pub duration: f32,
}

/// All clips of one skinned model, baked. The texture is `width() x height()` texels of
/// `Rgba32Float`.
#[derive(Clone, Debug, PartialEq)]
pub struct BakedAnimation {
    pub joints: u32,
    pub clips: Vec<BakedClip>,
    /// Row-major, `height()` rows of `width()` texels.
    pub texels: Vec<[f32; 4]>,
}

impl BakedAnimation {
    pub fn width(&self) -> u32 {
        self.joints * TEXELS_PER_JOINT as u32
    }

    pub fn height(&self) -> u32 {
        (self.texels.len() / (self.width().max(1) as usize)) as u32
    }

    /// Bytes of the texture on the GPU (16 a texel, no mips).
    pub fn gpu_bytes(&self) -> u64 {
        self.texels.len() as u64 * 16
    }

    /// The clip named `name`.
    pub fn clip(&self, name: &str) -> Option<usize> {
        self.clips.iter().position(|c| c.name == name)
    }

    /// The matrix of `joint` in `row`.
    pub fn joint_matrix(&self, row: u32, joint: u32) -> Mat4 {
        let at = row as usize * self.width() as usize + joint as usize * TEXELS_PER_JOINT;
        let r = [self.texels[at], self.texels[at + 1], self.texels[at + 2]].map(Vec4::from);
        Mat4::from_cols(
            Vec4::new(r[0].x, r[1].x, r[2].x, 0.0),
            Vec4::new(r[0].y, r[1].y, r[2].y, 0.0),
            Vec4::new(r[0].z, r[1].z, r[2].z, 0.0),
            Vec4::new(r[0].w, r[1].w, r[2].w, 1.0),
        )
    }

    /// The same animation for a model `factor` times as big ([`crate::glb::LoadedModel::scaled`]):
    /// the translations scale, rotations do not.
    pub fn scaled(&self, factor: f32) -> Self {
        let mut out = self.clone();
        for t in &mut out.texels {
            t[3] *= factor;
        }
        out
    }

    /// The two rows and the blend fraction an instance draws, as `vs_skinned` picks them.
    pub fn rows_of(anim: AnimInstance) -> (u32, u32, f32) {
        if anim.frames == 0 {
            return (0, 0, 0.0);
        }
        let floor = anim.pos.max(0.0).floor();
        let i0 = (floor as u32).min(anim.frames);
        let i1 = (i0 + 1).min(anim.frames);
        (anim.start + i0, anim.start + i1, anim.pos.max(0.0) - floor)
    }

    /// The blended 3x4 rows of a vertex in `row` (the shader's `blend_rows`).
    fn blend_rows(&self, row: u32, skin: &SkinVertex) -> [Vec4; 3] {
        let mut out = [Vec4::ZERO; 3];
        for i in 0..4 {
            let w = f32::from(skin.weights[i]) / 255.0;
            let at =
                row as usize * self.width() as usize + skin.joints[i] as usize * TEXELS_PER_JOINT;
            for (k, o) in out.iter_mut().enumerate() {
                *o += w * Vec4::from(self.texels[at + k]);
            }
        }
        out
    }

    /// The bounding box of `vertices` (with their `skin`) over every row of the texture, the rest
    /// pose included: per joint the box of the vertices it moves, carried through each row's matrix
    /// and boxed again (WP11.13c; a sphere round that box before, which is wide for a long thin
    /// limb). A skinned vertex is a convex sum of its joints' images (and a blended
    /// frame a convex sum of two rows), so it never leaves the union. `None` for no vertices.
    pub fn pose_bounds(&self, vertices: &[[f32; 3]], skin: &[SkinVertex]) -> Option<(Vec3, Vec3)> {
        let n = self.joints as usize;
        let mut lo = vec![Vec3::splat(f32::MAX); n];
        let mut hi = vec![Vec3::splat(f32::MIN); n];
        for (p, s) in vertices.iter().zip(skin) {
            for i in 0..4 {
                if s.weights[i] > 0 {
                    let j = s.joints[i] as usize;
                    lo[j] = lo[j].min(Vec3::from(*p));
                    hi[j] = hi[j].max(Vec3::from(*p));
                }
            }
        }
        let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for row in 0..self.height() {
            for j in 0..n {
                if lo[j].x > hi[j].x {
                    continue;
                }
                let m = self.joint_matrix(row, j as u32);
                let centre = m.transform_point3((lo[j] + hi[j]) * 0.5);
                let half = (hi[j] - lo[j]) * 0.5;
                let r = m.x_axis.truncate().abs() * half.x
                    + m.y_axis.truncate().abs() * half.y
                    + m.z_axis.truncate().abs() * half.z;
                min = min.min(centre - r);
                max = max.max(centre + r);
            }
        }
        (min.x <= max.x).then_some((min, max))
    }
}

/// Where a vertex at `position` with `skin` ends up for `anim`: the CPU copy of `vs_skinned`,
/// operation for operation (four joints per row, then the mix of the two rows).
pub fn skin_point(
    baked: &BakedAnimation,
    skin: &SkinVertex,
    position: [f32; 3],
    anim: AnimInstance,
) -> Vec3 {
    let (row_a, row_b, f) = BakedAnimation::rows_of(anim);
    let a = baked.blend_rows(row_a, skin);
    let b = baked.blend_rows(row_b, skin);
    let p = Vec3::from(position).extend(1.0);
    let m = [0, 1, 2].map(|k| a[k] * (1.0 - f) + b[k] * f);
    Vec3::new(m[0].dot(p), m[1].dot(p), m[2].dot(p))
}

/// Weights as unorm8 that sum to exactly 255: scaled to a sum of 1 first (a file whose weights do
/// not sum to 1 still draws a whole vertex), then rounded down with the remainder going to the
/// largest fractions. `None` if no weight is above zero (or one is negative or not finite).
pub fn quantise_weights(weights: [f32; 4]) -> Option<[u8; 4]> {
    if weights.iter().any(|w| !w.is_finite() || *w < 0.0) {
        return None;
    }
    let sum: f32 = weights.iter().sum();
    if sum <= 0.0 {
        return None;
    }
    let scaled = weights.map(|w| w / sum * 255.0);
    let mut out = scaled.map(|w| w.floor() as u8);
    let mut left = 255 - out.iter().map(|&w| u32::from(w)).sum::<u32>();
    let mut order = [0usize, 1, 2, 3];
    order.sort_by(|&a, &b| {
        (scaled[b] - scaled[b].floor())
            .total_cmp(&(scaled[a] - scaled[a].floor()))
            .then(a.cmp(&b))
    });
    for &i in order.iter().cycle() {
        if left == 0 {
            break;
        }
        out[i] += 1;
        left -= 1;
    }
    Some(out)
}

/// How a channel interpolates between its keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interp {
    Linear,
    Step,
}

/// What a channel animates.
#[derive(Clone, Debug, PartialEq)]
pub enum Values {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Scale(Vec<Vec3>),
}

/// One channel of a clip: a node, its key times and values.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub node: usize,
    pub interp: Interp,
    pub times: Vec<f32>,
    pub values: Values,
}

/// A clip as read from the file.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipSource {
    pub name: String,
    pub channels: Vec<Channel>,
}

/// A node's local transform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trs {
    pub t: Vec3,
    pub r: Quat,
    pub s: Vec3,
}

impl Trs {
    fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.s, self.r, self.t)
    }
}

/// Everything the bake needs: every node of the file (parent and rest transform), the skin's
/// joints (node indices) with their inverse bind matrices, and the clips.
#[derive(Clone, Debug, PartialEq)]
pub struct SkeletonSource {
    pub parents: Vec<Option<usize>>,
    pub rest: Vec<Trs>,
    pub joints: Vec<usize>,
    pub inverse_bind: Vec<Mat4>,
    pub clips: Vec<ClipSource>,
}

fn key_span(times: &[f32], t: f32) -> (usize, usize, f32) {
    let last = times.len() - 1;
    if t <= times[0] {
        return (0, 0, 0.0);
    }
    if t >= times[last] {
        return (last, last, 0.0);
    }
    let k = times.partition_point(|&x| x <= t) - 1;
    let span = times[k + 1] - times[k];
    let f = if span > 0.0 {
        (t - times[k]) / span
    } else {
        0.0
    };
    (k, k + 1, f)
}

impl Channel {
    fn apply(&self, t: f32, trs: &mut Trs) {
        let (a, b, mut f) = key_span(&self.times, t);
        if self.interp == Interp::Step {
            f = 0.0;
        }
        match &self.values {
            Values::Translation(v) => trs.t = v[a].lerp(v[b], f),
            Values::Rotation(v) => trs.r = v[a].slerp(v[b], f).normalize(),
            Values::Scale(v) => trs.s = v[a].lerp(v[b], f),
        }
    }

    fn len(&self) -> usize {
        match &self.values {
            Values::Translation(v) | Values::Scale(v) => v.len(),
            Values::Rotation(v) => v.len(),
        }
    }
}

/// Bake `source` into the texture, in engine axes: every joint matrix `G * IBM` becomes
/// `S (G * IBM) S^-1` for the axis conversion `convert` (`S`), the same map the loader applies to
/// the part transforms; the vertices get `S` itself. The message of an error says what is wrong.
pub fn bake(source: &SkeletonSource, convert: Mat4) -> Result<BakedAnimation, String> {
    let n = source.joints.len();
    if n == 0 {
        return Err("a skin without joints".into());
    }
    if n > MAX_JOINTS {
        return Err(format!("a skin with {n} joints (at most {MAX_JOINTS})"));
    }
    if source.inverse_bind.len() != n {
        return Err(format!(
            "{} inverse bind matrices for {n} joints",
            source.inverse_bind.len()
        ));
    }
    if source.clips.len() > MAX_CLIPS {
        return Err(format!(
            "{} animation clips (at most {MAX_CLIPS})",
            source.clips.len()
        ));
    }
    let nodes = source.parents.len();
    if source.rest.len() != nodes || source.joints.iter().any(|&j| j >= nodes) {
        return Err("a joint or animated node that is not in the file".into());
    }
    let mut clips = Vec::new();
    let mut rows = 1usize;
    for clip in &source.clips {
        let mut duration: f32 = 0.0;
        for ch in &clip.channels {
            if ch.node >= nodes {
                return Err(format!("clip {}: a channel on a missing node", clip.name));
            }
            if ch.times.is_empty() || ch.len() != ch.times.len() {
                return Err(format!(
                    "clip {}: a channel with {} keys and {} values",
                    clip.name,
                    ch.times.len(),
                    ch.len()
                ));
            }
            if ch.times.iter().any(|t| !t.is_finite() || *t < 0.0)
                || ch.times.windows(2).any(|w| w[1] < w[0])
            {
                return Err(format!(
                    "clip {}: key times must be finite, not negative and in order",
                    clip.name
                ));
            }
            duration = duration.max(*ch.times.last().unwrap_or(&0.0));
        }
        let frames = ((duration * BAKE_FPS as f32).round() as usize).max(1);
        clips.push(BakedClip {
            name: clip.name.clone(),
            start: rows as u32,
            frames: frames as u32,
            duration,
        });
        rows += frames + 1;
        if rows > MAX_BAKED_ROWS {
            return Err(format!(
                "the clips need more than {MAX_BAKED_ROWS} baked frames at {BAKE_FPS} fps \
                 (the rest pose included)"
            ));
        }
    }
    let convert_inv = convert.inverse();
    let width = n * TEXELS_PER_JOINT;
    let mut texels = Vec::with_capacity(rows * width);
    let mut local = source.rest.clone();
    let mut global: Vec<Option<Mat4>> = vec![None; nodes];
    let mut push_row = |local: &[Trs], texels: &mut Vec<[f32; 4]>| -> Result<(), String> {
        global.iter_mut().for_each(|g| *g = None);
        for (k, &joint) in source.joints.iter().enumerate() {
            let g = global_of(joint, &source.parents, local, &mut global)?;
            let m = convert * g * source.inverse_bind[k] * convert_inv;
            if !m.is_finite() {
                return Err("a joint matrix is not finite".into());
            }
            // Normals are turned by the joint matrix itself (no inverse transpose) and back faces
            // are culled: a joint matrix must be a rotation with a uniform scale. (`pose_bounds` needs
            // no such rule: it carries a box through any matrix.)
            if let Some(why) = not_similarity(m) {
                return Err(format!(
                    "joint {k} ({why}; give the bones and their clips uniform scales only)"
                ));
            }
            for r in 0..3 {
                texels.push([m.x_axis[r], m.y_axis[r], m.z_axis[r], m.w_axis[r]]);
            }
        }
        Ok(())
    };
    push_row(&local, &mut texels)?;
    for (clip, baked) in source.clips.iter().zip(&clips) {
        for i in 0..=baked.frames {
            let t = if i == baked.frames {
                baked.duration
            } else {
                (i as f32 / BAKE_FPS as f32).min(baked.duration)
            };
            local.copy_from_slice(&source.rest);
            for ch in &clip.channels {
                ch.apply(t, &mut local[ch.node]);
            }
            push_row(&local, &mut texels)?;
        }
    }
    Ok(BakedAnimation {
        joints: n as u32,
        clips,
        texels,
    })
}

/// Why `m` is not a rotation with a uniform scale (and a translation), if it is not: a mirror, a
/// non-uniform scale or a shear, with the same 1e-3 tolerance as the loader's part transforms.
fn not_similarity(m: Mat4) -> Option<&'static str> {
    let l = glam::Mat3::from_mat4(m);
    let len = [l.x_axis.length(), l.y_axis.length(), l.z_axis.length()];
    let (lo, hi) = (
        len[0].min(len[1]).min(len[2]),
        len[0].max(len[1]).max(len[2]),
    );
    if l.determinant() <= 0.0 {
        return Some("a mirrored or degenerate matrix");
    }
    if hi - lo > 1e-3 * hi {
        return Some("a non-uniform scale");
    }
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        if (l.col(a).dot(l.col(b)) / (len[a] * len[b])).abs() > 1e-3 {
            return Some("a shear");
        }
    }
    None
}

/// The transform of `node` to the scene, memoised in `global`; a cycle is an error.
fn global_of(
    node: usize,
    parents: &[Option<usize>],
    local: &[Trs],
    global: &mut [Option<Mat4>],
) -> Result<Mat4, String> {
    let mut chain = Vec::new();
    let mut at = Some(node);
    while let Some(n) = at {
        if global[n].is_some() {
            break;
        }
        if chain.len() > parents.len() {
            return Err("a cycle in the node hierarchy".into());
        }
        chain.push(n);
        at = parents[n];
    }
    let mut m = at.and_then(|n| global[n]).unwrap_or(Mat4::IDENTITY);
    for &n in chain.iter().rev() {
        m *= local[n].matrix();
        global[n] = Some(m);
    }
    Ok(m)
}

/// Gives instances their clip and time (render side only). The time comes from the caller's clock
/// (wall-clock or render time since the clip started); nothing here touches the simulation.
/// A cross-fade between two clips is not done (WP11.7e-1): a clip change is a cut.
pub struct Animator;

impl Animator {
    /// The instance data for `clip` of `baked` at `seconds` since the clip started: looping wraps
    /// around the clip, otherwise it ends and holds on the clip's last key. An unknown clip is the
    /// rest pose.
    pub fn pose(baked: &BakedAnimation, clip: usize, seconds: f64, looping: bool) -> AnimInstance {
        let Some(c) = baked.clips.get(clip) else {
            return AnimInstance::REST;
        };
        let frames = f64::from(c.frames);
        let at = seconds.max(0.0) * f64::from(BAKE_FPS);
        let pos = if looping {
            at.rem_euclid(frames)
        } else {
            at.min(frames)
        };
        // A looping position that rounds up to `frames` in f32 shows the last row, which is the
        // first one again for a loop: never past the clip.
        let pos = (pos as f32).min(c.frames as f32);
        AnimInstance {
            start: c.start,
            frames: c.frames,
            pos: pos.max(0.0),
            tone: 0.0,
        }
    }
}

#[cfg(test)]
mod tests;
