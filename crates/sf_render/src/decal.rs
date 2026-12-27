//! Ground decals (WP11.11e, `docs/rules/decal_look.md`): structure aprons, scorch marks, craters and
//! vehicle tracks laid on the terrain. Presentation only: nothing here reads or changes the simulation.
//!
//! The [`DecalBook`] holds what there is to draw: the aprons of the structures standing now, a ring of
//! scorch marks and craters, and a ring of track segments. Both rings have a **fixed capacity**
//! (`assets/config/decal_look.ron`) and overwrite their oldest entry when full ([`Ring`]); an entry fades
//! over the end of its lifetime ([`fade`]). [`DecalBook::build`] turns the live ones into
//! [`DecalInstance`]s, which the renderer draws in **one** instanced call (`assets/shaders/decal.wgsl`)
//! in the scene pass after the terrain and before the contact shadows and the models, lit, sun-shadowed
//! and fogged like the terrain, at the renderer's sample count.
//!
//! Times are seconds of game time (the animation clock), given by the caller: the book has no clock.

pub mod atlas;

use std::collections::BTreeMap;

use sf_data::decal_look::DecalLook;

pub use atlas::{AtlasEntry, CraterClass, CraterRelief, DecalAtlas, DecalKind};

use crate::frustum::{Aabb, Frustum};
use crate::ground::Ground;

/// The decal shader (WP11.11e).
pub const DECAL_SHADER: &str = include_str!("../../../assets/shaders/decal.wgsl");

/// The 3 x 3 lattice points of a decal in the order the shader reads its heights: `[along, across]`
/// in units of the half extents, `across` the slower index.
pub const LATTICE: [[f32; 2]; 9] = [
    [-1.0, -1.0],
    [0.0, -1.0],
    [1.0, -1.0],
    [-1.0, 0.0],
    [0.0, 0.0],
    [1.0, 0.0],
    [-1.0, 1.0],
    [0.0, 1.0],
    [1.0, 1.0],
];

/// The indices of the quad's 8 triangles over its 9 lattice vertices.
pub const INDICES: [u16; 24] = [
    0, 1, 4, 0, 4, 3, 1, 2, 5, 1, 5, 4, 3, 4, 7, 3, 7, 6, 4, 5, 8, 4, 8, 7,
];

/// `shape[3]` of a relief crater (a repeat is over 0).
pub const RELIEF_MARK: f32 = -1.0;

/// One decal as the shader reads it: six `vec4` (the layout is at the top of `decal.wgsl`; a test pins
/// the size).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DecalInstance {
    /// The middle of the quad (lifted over the ground), and the opacity.
    pub centre: [f32; 4],
    /// Half along, half across (metres), the angle (radians), the repeats along (0 = none, -1 = a relief crater).
    pub shape: [f32; 4],
    /// The atlas rectangle `u0 v0 u1 v1`.
    pub uv: [f32; 4],
    /// The ground at the 3 x 3 lattice points relative to `centre.y` ([`LATTICE`] order), and the phase of
    /// the repeat in `ground[2][1]`.
    pub ground: [[f32; 4]; 3],
}

/// A fixed-capacity ring: when it is full a push overwrites the oldest entry. Iterates oldest first.
#[derive(Clone, Debug)]
pub struct Ring<T> {
    items: Vec<T>,
    /// The index of the oldest entry once the ring is full (0 before).
    head: usize,
    capacity: usize,
}

impl<T> Ring<T> {
    pub fn new(capacity: usize) -> Ring<T> {
        let capacity = capacity.max(1);
        Ring {
            items: Vec::with_capacity(capacity),
            head: 0,
            capacity,
        }
    }

    /// Adds `item`; returns whether it overwrote the oldest entry.
    pub fn push(&mut self, item: T) -> bool {
        if self.items.len() < self.capacity {
            self.items.push(item);
            false
        } else {
            self.items[self.head] = item;
            self.head = (self.head + 1) % self.capacity;
            true
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.head = 0;
    }

    /// Makes the oldest entry that `is_it` accepts the newest one, and gives it to change.
    pub fn renew(&mut self, is_it: impl FnMut(&T) -> bool) -> Option<&mut T> {
        let at = self.iter().position(is_it)?;
        self.items.rotate_left(self.head);
        self.head = 0;
        self.items[at..].rotate_left(1);
        self.items.last_mut()
    }

    /// The entries, oldest first.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.items[self.head..]
            .iter()
            .chain(self.items[..self.head].iter())
    }
}

/// How much of its opacity an entry of age `age_s` keeps: 1 until the last `fade_s` of its lifetime, then
/// linear to 0 at `lifetime_s`, and 0 after. An age below 0 (a clock that went back) is a new entry.
pub fn fade(age_s: f32, lifetime_s: f32, fade_s: f32) -> f32 {
    if age_s >= lifetime_s {
        return 0.0;
    }
    let start = lifetime_s - fade_s;
    if age_s <= start {
        1.0
    } else {
        (lifetime_s - age_s) / fade_s
    }
}

/// WP11.11t: the share of a track piece's or a mark's opacity at the camera's `zoom` (0 nearest, 1 farthest): 1 up
/// to `far_at - fade_band`, falling linearly to 0 at `far_at`, 0 past it. `far_at` 1 never cuts (the list of before,
/// bit for bit).
pub fn zoom_fade(far_at: f32, fade_band: f32, zoom: f32) -> f32 {
    if far_at >= 1.0 {
        return 1.0;
    }
    ((far_at - zoom) / fade_band).clamp(0.0, 1.0)
}

/// The size of the scorch mark of a body `body_m` long, or `None` when the body is too small.
pub fn scorch_size(look: &DecalLook, body_m: f32) -> Option<f32> {
    let s = look.scorch;
    (body_m.is_finite() && body_m >= s.min_body_m)
        .then(|| (body_m * s.size_factor).clamp(s.min_m, s.max_m))
}

/// The size of the scorch mark under a vehicle wreck: as [`scorch_size`] with `wreck_size_factor` (WP11.12n-7).
pub fn wreck_scorch_size(look: &DecalLook, body_m: f32) -> Option<f32> {
    let s = look.scorch;
    (body_m.is_finite() && body_m >= s.min_body_m)
        .then(|| (body_m * s.wreck_size_factor).clamp(s.min_m, s.max_m))
}

/// The size of the crater of a splash of radius `splash_m`, or `None` when the splash is too small.
pub fn crater_size(look: &DecalLook, splash_m: f32) -> Option<f32> {
    let c = look.crater;
    (splash_m.is_finite() && splash_m >= c.min_splash_m)
        .then(|| (splash_m * c.size_factor).clamp(c.min_m, c.max_m))
}

/// A hash of one number to another, for choosing a variant and an angle; the same input gives the same
/// output on every machine.
pub fn mix_bits(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// The terrain height at the 3 x 3 lattice points of a decal centred at `centre`, with half extents
/// `half`, turned by `angle`: the height at the middle (absolute), and the others relative to it, kept
/// within [`crate::shadow::MAX_SLOPE`] of their distance (a cliff edge does not stand the decal up). A decal
/// on a bridge lies flat to the edge ([`Ground::height_beside`]). A
/// height that is not finite counts as flat.
pub fn sample_lattice(
    ground: &dyn Ground,
    centre: [f32; 2],
    half: [f32; 2],
    angle: f32,
) -> (f32, [f32; 9]) {
    let (s, c) = angle.sin_cos();
    let from = (f64::from(centre[0]), f64::from(centre[1]));
    let at = |p: [f32; 2]| {
        let (along, across) = (p[0] * half[0], p[1] * half[1]);
        let (x, z) = (
            centre[0] + c * along - s * across,
            centre[1] + s * along + c * across,
        );
        ground.height_beside(f64::from(x), f64::from(z), from) as f32
    };
    let heights = LATTICE.map(at);
    let base = if heights[4].is_finite() {
        heights[4]
    } else {
        0.0
    };
    let mut rel = [0.0f32; 9];
    for ((o, p), h) in rel.iter_mut().zip(LATTICE).zip(heights) {
        let reach = (p[0] * half[0]).hypot(p[1] * half[1]) * crate::shadow::MAX_SLOPE;
        let d = h - base;
        *o = if d.is_finite() {
            d.clamp(-reach, reach)
        } else {
            0.0
        };
    }
    (base, rel)
}

/// A scorch mark or a crater.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub kind: DecalKind,
    pub pos: [f32; 2],
    /// Metres across.
    pub size: f32,
    pub angle: f32,
    /// The atlas entry; of a relief crater the picture of [`CraterRelief`], twice, plus 1 when mirrored.
    pub entry: u32,
    /// A crater with relief (WP11.20c); `size` is that of the whole picture.
    pub relief: bool,
    /// Game time it was made, seconds.
    pub born: f64,
    pub base_y: f32,
    pub rel: [f32; 9],
}

/// One piece of a vehicle's track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub pos: [f32; 2],
    pub angle: f32,
    pub born: f64,
    /// Repeats of the track strip before this piece, `fract` is used.
    pub phase: f32,
    pub base_y: f32,
    pub rel: [f32; 9],
}

/// Where a vehicle was last given a piece of track, and how far its line is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Trail {
    last: [f32; 2],
    /// Metres of track laid since the line began (the phase of the next piece).
    laid: f32,
}

/// The pad under one structure.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ApronDecal {
    centre: [f32; 2],
    half: [f32; 2],
    entry: u32,
    base_y: f32,
    rel: [f32; 9],
    touched: bool,
}

/// What the book holds and has dropped, for the F1 panel and the tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BookStats {
    pub aprons: u32,
    pub marks: u32,
    pub segments: u32,
    /// Marks and segments that overwrote an older one since the book was made.
    pub marks_overwritten: u64,
    pub segments_overwritten: u64,
    /// Decals the last [`DecalBook::build`] gave out (live, in view).
    pub drawn: u32,
}

/// Everything the ground decals draw, and the rules that make them.
pub struct DecalBook {
    look: DecalLook,
    atlas: Vec<AtlasEntry>,
    uv: Vec<[f32; 4]>,
    /// Entry indices per kind, in file order.
    by_kind: [Vec<u32>; 4],
    marks: Ring<Mark>,
    tracks: Ring<Segment>,
    trails: Vec<Option<Trail>>,
    aprons: BTreeMap<u64, ApronDecal>,
    instances: Vec<DecalInstance>,
    counter: u32,
    stats: BookStats,
    /// The camera's zoom of [`DecalBook::set_zoom`].
    zoom: f32,
    /// The relief craters: the rectangles of every picture and of its mirror image, and the pictures of each class.
    relief_uv: Vec<[f32; 4]>,
    relief_of: [Vec<u32>; 3],
    /// Half a relief picture's side over the radius of its rim.
    spread: f32,
    /// The game time of the last build.
    now: f64,
}

fn kind_slot(kind: DecalKind) -> usize {
    match kind {
        DecalKind::Apron => 0,
        DecalKind::Scorch => 1,
        DecalKind::Crater => 2,
        DecalKind::Track => 3,
    }
}

impl DecalBook {
    /// An empty book with the rings of `look`'s capacities, for `atlas` (which must pass
    /// [`DecalAtlas::check`]: every kind has an entry).
    pub fn new(look: &DecalLook, atlas: &DecalAtlas) -> DecalBook {
        let mut by_kind: [Vec<u32>; 4] = Default::default();
        for kind in DecalKind::ALL {
            by_kind[kind_slot(kind)] = atlas.of_kind(kind).map(|i| i as u32).collect();
        }
        let craters = atlas.craters.as_ref().filter(|_| look.relief.enabled);
        let class = |c: CraterClass| {
            let all = craters.iter().flat_map(|r| r.entries.iter().enumerate());
            all.filter(|(_, e)| e.0 == c)
                .map(|(i, _)| i as u32)
                .collect()
        };
        DecalBook {
            relief_uv: craters
                .iter()
                .flat_map(|r| (0..2 * r.entries.len()).map(|i| r.uv_rect(i / 2, i % 2 == 1)))
                .collect(),
            relief_of: [CraterClass::Small, CraterClass::Medium, CraterClass::Large].map(class),
            spread: craters.map_or(1.0, |r| r.spread),
            now: 0.0,
            look: look.clone(),
            atlas: atlas.entries.clone(),
            uv: (0..atlas.entries.len()).map(|i| atlas.uv_rect(i)).collect(),
            by_kind,
            marks: Ring::new(look.marks.capacity as usize),
            tracks: Ring::new(look.tracks.capacity as usize),
            trails: Vec::new(),
            aprons: BTreeMap::new(),
            instances: Vec::new(),
            counter: 0,
            stats: BookStats::default(),
            zoom: 0.0,
        }
    }

    pub fn look(&self) -> &DecalLook {
        &self.look
    }

    pub fn stats(&self) -> BookStats {
        BookStats {
            aprons: self.aprons.len() as u32,
            marks: self.marks.len() as u32,
            segments: self.tracks.len() as u32,
            ..self.stats
        }
    }

    pub fn marks(&self) -> &Ring<Mark> {
        &self.marks
    }

    pub fn tracks(&self) -> &Ring<Segment> {
        &self.tracks
    }

    /// Forgets every decal (a new map, a jump in a replay).
    pub fn clear(&mut self) {
        self.marks.clear();
        self.tracks.clear();
        self.trails.clear();
        self.aprons.clear();
        self.instances.clear();
    }

    fn pick(&self, kind: DecalKind, seed: u32) -> u32 {
        let list = &self.by_kind[kind_slot(kind)];
        list[mix_bits(seed) as usize % list.len()]
    }

    /// Lays a scorch mark of `size` metres across at `pos` (metres, `[x, z]`) at game time `now`.
    pub fn add_scorch(&mut self, pos: [f32; 2], size: f32, now: f64, ground: &dyn Ground) {
        self.add_mark(DecalKind::Scorch, pos, size, now, ground);
    }

    /// Digs a crater of `size` metres across at `pos` at game time `now`: with relief when the atlas has it, and then
    /// one that falls into an older one deepens that, and one on water or a bridge ([`Ground::can_dig`]) leaves nothing.
    pub fn add_crater(&mut self, pos: [f32; 2], size: f32, now: f64, ground: &dyn Ground) {
        if self.relief_uv.is_empty() {
            self.add_mark(DecalKind::Crater, pos, size, now, ground);
        } else {
            self.dig(pos, size, now, ground);
        }
    }

    fn dig(&mut self, pos: [f32; 2], size: f32, now: f64, ground: &dyn Ground) {
        if !self.look.enabled
            || !size.is_finite()
            || size <= 0.0
            || !pos.iter().all(|v| v.is_finite())
            || !ground.can_dig(f64::from(pos[0]), f64::from(pos[1]))
        {
            return;
        }
        let r = self.look.relief;
        let lifetime = self.look.crater.lifetime_s;
        self.counter = self.counter.wrapping_add(1);
        let seed = self.counter ^ (pos[0].to_bits().rotate_left(7)) ^ pos[1].to_bits();
        // -1 to 1 and 0 to 1, each from a hash of its own.
        let part = |salt: u32| mix_bits(seed ^ salt) as f32 / u32::MAX as f32;
        let rim =
            (size * r.rim_share * (1.0 + r.vary * (2.0 * part(0x2f1d) - 1.0))).min(r.max_rim_m);
        let spread = self.spread;
        // Renewed it is the newest of the ring too, so that it is not the next to drop out.
        let old = self.marks.renew(|m| {
            let (dx, dz) = (m.pos[0] - pos[0], m.pos[1] - pos[1]);
            m.relief
                && ((now - m.born) as f32) < lifetime
                && dx.hypot(dz) < r.merge * 0.5 * m.size / spread
        });
        if let Some(m) = old {
            let wider = (m.size / spread * r.grow).max(rim).min(r.max_rim_m);
            m.size = wider * spread;
            m.born = now;
            (m.base_y, m.rel) = sample_lattice(ground, m.pos, [m.size * 0.5; 2], m.angle);
            return;
        }
        let class = usize::from(size >= r.medium_m) + usize::from(size >= r.large_m);
        let list = &self.relief_of[class];
        let picture = list[mix_bits(seed) as usize % list.len()];
        let side = rim * spread;
        let angle = part(0x51ed) * std::f32::consts::TAU;
        let (base_y, rel) = sample_lattice(ground, pos, [side * 0.5; 2], angle);
        let mark = Mark {
            kind: DecalKind::Crater,
            pos,
            size: side,
            angle,
            entry: 2 * picture + (mix_bits(seed ^ 0x77a3) & 1),
            relief: true,
            born: now,
            base_y,
            rel,
        };
        if self.marks.push(mark) {
            self.stats.marks_overwritten += 1;
        }
    }

    /// The relief craters that lay there at the last [`DecalBook::build`]: the middle and how far round it no
    /// grass stands, metres. None while the craters are flat.
    pub fn bare_discs(&self) -> impl Iterator<Item = ([f32; 2], f32)> + '_ {
        let bare = self.look.relief.bare * 0.5 / self.spread;
        self.marks
            .iter()
            .filter(|m| m.relief && ((self.now - m.born) as f32) < self.look.crater.lifetime_s)
            .map(move |m| (m.pos, m.size * bare))
    }

    fn add_mark(&mut self, kind: DecalKind, pos: [f32; 2], size: f32, now: f64, g: &dyn Ground) {
        if !self.look.enabled
            || !size.is_finite()
            || size <= 0.0
            || !pos.iter().all(|v| v.is_finite())
        {
            return;
        }
        self.counter = self.counter.wrapping_add(1);
        let seed = self.counter ^ (pos[0].to_bits().rotate_left(7)) ^ pos[1].to_bits();
        let angle = (mix_bits(seed ^ 0x51ed) as f32 / u32::MAX as f32) * std::f32::consts::TAU;
        let half = [size * 0.5; 2];
        let (base_y, rel) = sample_lattice(g, pos, half, angle);
        let mark = Mark {
            kind,
            pos,
            size,
            angle,
            entry: self.pick(kind, seed),
            relief: false,
            born: now,
            base_y,
            rel,
        };
        if self.marks.push(mark) {
            self.stats.marks_overwritten += 1;
        }
    }

    /// Starts a round of [`DecalBook::apron`] calls: the aprons not given before the matching
    /// [`DecalBook::end_aprons`] are dropped.
    pub fn begin_aprons(&mut self) {
        for a in self.aprons.values_mut() {
            a.touched = false;
        }
    }

    /// The pad under the structure `key`: centred at `centre`, `half` metres each way (`[x, z]`). A pad
    /// that is given again unchanged is kept as it is (its ground is sampled once).
    pub fn apron(&mut self, key: u64, centre: [f32; 2], half: [f32; 2], ground: &dyn Ground) {
        if !self.look.enabled {
            return;
        }
        if let Some(a) = self.aprons.get_mut(&key)
            && a.centre == centre
            && a.half == half
        {
            a.touched = true;
            return;
        }
        let (base_y, rel) = sample_lattice(ground, centre, half, 0.0);
        let entry = self.pick(DecalKind::Apron, key as u32 ^ (key >> 32) as u32);
        self.aprons.insert(
            key,
            ApronDecal {
                centre,
                half,
                entry,
                base_y,
                rel,
                touched: true,
            },
        );
    }

    /// Ends the round: pads of structures that are gone (or are not seen any more) go.
    pub fn end_aprons(&mut self) {
        self.aprons.retain(|_, a| a.touched);
    }

    /// The vehicle `key` is at `at` (metres, `[x, z]`) at game time `now`: lays the pieces of track from
    /// where it last got one. A first sight, or a jump of more than `max_gap_m`, starts a new line.
    pub fn follow(&mut self, key: u32, at: [f32; 2], now: f64, ground: &dyn Ground) {
        if !self.look.enabled || !at.iter().all(|v| v.is_finite()) {
            return;
        }
        let t = self.look.tracks;
        let slot = key as usize;
        if self.trails.len() <= slot {
            self.trails.resize(slot + 1, None);
        }
        let Some(mut trail) = self.trails[slot] else {
            self.trails[slot] = Some(Trail {
                last: at,
                laid: 0.0,
            });
            return;
        };
        let (dx, dz) = (at[0] - trail.last[0], at[1] - trail.last[1]);
        let d = dx.hypot(dz);
        if d > t.max_gap_m {
            self.trails[slot] = Some(Trail {
                last: at,
                laid: 0.0,
            });
            return;
        }
        if d < t.segment_m {
            return;
        }
        let (ux, uz) = (dx / d, dz / d);
        let angle = uz.atan2(ux);
        let tile = self.tile_len();
        let pieces = (d / t.segment_m).floor() as u32;
        for k in 0..pieces {
            let along = (k as f32 + 0.5) * t.segment_m;
            let pos = [trail.last[0] + ux * along, trail.last[1] + uz * along];
            let (base_y, rel) =
                sample_lattice(ground, pos, [t.segment_m * 0.5, t.width_m * 0.5], angle);
            let seg = Segment {
                pos,
                angle,
                born: now,
                phase: (trail.laid / tile).fract(),
                base_y,
                rel,
            };
            if self.tracks.push(seg) {
                self.stats.segments_overwritten += 1;
            }
            trail.laid += t.segment_m;
        }
        let used = pieces as f32 * t.segment_m;
        trail.last = [trail.last[0] + ux * used, trail.last[1] + uz * used];
        self.trails[slot] = Some(trail);
    }

    /// Forgets where the vehicle `key` was (it died or went out of sight): its next sight starts a line.
    pub fn forget(&mut self, key: u32) {
        if let Some(t) = self.trails.get_mut(key as usize) {
            *t = None;
        }
    }

    /// The length of one repeat of the track strip along the ground, metres: the drawn width times the
    /// strip's aspect.
    pub fn tile_len(&self) -> f32 {
        let i = self.by_kind[kind_slot(DecalKind::Track)][0] as usize;
        let [w, h] = self.atlas[i].world_mm;
        self.look.tracks.width_m * h as f32 / w as f32
    }

    /// The camera's zoom (0 nearest, 1 farthest) the next [`DecalBook::build`] cuts the tracks and marks at
    /// (`tracks.far_at`, `marks.far_at`, WP11.11t). 0 until set: nothing is cut.
    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom;
    }

    /// The live decals at game time `now`: aprons, then tracks, then scorch marks and craters (oldest
    /// first, so a newer one lies over an older one). With `cull`, those outside the view are left out.
    /// Valid until the next call.
    pub fn build(&mut self, now: f64, cull: Option<&Frustum>) -> &[DecalInstance] {
        self.instances.clear();
        self.now = now;
        if !self.look.enabled {
            self.stats.drawn = 0;
            return &self.instances;
        }
        let look = self.look.clone();
        let tile = self.tile_len();
        let (lift, lift_per_m) = (look.lift, look.lift_per_m);
        let mut out = std::mem::take(&mut self.instances);
        let mut push = |centre: [f32; 2],
                        base_y: f32,
                        rel: &[f32; 9],
                        half: [f32; 2],
                        angle: f32,
                        repeat: f32,
                        phase: f32,
                        opacity: f32,
                        uv: [f32; 4]| {
            if opacity <= 0.0 {
                return;
            }
            if let Some(f) = cull {
                let r = half[0].hypot(half[1]);
                let reach = rel.iter().fold(0.0f32, |m, v| m.max(v.abs())) + 1.0;
                let aabb = Aabb::new(
                    glam::Vec3::new(centre[0] - r, base_y - reach, centre[1] - r),
                    glam::Vec3::new(centre[0] + r, base_y + reach, centre[1] + r),
                );
                if !f.intersects(&aabb) {
                    return;
                }
            }
            out.push(DecalInstance {
                centre: [
                    centre[0],
                    base_y + lift + lift_per_m * 2.0 * half[0].max(half[1]),
                    centre[1],
                    opacity,
                ],
                shape: [half[0], half[1], angle, repeat],
                uv,
                ground: [
                    [rel[0], rel[1], rel[2], rel[3]],
                    [rel[4], rel[5], rel[6], rel[7]],
                    [rel[8], phase, 0.0, 0.0],
                ],
            });
        };
        for a in self.aprons.values() {
            push(
                a.centre,
                a.base_y,
                &a.rel,
                a.half,
                0.0,
                0.0,
                0.0,
                look.apron.opacity,
                self.uv[a.entry as usize],
            );
        }
        let track_uv = self.uv[self.by_kind[kind_slot(DecalKind::Track)][0] as usize];
        let t = look.tracks;
        let track_zoom = zoom_fade(t.far_at, t.fade_band, self.zoom);
        let mark_zoom = zoom_fade(look.marks.far_at, look.marks.fade_band, self.zoom);
        // Past `far_at` the ring is not walked at all.
        let tracks = if track_zoom > 0.0 {
            self.tracks.len()
        } else {
            0
        };
        for s in self.tracks.iter().take(tracks) {
            let k = track_zoom * fade(((now - s.born) as f32).max(0.0), t.lifetime_s, t.fade_s);
            push(
                s.pos,
                s.base_y,
                &s.rel,
                [t.segment_m * 0.5, t.width_m * 0.5],
                s.angle,
                t.segment_m / tile,
                s.phase,
                t.opacity * k,
                track_uv,
            );
        }
        let marks = if mark_zoom > 0.0 { self.marks.len() } else { 0 };
        // The holes with relief lie over every burnt patch: a flat patch on one would fill it in.
        let flat = self.marks.iter().take(marks).filter(|m| !m.relief);
        let holes = self.marks.iter().take(marks).filter(|m| m.relief);
        for m in flat.chain(holes) {
            let (opacity, lifetime, fade_s) = match m.kind {
                DecalKind::Crater => (
                    look.crater.opacity,
                    look.crater.lifetime_s,
                    look.crater.fade_s,
                ),
                _ => (
                    look.scorch.opacity,
                    look.scorch.lifetime_s,
                    look.scorch.fade_s,
                ),
            };
            let k = mark_zoom * fade(((now - m.born) as f32).max(0.0), lifetime, fade_s);
            push(
                m.pos,
                m.base_y,
                &m.rel,
                [m.size * 0.5; 2],
                m.angle,
                if m.relief { RELIEF_MARK } else { 0.0 },
                0.0,
                opacity * k,
                if m.relief {
                    self.relief_uv[m.entry as usize]
                } else {
                    self.uv[m.entry as usize]
                },
            );
        }
        self.stats.drawn = out.len() as u32;
        self.instances = out;
        &self.instances
    }
}

const DECAL_ATTRS: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
    0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4
];

/// How the relief craters are drawn, as `decal.wgsl` `ReliefParams` reads it. Colours are linear.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ReliefParams {
    /// The earth from under grass, and the factor on the colour of bare ground.
    pub soil: [f32; 4],
    pub road: [f32; 4],
    pub rock: [f32; 4],
    pub ore: [f32; 4],
    /// The height byte of the ground, the range of the byte in half sides, the slope, the parallax.
    pub shape: [f32; 4],
    /// The colour factor of the bottom and of the rim, the grain, the fray.
    pub tone: [f32; 4],
    /// The shadow of the rim, the sky light lost, and the depth and height at which the tones are whole (half sides).
    pub shade: [f32; 4],
    /// From where the thrown earth thins (half sides), how much colour the soil loses in warm light.
    pub edge: [f32; 4],
}

impl ReliefParams {
    pub fn new(r: &CraterRelief) -> ReliefParams {
        let l = &r.look;
        let c = |c: sf_data::decal_look::Rgb, w: f32| {
            let [x, y, z] = [c.0, c.1, c.2].map(crate::texture::to_linear);
            [x, y, z, w]
        };
        ReliefParams {
            soil: c(l.soil, l.own),
            road: c(l.road, 0.0),
            rock: c(l.rock, 0.0),
            ore: c(l.ore, 0.0),
            shape: [
                r.low / (r.low + r.high),
                r.low + r.high,
                l.normal,
                l.parallax,
            ],
            tone: [l.bowl, l.rim, l.grain, l.fray],
            shade: [l.shadow, l.occlusion, r.low * 0.7, r.high * 0.5],
            edge: [l.fringe.0 / r.spread, l.warm_grey, 0.0, 0.0],
        }
    }
}

/// The bind group layout of the atlas (group 2): the picture and its sampler, the relief of the craters and how it is
/// drawn.
pub(crate) fn atlas_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("decal atlas layout"),
        entries: &[
            entry(
                0,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                1,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            entry(
                2,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                3,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
        ],
    })
}

/// A texture of `format` with the levels `chain`.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    chain: &[crate::texture::MipLevel],
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: chain[0].width,
            height: chain[0].height,
            depth_or_array_layers: 1,
        },
        mip_level_count: chain.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (level, mip) in chain.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &mip.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(mip.width * 4),
                rows_per_image: Some(mip.height),
            },
            wgpu::Extent3d {
                width: mip.width,
                height: mip.height,
                depth_or_array_layers: 1,
            },
        );
    }
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// The atlas on the GPU: its mip chain and the bind group.
pub(crate) fn atlas_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    atlas: &DecalAtlas,
) -> Result<wgpu::BindGroup, String> {
    let base =
        crate::texture::BaseTexture::from_rgba(atlas.width, atlas.height, atlas.rgba.clone())
            .map_err(|e| e.to_string())?;
    let chain = base.mip_chain();
    let view = upload(
        device,
        queue,
        "decal atlas",
        &chain,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );
    // Without relief a texel nobody reads.
    let (craters, params) = match &atlas.craters {
        Some(r) => (
            crate::terrain_splat::rgba8_linear_mips(r.width, r.height, &r.rgba),
            ReliefParams::new(r),
        ),
        None => (
            crate::terrain_splat::rgba8_linear_mips(1, 1, &[128, 128, 128, 0]),
            ReliefParams::default(),
        ),
    };
    let relief = upload(
        device,
        queue,
        "crater relief",
        &craters,
        wgpu::TextureFormat::Rgba8Unorm,
    );
    use wgpu::util::DeviceExt;
    let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("crater relief params"),
        contents: bytemuck::bytes_of(&params),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("decal atlas sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    Ok(device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("decal atlas bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&relief),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: params.as_entire_binding(),
            },
        ],
    }))
}

/// The decal pipeline: instance data and the shared index list, straight alpha blending, depth tested
/// against the terrain but not written, no culling, a small depth bias towards the camera so a decal on
/// the ground does not fight with it.
pub(crate) fn build_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    wgsl: &str,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    samples: u32,
) -> Result<wgpu::RenderPipeline, String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("decal.wgsl"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("decal pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<DecalInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &DECAL_ATTRS,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState {
                constant: -2,
                slope_scale: -1.0,
                clamp: 0.0,
            },
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[
                Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                }),
                crate::haze_mask::untouched_target(),
            ],
        }),
        multiview_mask: None,
        cache: None,
    });
    match pollster::block_on(scope.pop()) {
        Some(e) => Err(e.to_string()),
        None => Ok(pipeline),
    }
}

#[cfg(test)]
mod tests;
