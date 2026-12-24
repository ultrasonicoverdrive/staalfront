//! What use does to the ground (WP11.18c2, `docs/rules/terrain.md` "Ground in use"): the writer of the renderer's wear map.
//! Presentation only: it reads the snapshot and nothing goes back.
//!
//! | What | From | Rule |
//! |---|---|---|
//! | Skirt | a structure's footprint (`SimSnapshot::plinths`) | trodden ground round it with a ragged rim, longest towards the nearest road or, without one, the nearest structure of the same owner |
//! | Path | the structures of one owner | the shortest net that joins them, no stretch over `path.max_m`; from a refinery also to the nearest ore the player has explored |
//! | Traffic | a unit that drives or walks | a soft disc for every `traffic.step_m`, by its movement class |
//!
//! What the local player does not see writes nothing, so worn ground gives nothing away; what was written stays, as ground
//! remembers. Nothing wears further than `cap`, which lies under the wear that makes mud. It is not saved: after a load
//! the skirts and paths come back, the traffic does not.

use std::collections::BTreeSet;

use sf_data::decal_look::Wear;
use sf_data::map::Map;
use sf_data::terrain::TerrainTypes;
use sf_data::units::{BuildingFunction, UnitDefs};
use sf_math::render_bridge::{METRES_PER_CELL, vec2_cells_to_metres};
use sf_render::wear::value_noise;
use sf_sim::{EntityId, PlayerId, Visibility};

use crate::sim_snapshot::SimSnapshot;

/// Side of the squares the map is uploaded in, metres (one texel each).
const TILE: u32 = 32;
/// What a texel costs on its way to the GPU: the wear and the slow noise beside it.
const TEXEL_BYTES: u32 = 2;

/// A structure the player has seen, in metres.
#[derive(Clone, Copy, Debug)]
struct Site {
    id: EntityId,
    owner: PlayerId,
    refinery: bool,
    min: [f32; 2],
    max: [f32; 2],
}

impl Site {
    fn middle(&self) -> [f32; 2] {
        [
            (self.min[0] + self.max[0]) * 0.5,
            (self.min[1] + self.max[1]) * 0.5,
        ]
    }
}

fn key(id: EntityId) -> u64 {
    u64::from(id.index()) | u64::from(id.generation()) << 32
}

fn apart(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The worn ground of one game.
pub struct WearFeed {
    look: Wear,
    /// Wear of one disc by kind number, 0 for what leaves none.
    by_kind: Vec<f32>,
    refineries: Vec<u16>,
    /// Texels, one a metre.
    width: u32,
    height: u32,
    wear: Vec<f32>,
    /// The middles of the road cells, metres.
    roads: Vec<[f32; 2]>,
    /// The structures that have their skirt and paths, in the order they were seen, and their keys.
    sites: Vec<Site>,
    known: BTreeSet<u64>,
    /// Where every unit left its last disc, by slot.
    last: Vec<Option<(EntityId, [f32; 2])>>,
    tick: Option<u64>,
    /// The squares that changed since they were uploaded, and where the next frame starts looking.
    dirty: Vec<bool>,
    next: usize,
}

impl WearFeed {
    pub fn new(look: &Wear, defs: &UnitDefs) -> WearFeed {
        let classes = &defs.classes().movement_classes;
        let t = look.traffic;
        let mut by_kind = Vec::new();
        for u in defs.sim_units() {
            let class = u
                .movement_class
                .and_then(|m| classes.iter().find(|c| c.kind == m));
            let wear = match class.map(|c| c.name.as_str()) {
                Some("tracked") => t.tracked,
                Some("wheeled") => t.wheeled,
                Some("foot") => t.foot,
                // What floats, hovers or flies does not touch the ground.
                _ => 0.0,
            };
            let at = usize::from(u.kind);
            if by_kind.len() <= at {
                by_kind.resize(at + 1, 0.0);
            }
            by_kind[at] = wear;
        }
        let refineries = defs
            .sim_buildings()
            .iter()
            .filter(|b| b.function == BuildingFunction::HarvesterDock)
            .map(|b| b.kind)
            .collect();
        WearFeed {
            look: *look,
            by_kind,
            refineries,
            width: 0,
            height: 0,
            wear: Vec::new(),
            roads: Vec::new(),
            sites: Vec::new(),
            known: BTreeSet::new(),
            last: Vec::new(),
            tick: None,
            dirty: Vec::new(),
            next: 0,
        }
    }

    /// A new game on `map`: fresh ground.
    pub fn start(&mut self, map: &Map) {
        (self.width, self.height) = (map.width(), map.height());
        self.wear = vec![0.0; (self.width * self.height) as usize];
        self.dirty = vec![false; (self.tiles_across() * self.height.div_ceil(TILE)) as usize];
        self.next = 0;
        self.sites.clear();
        self.known.clear();
        self.last.clear();
        self.tick = None;
        self.roads.clear();
        if let Some((layer, road)) = map.terrain().zip(TerrainTypes::embedded().id_of("road")) {
            let cells = (0..layer.height()).flat_map(|y| (0..layer.width()).map(move |x| (x, y)));
            self.roads.extend(
                cells
                    .filter(|&(x, y)| layer.get(x, y) == Some(road))
                    .map(|(x, y)| [x, y].map(|v| (v as f32 + 0.5) * METRES_PER_CELL)),
            );
        }
    }

    /// The renderer made its wear map anew: all that is worn goes up again.
    pub fn resend(&mut self) {
        for i in 0..self.wear.len() {
            if self.wear[i] > 0.0 {
                let tile = self.tile_of(i as u32 % self.width, i as u32 / self.width);
                self.dirty[tile] = true;
            }
        }
    }

    /// How worn the ground is at the texel, 0 to 1.
    pub fn at(&self, x: u32, z: u32) -> f32 {
        if x < self.width && z < self.height {
            self.wear[(z * self.width + x) as usize]
        } else {
            0.0
        }
    }

    /// One frame: what `snap` shows wears the ground, once a tick, and the squares that changed go to `upload`
    /// (`x, z, width, height, wear`), at most `upload_kib` a frame.
    pub fn frame(&mut self, snap: &SimSnapshot, upload: &mut dyn FnMut(u32, u32, u32, u32, &[u8])) {
        if !self.look.enabled || self.wear.is_empty() {
            return;
        }
        let tick = snap.tick().0;
        if self.tick != Some(tick) {
            self.tick = Some(tick);
            self.structures(snap);
            self.traffic(snap);
        }
        self.flush(upload);
    }

    /// Skirts and paths for the structures seen for the first time.
    fn structures(&mut self, snap: &SimSnapshot) {
        let mut shown = BTreeSet::new();
        let mut fresh = Vec::new();
        for &(i, at, w, h) in snap.plinths() {
            let i = i as usize;
            if !snap.view_shown(i) {
                continue;
            }
            let v = snap.views()[i];
            shown.insert(key(v.id));
            if self.known.insert(key(v.id)) {
                let min = [at.x as f32, at.y as f32].map(|c| c * METRES_PER_CELL);
                fresh.push(Site {
                    id: v.id,
                    owner: v.owner,
                    refinery: v.has_stats && self.refineries.contains(&v.kind.0),
                    min,
                    max: [
                        min[0] + f32::from(w) * METRES_PER_CELL,
                        min[1] + f32::from(h) * METRES_PER_CELL,
                    ],
                });
            }
        }
        if fresh.is_empty() {
            return;
        }
        let first = self.sites.len();
        self.sites.extend(fresh);
        // Only what stands and is seen now is joined to.
        let standing: Vec<Site> = self
            .sites
            .iter()
            .filter(|s| shown.contains(&key(s.id)))
            .copied()
            .collect();
        for i in first..self.sites.len() {
            let site = self.sites[i];
            self.skirt(&site, &standing);
            if site.refinery {
                self.path_to_ore(&site, snap);
            }
        }
        let new_keys: BTreeSet<u64> = self.sites[first..].iter().map(|s| key(s.id)).collect();
        let owners: BTreeSet<u8> = self.sites[first..].iter().map(|s| s.owner.0).collect();
        for owner in owners {
            let (new, mut joined): (Vec<Site>, Vec<Site>) = standing
                .iter()
                .filter(|s| s.owner.0 == owner)
                .copied()
                .partition(|s| new_keys.contains(&key(s.id)));
            for (a, b) in join(new, &mut joined, self.look.path.max_m) {
                self.path(a, b);
            }
        }
    }

    /// Trodden ground round a structure.
    fn skirt(&mut self, site: &Site, standing: &[Site]) {
        let s = self.look.skirt;
        let mid = site.middle();
        // The way out: to the nearest road, else to the nearest structure of the same owner.
        let road = self
            .roads
            .iter()
            .copied()
            .filter(|&r| apart(r, mid) <= s.road_m)
            .min_by(|a, b| apart(*a, mid).total_cmp(&apart(*b, mid)));
        let other = || {
            standing
                .iter()
                .filter(|o| o.id != site.id && o.owner == site.owner)
                .map(Site::middle)
                .min_by(|a, b| apart(*a, mid).total_cmp(&apart(*b, mid)))
        };
        let out = road.or_else(other).map(|to| {
            let d = apart(to, mid).max(0.01);
            [(to[0] - mid[0]) / d, (to[1] - mid[1]) / d]
        });
        let reach = s.reach_m + s.noise_m + s.exit_m;
        self.each(
            [site.min[0] - reach, site.min[1] - reach],
            [site.max[0] + reach, site.max[1] + reach],
            |p| {
                let d = [0, 1].map(|k| (site.min[k] - p[k]).max(p[k] - site.max[k]).max(0.0));
                let away = d[0].hypot(d[1]);
                let tongue = out.map_or(0.0, |o| {
                    let to = [p[0] - mid[0], p[1] - mid[1]];
                    let along = (to[0] * o[0] + to[1] * o[1]) / to[0].hypot(to[1]).max(0.01);
                    along.max(0.0).powi(6) * s.exit_m
                });
                let ragged = value_noise(p[0] / 2.6 + 11.0, p[1] / 2.6 + 5.0) * s.noise_m;
                s.wear * (1.0 - away / (s.reach_m + ragged + tongue))
            },
        );
    }

    fn path_to_ore(&mut self, site: &Site, snap: &SimSnapshot) {
        let mid = site.middle();
        let ore = snap
            .ore_cells()
            .iter()
            .map(|&(x, y, _)| sf_sim::Cell::new(x, y))
            .filter(|&c| snap.visibility(c) != Visibility::Shroud)
            .map(|c| [c.x, c.y].map(|v| (v as f32 + 0.5) * METRES_PER_CELL))
            .min_by(|a, b| apart(*a, mid).total_cmp(&apart(*b, mid)));
        if let Some(to) = ore.filter(|&o| apart(o, mid) <= self.look.path.max_m) {
            self.path(mid, to);
        }
    }

    /// A trodden path from `a` to `b`: it bends a little and its rim is ragged.
    fn path(&mut self, a: [f32; 2], b: [f32; 2]) {
        let l = self.look.path;
        let long = apart(a, b).max(0.01);
        let way = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
        let half = l.width_m * 0.5;
        let grow = half + l.bend_m + 1.0;
        let (lo, hi) = (
            [a[0].min(b[0]) - grow, a[1].min(b[1]) - grow],
            [a[0].max(b[0]) + grow, a[1].max(b[1]) + grow],
        );
        self.each(lo, hi, |p| {
            let to = [p[0] - a[0], p[1] - a[1]];
            let t = to[0] * way[0] + to[1] * way[1];
            if !(0.0..=long).contains(&t) {
                return 0.0;
            }
            // Each path has its own bends; at both ends it runs straight in.
            let bend = value_noise(t / 9.0 + a[0] * 0.37, b[1] * 0.41 + a[1] * 0.13) * 2.0 - 1.0;
            let bend = bend * l.bend_m * (std::f32::consts::PI * t / long).sin();
            let off = (to[1] * way[0] - to[0] * way[1] - bend).abs();
            let ragged = value_noise(p[0] / 1.8 + 23.0, p[1] / 1.8 + 37.0);
            l.wear * (half + ragged - off).clamp(0.0, 1.0) * (0.8 + 0.2 * ragged)
        });
    }

    /// Every unit on the move leaves a disc for every stretch it went.
    fn traffic(&mut self, snap: &SimSnapshot) {
        let t = self.look.traffic;
        for (i, v) in snap.views().iter().enumerate() {
            let wear = self.by_kind.get(usize::from(v.kind.0)).copied();
            let wear = wear.filter(|&w| w > 0.0 && v.has_stats && !snap.is_structure_at(i));
            let Some(wear) = wear else { continue };
            let slot = v.id.index() as usize;
            if self.last.len() <= slot {
                self.last.resize(slot + 1, None);
            }
            if !snap.view_shown(i) {
                self.last[slot] = None;
                continue;
            }
            let pos = vec2_cells_to_metres(v.pos);
            let from = match self.last[slot] {
                Some((id, p)) if id == v.id && apart(p, pos) <= t.max_gap_m => p,
                // New, or it jumped: a new line starts here.
                _ => {
                    self.last[slot] = Some((v.id, pos));
                    continue;
                }
            };
            let long = apart(from, pos);
            let discs = (long / t.step_m).floor();
            for k in 1..=discs as u32 {
                let part = k as f32 * t.step_m / long;
                self.disc(
                    [
                        from[0] + (pos[0] - from[0]) * part,
                        from[1] + (pos[1] - from[1]) * part,
                    ],
                    wear,
                );
            }
            if discs >= 1.0 {
                let part = discs * t.step_m / long;
                let at = [0, 1].map(|k| from[k] + (pos[k] - from[k]) * part);
                self.last[slot] = Some((v.id, at));
            }
        }
    }

    fn disc(&mut self, at: [f32; 2], wear: f32) {
        let r = self.look.traffic.radius_m;
        self.over([at[0] - r, at[1] - r], [at[0] + r, at[1] + r], |p, old| {
            let d = apart(p, at) / r;
            old + wear * (1.0 - d * d).max(0.0)
        });
    }

    /// Wears every texel from `lo` to `hi` to at least what `f` says at its middle.
    fn each(&mut self, lo: [f32; 2], hi: [f32; 2], f: impl Fn([f32; 2]) -> f32) {
        self.over(lo, hi, |p, old| old.max(f(p)));
    }

    /// Sets every texel from `lo` to `hi` to `f(its middle, its wear)`, never less than it was nor over the cap.
    fn over(&mut self, lo: [f32; 2], hi: [f32; 2], f: impl Fn([f32; 2], f32) -> f32) {
        let clip = |v: f32, end: u32| (v.max(0.0) as u32).min(end);
        let (x0, x1) = (clip(lo[0], self.width), clip(hi[0] + 1.0, self.width));
        let (z0, z1) = (clip(lo[1], self.height), clip(hi[1] + 1.0, self.height));
        for z in z0..z1 {
            for x in x0..x1 {
                let i = (z * self.width + x) as usize;
                let old = self.wear[i];
                let new = f([x as f32 + 0.5, z as f32 + 0.5], old).min(self.look.cap);
                if new > old {
                    self.wear[i] = new;
                    if byte(new) != byte(old) {
                        let tile = self.tile_of(x, z);
                        self.dirty[tile] = true;
                    }
                }
            }
        }
    }

    fn tiles_across(&self) -> u32 {
        self.width.div_ceil(TILE)
    }

    fn tile_of(&self, x: u32, z: u32) -> usize {
        (z / TILE * self.tiles_across() + x / TILE) as usize
    }

    /// Hands over the squares that changed, round and round, as many as a frame may carry.
    fn flush(&mut self, upload: &mut dyn FnMut(u32, u32, u32, u32, &[u8])) {
        let mut room = self.look.upload_kib * 1024 / (TILE * TILE * TEXEL_BYTES);
        let tiles = self.dirty.len();
        let mut patch = Vec::new();
        for k in 0..tiles {
            if room == 0 {
                break;
            }
            let tile = (self.next + k) % tiles;
            if !std::mem::take(&mut self.dirty[tile]) {
                continue;
            }
            room -= 1;
            if room == 0 {
                self.next = (tile + 1) % tiles;
            }
            let (x, z) = (
                tile as u32 % self.tiles_across() * TILE,
                tile as u32 / self.tiles_across() * TILE,
            );
            let (w, h) = (TILE.min(self.width - x), TILE.min(self.height - z));
            patch.clear();
            for row in z..z + h {
                let at = (row * self.width + x) as usize;
                patch.extend(self.wear[at..at + w as usize].iter().map(|&v| byte(v)));
            }
            upload(x, z, w, h, &patch);
        }
    }
}

fn byte(wear: f32) -> u8 {
    (wear * 255.0).round() as u8
}

/// The shortest net that joins the `new` sites to the `joined` ones and to each other, stretch by stretch, without one
/// over `max_m`. What lies too far off starts a net of its own.
fn join(mut new: Vec<Site>, joined: &mut Vec<Site>, max_m: f32) -> Vec<([f32; 2], [f32; 2])> {
    let mut paths = Vec::new();
    while !new.is_empty() {
        let near = new
            .iter()
            .enumerate()
            .flat_map(|(n, a)| {
                joined
                    .iter()
                    .map(move |b| (apart(a.middle(), b.middle()), n, b.middle()))
            })
            .filter(|(d, ..)| *d <= max_m)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let n = near.map_or(0, |(_, n, _)| n);
        let site = new.remove(n);
        if let Some((_, _, to)) = near {
            paths.push((to, site.middle()));
        }
        joined.push(site);
    }
    paths
}

#[cfg(test)]
mod tests;
