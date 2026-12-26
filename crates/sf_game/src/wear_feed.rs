//! What use does to the ground (WP11.18c2, `docs/rules/terrain.md` "Ground in use"): the writer of the renderer's wear map.
//! Presentation only: it reads the snapshot and nothing goes back.
//!
//! | What | From | Rule |
//! |---|---|---|
//! | Skirt | a structure's footprint (`SimSnapshot::plinths`) | trodden ground round it with a ragged rim: wide where units come out, at the dock and towards the road (without one: the nearest structure of the same owner), hardly any at the back, less at the corners |
//! | Path | the structures of one owner | the shortest net that joins them, no stretch over `path.max_m`; from a refinery also to the nearest ore the player has explored |
//! | Traffic | a unit that drives or walks | a soft disc for every `traffic.step_m`, by its movement class |
//! | Ruts | a vehicle that drives | two bands along its track, deeper with every pass (`rut`): the way most often driven wins |
//! | Field | the ploughed plots of the map's props file | furrows from the start of the game, seen or not: they are the map's |
//! | Mud | against the walls, at the dock of a refinery, on the way of its harvesters | in patches (`WearFeed::heaviest`) use goes on to `mud.cap` |
//!
//! What the local player does not see writes nothing, so worn ground gives nothing away; what was written stays, as ground
//! remembers. Of what use writes, nothing but the places of mud wears further than `cap`, which lies under the wear that makes mud. What the map's props file
//! names goes its own way: the litter of scrub up to `litter.high`, a ditch to its mud (`ditch.mud`) and to [`STANDING_WATER`]. It is not saved: after a load, and when the
//! viewer of a replay takes another player's sight or goes back in time, the skirts and paths come back, the traffic does not.

use std::borrow::Cow;
use std::collections::BTreeSet;

use sf_data::decal_look::{Rut, Skirt, Wear};
use sf_data::map::Map;
use sf_data::props::{Patch, Ploughed};
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_data::units::{BuildingFunction, UnitDefs};
use sf_math::render_bridge::{METRES_PER_CELL, vec2_cells_to_metres};
use sf_render::wear::{RUT_M, RUT_REACH_M, hash_cell, puddle_near, value_noise};
use sf_sim::{EntityId, PlayerId, Visibility};

use crate::matchplay::Dressing;
use crate::sim_snapshot::SimSnapshot;

/// The wear that stands for standing water: `terrain.wgsl` draws water above what mud is worn to (a test compares).
/// Only a ditch writes it.
pub const STANDING_WATER: f32 = 1.0;
/// Side of the squares the map is uploaded in, metres (one texel each).
const TILE: u32 = 32;
/// What a texel costs on its way to the GPU: the wear, the slow noise beside it and the ruts.
const TEXEL_BYTES: u32 = sf_render::wear::TEXEL_BYTES;
/// What the filter carries of the wear of one texel into the next, metres.
const PUDDLE_MARGIN_M: f32 = 0.2;

/// A structure the player has seen, in metres.
#[derive(Clone, Copy, Debug)]
struct Site {
    id: EntityId,
    owner: PlayerId,
    refinery: bool,
    /// Where units come out, or harvesters unload.
    door: Option<[f32; 2]>,
    /// Where the harvesters unload.
    dock: Option<[f32; 2]>,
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

/// How far the use round a structure reaches on each of its sides, as a share of the look's reach.
#[derive(Clone, Copy, Debug)]
struct Rim {
    min: [f32; 2],
    max: [f32; 2],
    /// Towards -x, +x, -z, +z.
    sides: [f32; 4],
    /// The way out of the structure, a unit vector.
    out: Option<[f32; 2]>,
    corner: f32,
    slow: f32,
    slow_m: f32,
}

impl Rim {
    /// `out` is the way out. The side it goes through is the front and has the whole reach; the back has little and the other
    /// two something between, by a hash of the place: whoever sees the structure sees the same ground.
    fn new(site: &Site, s: &Skirt, out: Option<[f32; 2]>) -> Rim {
        let (x, z) = (site.min[0] as i32, site.min[1] as i32);
        let own = |k: i32| hash_cell(x + 31 * k + 7, z - 17 * k + 3);
        let front = match out {
            Some(o) if o[0].abs() >= o[1].abs() => usize::from(o[0] > 0.0),
            Some(o) => 2 + usize::from(o[1] > 0.0),
            None => (own(9) * 3.99) as usize,
        };
        let sides = std::array::from_fn(|k| {
            let h = own(k as i32);
            if k == front {
                1.0
            } else if k == front ^ 1 {
                s.back * (0.5 + h)
            } else {
                s.back + (0.85 - s.back) * h
            }
        });
        Rim {
            min: site.min,
            max: site.max,
            sides,
            out,
            corner: s.corner,
            slow: s.slow,
            slow_m: s.slow_m,
        }
    }

    /// How far `p` lies from the wall.
    fn away(&self, p: [f32; 2]) -> f32 {
        let d = self.off(p);
        d[0].hypot(d[1])
    }

    /// The same along x and along z.
    fn off(&self, p: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|k| (self.min[k] - p[k]).max(p[k] - self.max[k]).max(0.0))
    }

    /// The share of the reach at `p`: that of its side, less round a corner, and swelling and shrinking slowly from place to place.
    fn share(&self, p: [f32; 2]) -> f32 {
        let d = self.off(p);
        let away = d[0].hypot(d[1]);
        if away <= 0.0 {
            return 1.0;
        }
        let part = d.map(|v| (v / away).powi(2));
        let side = |k: usize| self.sides[2 * k + usize::from(p[k] > self.max[k])];
        let of = part[0] * side(0) + part[1] * side(1);
        let slow = value_noise(p[0] / self.slow_m + 71.0, p[1] / self.slow_m + 13.0) * 2.0 - 1.0;
        of * (1.0 - self.corner * 4.0 * part[0] * part[1]) * (1.0 + self.slow * slow)
    }
}

fn key(id: EntityId) -> u64 {
    u64::from(id.index()) | u64::from(id.generation()) << 32
}

fn apart(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Takes a square of the wear map to the renderer: its corner, width and height in texels, and its wear (a byte a
/// texel) and ruts (two: how far the middle of the track lies and how deep they are) row by row.
pub type Upload<'a> = dyn FnMut([u32; 4], &[u8], &[u8]) + 'a;

/// The ruts at one texel: metres to the middle of the track, and how deep they are, 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Track {
    off: f32,
    deep: f32,
}

impl Track {
    const NONE: Track = Track {
        off: RUT_REACH_M,
        deep: 0.0,
    };

    /// After one more pass `off` metres away that adds the share `add`.
    fn passed(self, off: f32, add: f32, look: &Rut) -> Track {
        if self.deep > 0.0 && (self.off - off).abs() > look.same_m {
            let deep = self.deep - add * look.fade;
            if deep > 0.0 {
                return Track { deep, ..self };
            }
        } else if self.deep > 0.0 {
            // The track moves over a little, the less the deeper it is.
            let off = self.off + (off - self.off) * add / (self.deep + add);
            return Track {
                off,
                deep: self.deep + add * (1.0 - self.deep),
            };
        }
        Track { off, deep: add }
    }

    fn bytes(self) -> [u8; 2] {
        [byte((self.off / RUT_REACH_M).min(1.0)), byte(self.deep)]
    }
}

/// The map the ground is drawn from: the road cells of a ditch are grass in it, so that no road is laid there and the
/// ditch's mud shows. Without the splat tiles (`drawn` false) there is no mud, and the map stays as it is.
pub fn picture_map<'a>(map: &'a Map, ditches: &[Patch], drawn: bool) -> Cow<'a, Map> {
    let types = TerrainTypes::embedded();
    let (Some(layer), Some(road), Some(grass)) =
        (map.terrain(), types.id_of("road"), types.id_of("grass"))
    else {
        return Cow::Borrowed(map);
    };
    if !drawn || ditches.is_empty() {
        return Cow::Borrowed(map);
    }
    let width = layer.width();
    let ids: Vec<u8> = layer
        .ids()
        .iter()
        .enumerate()
        .map(|(i, &id)| {
            let (x, y) = (i as u32 % width, i as u32 / width);
            if id == road && ditches.iter().any(|d| d.holds(x, y)) {
                grass
            } else {
                id
            }
        })
        .collect();
    let layer = TerrainLayer::new(width, layer.height(), ids).expect("an id per cell");
    let picture = map.clone().with_terrain(layer, &types);
    Cow::Owned(picture.expect("a layer of the same size"))
}

/// The worn ground of one game.
pub struct WearFeed {
    look: Wear,
    /// Wear of one disc by kind number, 0 for what leaves none.
    by_kind: Vec<f32>,
    /// What one pass adds to its ruts, by kind number.
    ruts_by_kind: Vec<f32>,
    refineries: Vec<u16>,
    /// The kind of a harvester: its load makes mud.
    harvester: Option<u16>,
    /// Texels, one a metre.
    width: u32,
    height: u32,
    wear: Vec<f32>,
    ruts: Vec<Track>,
    /// The middles of the road cells, metres.
    roads: Vec<[f32; 2]>,
    /// The ploughed plots of the map.
    fields: Vec<Ploughed>,
    /// The drainage channels of the map's props file.
    ditches: Vec<Patch>,
    scrub: Vec<Patch>,
    ruins: Vec<Patch>,
    /// The structures that have their skirt and paths, in the order they were seen, and their keys.
    sites: Vec<Site>,
    known: BTreeSet<u64>,
    /// Where every unit left its last disc, by slot.
    last: Vec<Option<(EntityId, [f32; 2])>>,
    /// The tick of the last snapshot and whose sight it carried.
    seen: Option<(u64, Option<PlayerId>)>,
    /// The squares that changed since they were uploaded, and where the next frame starts looking.
    dirty: Vec<bool>,
    next: usize,
}

impl WearFeed {
    pub fn new(look: &Wear, defs: &UnitDefs) -> WearFeed {
        let classes = &defs.classes().movement_classes;
        let t = look.traffic;
        let mut by_kind = Vec::new();
        let mut ruts_by_kind = Vec::new();
        for u in defs.sim_units() {
            let class = u
                .movement_class
                .and_then(|m| classes.iter().find(|c| c.kind == m));
            let (wear, rut) = match class.map(|c| c.name.as_str()) {
                Some("tracked") => (t.tracked, look.rut.tracked),
                Some("wheeled") => (t.wheeled, look.rut.wheeled),
                Some("foot") => (t.foot, 0.0),
                // What floats, hovers or flies does not touch the ground.
                _ => (0.0, 0.0),
            };
            let at = usize::from(u.kind);
            if by_kind.len() <= at {
                by_kind.resize(at + 1, 0.0);
                ruts_by_kind.resize(at + 1, 0.0);
            }
            by_kind[at] = wear;
            ruts_by_kind[at] = rut;
        }
        if let Some(k) = defs.kind_of("harvester").map(usize::from)
            && k < by_kind.len()
        {
            by_kind[k] = look.mud.harvester;
            ruts_by_kind[k] = look.rut.harvester;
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
            ruts_by_kind,
            refineries,
            harvester: defs.kind_of("harvester"),
            width: 0,
            height: 0,
            wear: Vec::new(),
            ruts: Vec::new(),
            roads: Vec::new(),
            fields: Vec::new(),
            ditches: Vec::new(),
            scrub: Vec::new(),
            ruins: Vec::new(),
            sites: Vec::new(),
            known: BTreeSet::new(),
            last: Vec::new(),
            seen: None,
            dirty: Vec::new(),
            next: 0,
        }
    }

    /// A new game on `map` with these ploughed plots: fresh ground.
    pub fn start(&mut self, map: &Map, dressing: &Dressing) {
        self.fields = dressing.ploughed.clone();
        self.ditches = dressing.ditches.clone();
        self.scrub = dressing.scrub.clone();
        self.ruins = dressing.ruins.clone();
        (self.width, self.height) = (map.width(), map.height());
        self.wear = vec![0.0; (self.width * self.height) as usize];
        self.ruts = vec![Track::NONE; self.wear.len()];
        self.dirty = vec![false; (self.tiles_across() * self.height.div_ceil(TILE)) as usize];
        self.next = 0;
        self.forget();
        self.roads.clear();
        if let Some((layer, road)) = map.terrain().zip(TerrainTypes::embedded().id_of("road")) {
            let cells = (0..layer.height()).flat_map(|y| (0..layer.width()).map(move |x| (x, y)));
            self.roads.extend(
                cells
                    .filter(|&(x, y)| layer.get(x, y) == Some(road))
                    .map(|(x, y)| [x, y].map(|v| (v as f32 + 0.5) * METRES_PER_CELL)),
            );
        }
        self.plough();
        self.dig();
        self.litter();
    }

    /// The dark litter under every scrub patch: broken into spots, so that tall grass stands between them.
    fn litter(&mut self) {
        let l = self.look.litter;
        // The same churned litter lies round the ruins.
        for patch in self
            .scrub
            .iter()
            .chain(&self.ruins)
            .copied()
            .collect::<Vec<_>>()
        {
            let lo = [patch.cell.0, patch.cell.1].map(|c| c as f32 * METRES_PER_CELL);
            let hi = [
                lo[0] + patch.size.0 as f32 * METRES_PER_CELL,
                lo[1] + patch.size.1 as f32 * METRES_PER_CELL,
            ];
            let reach = [lo[0] - l.over_m, lo[1] - l.over_m];
            self.each(reach, [hi[0] + l.over_m, hi[1] + l.over_m], |p| {
                let out = [0, 1]
                    .map(|k| (lo[k] - p[k]).max(p[k] - hi[k]))
                    .into_iter()
                    .fold(f32::MIN, f32::max);
                let ragged =
                    (value_noise(p[0] / 3.0 + 3.0, p[1] / 3.0 + 61.0) * 3.0 - 1.0) * l.over_m;
                let spot = value_noise(p[0] / l.spot_m + 11.0, p[1] / l.spot_m + 5.0);
                (l.low + (l.high - l.low) * spot) * (ragged - out).clamp(0.0, 1.0)
            });
        }
    }

    /// The drainage channels of the map.
    pub fn ditches(&self) -> &[Patch] {
        &self.ditches
    }

    /// The mud of every channel, and the strip of water in it ([`STANDING_WATER`]). A channel runs along the longer side
    /// of its rectangle.
    fn dig(&mut self) {
        let d = self.look.ditch;
        for patch in self.ditches.clone() {
            let lo = [patch.cell.0, patch.cell.1].map(|c| c as f32 * METRES_PER_CELL);
            let hi = [
                lo[0] + patch.size.0 as f32 * METRES_PER_CELL,
                lo[1] + patch.size.1 as f32 * METRES_PER_CELL,
            ];
            let along = usize::from(patch.size.1 > patch.size.0);
            let across = 1 - along;
            let middle = (lo[across] + hi[across]) * 0.5;
            self.each(lo, hi, |p| {
                let edge = (p[across] - lo[across]).min(hi[across] - p[across]);
                if edge < 0.0 {
                    return 0.0;
                }
                let ragged = value_noise(p[0] / 2.2 + 17.0, p[1] / 2.2 + 43.0) * d.rim_m
                    + value_noise(p[0] / 0.9 + 71.0, p[1] / 0.9 + 3.0) * d.rim_m * 0.4;
                let t = p[along] / d.wander_every_m;
                let at = middle + (value_noise(t + 5.0, 9.0) * 2.0 - 1.0) * d.wander_m;
                let (thin, wide) = d.water_half_m;
                let half = thin + (wide - thin) * value_noise(t * 1.7 + 31.0, 2.0).powi(2);
                // Soft over a metre to each side, so that the water's edge is no staircase of texels.
                let torn = value_noise(p[0] / 1.7 + 2.0, p[1] / 1.7 + 91.0) - 0.5;
                let water = (half - (p[across] - at).abs() + torn + 0.5).clamp(0.0, 1.0);
                let mud = d.mud * (edge - ragged + 0.5).clamp(0.0, 1.0);
                mud + (STANDING_WATER - mud) * water
            });
        }
    }

    /// What the map's props file says of the picture, as the game started with it.
    pub fn dressing(&self) -> Dressing {
        Dressing {
            ploughed: self.fields.clone(),
            ditches: self.ditches.clone(),
            scrub: self.scrub.clone(),
            ruins: self.ruins.clone(),
        }
    }

    /// The furrows of every ploughed plot.
    fn plough(&mut self) {
        let f = self.look.field;
        // Water on ploughed ground reads as a hole: a tuft of grass stands in the furrow where a puddle would lie.
        let looks = sf_render::terrain_look::TerrainLooks::embedded();
        let puddles = looks.splat().map(|s| s.puddles);
        for plot in self.fields.clone() {
            let lo = [plot.cell.0, plot.cell.1].map(|c| c as f32 * METRES_PER_CELL);
            let hi = [
                lo[0] + plot.size.0 as f32 * METRES_PER_CELL,
                lo[1] + plot.size.1 as f32 * METRES_PER_CELL,
            ];
            self.each(lo, hi, |p| {
                let rim = [0, 1]
                    .map(|k| (p[k] - lo[k]).min(hi[k] - p[k]))
                    .into_iter()
                    .fold(f32::MAX, f32::min);
                let ragged = value_noise(p[0] / 2.6 + 7.0, p[1] / 2.6 + 29.0) * f.rim_m;
                let (across, along) = if plot.along_x {
                    (p[1], p[0])
                } else {
                    (p[0], p[1])
                };
                // No furrow is quite straight, and some stretches are worked less than others.
                let bend = value_noise(along / 14.0, across / 14.0 + 3.0) * 0.5;
                let turn = std::f32::consts::TAU * (across / f.every_m + bend);
                let worked = 0.75 + 0.25 * value_noise(p[0] / 9.0 + 51.0, p[1] / 9.0 + 19.0);
                let wear = f.hollow + (f.ridge - f.hollow) * (0.5 + 0.5 * turn.cos());
                let wear = wear * worked * (rim - ragged + 0.5).clamp(0.0, 1.0);
                match puddles {
                    Some(w) if puddle_near(p, &w, PUDDLE_MARGIN_M) => wear.min(w.wear_from),
                    _ => wear,
                }
            });
        }
    }

    /// Forgets who wore the ground, so that the next frame starts anew.
    fn forget(&mut self) {
        self.sites.clear();
        self.known.clear();
        self.last.clear();
        self.seen = None;
    }

    /// The renderer made its wear map anew: all that is worn goes up again.
    pub fn resend(&mut self) {
        for i in 0..self.wear.len() {
            if self.wear[i] > 0.0 || self.ruts[i].deep > 0.0 {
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

    /// Whether `snap` is another player's sight or an earlier tick (the viewer of a replay): what was worn is not known there.
    pub fn starts_anew(&self, snap: &SimSnapshot) -> bool {
        self.seen
            .is_some_and(|s| s.1 != snap.watching() || s.0 > snap.tick().0)
    }

    /// One frame: what `snap` shows wears the ground, once a tick, and the squares that changed go to `upload`
    /// (`[x, z, width, height], wear, ruts`), at most `upload_kib` a frame.
    pub fn frame(&mut self, snap: &SimSnapshot, upload: &mut Upload) {
        if !self.look.enabled || self.wear.is_empty() {
            return;
        }
        let now = (snap.tick().0, snap.watching());
        if self.seen != Some(now) {
            if self.starts_anew(snap) {
                self.resend();
                self.wear.fill(0.0);
                self.ruts.fill(Track::NONE);
                self.forget();
                self.plough();
                self.dig();
                self.litter();
            }
            self.seen = Some(now);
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
                let refinery = v.has_stats && self.refineries.contains(&v.kind.0);
                let door = v
                    .has_stats
                    .then(|| crate::rally::exit_cell_centre(snap, v.id))
                    .flatten()
                    .map(|(x, y)| [x, y].map(|c| c * METRES_PER_CELL));
                fresh.push(Site {
                    id: v.id,
                    owner: v.owner,
                    refinery,
                    door,
                    dock: door.filter(|_| refinery),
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
            let rim = Rim::new(&site, &self.look.skirt, self.way_out(&site, &standing));
            self.skirt(&rim);
            self.mud_round(&site, &rim);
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
                self.path(a, b, false);
            }
        }
    }

    /// The way out of a structure, a unit vector: through its door, else to the nearest road, else to the nearest structure of
    /// the same owner.
    fn way_out(&self, site: &Site, standing: &[Site]) -> Option<[f32; 2]> {
        let s = self.look.skirt;
        let mid = site.middle();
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
        site.door.or(road).or_else(other).map(|to| {
            let d = apart(to, mid).max(0.01);
            [(to[0] - mid[0]) / d, (to[1] - mid[1]) / d]
        })
    }

    /// Trodden ground round a structure.
    fn skirt(&mut self, rim: &Rim) {
        let (s, cap) = (self.look.skirt, self.look.cap);
        let mid = [0, 1].map(|k| (rim.min[k] + rim.max[k]) * 0.5);
        let reach = (s.reach_m + s.noise_m) * (1.0 + s.slow) + s.exit_m;
        self.each(
            [rim.min[0] - reach, rim.min[1] - reach],
            [rim.max[0] + reach, rim.max[1] + reach],
            |p| {
                let tongue = rim.out.map_or(0.0, |o| {
                    let to = [p[0] - mid[0], p[1] - mid[1]];
                    let along = (to[0] * o[0] + to[1] * o[1]) / to[0].hypot(to[1]).max(0.01);
                    along.max(0.0).powi(6) * s.exit_m
                });
                let ragged = value_noise(p[0] / 2.6 + 11.0, p[1] / 2.6 + 5.0) * s.noise_m;
                let far = ((s.reach_m + ragged) * rim.share(p) + tongue).max(0.3);
                (s.wear * (1.0 - rim.away(p) / far)).min(cap)
            },
        );
    }

    /// The most wear at `p` where use is heaviest: over the start of mud in patches, `cap` between them. A turned grid of dry
    /// spots breaks the patches up: on no 6 x 6 m does a vehicle stand wholly on mud, whatever use there is.
    fn heaviest(look: &Wear, p: [f32; 2]) -> f32 {
        let m = look.mud;
        let q = [0.891 * p[0] + 0.454 * p[1], 0.891 * p[1] - 0.454 * p[0]];
        let cell = q.map(|v| (v / m.dry_every_m).floor());
        let [i, k] = cell.map(|v| v as i32);
        // The spots stand a little off the middles of the grid.
        let aside = [hash_cell(i + 13, k + 211), hash_cell(i + 57, k - 90)];
        let spot: [f32; 2] =
            std::array::from_fn(|n| (cell[n] + 0.4 + 0.2 * aside[n]) * m.dry_every_m);
        let dry = (1.0 - apart(q, spot) / m.dry_m.max(0.01)).max(0.0);
        let wet = value_noise(q[0] / m.patch_m + 61.0, q[1] / m.patch_m + 17.0) - 1.1 * dry;
        look.cap + (m.cap - look.cap) * ((wet - m.from) / m.soft).clamp(0.0, 1.0)
    }

    /// Mud against the walls of a structure, where they are walked past, and at its dock.
    fn mud_round(&mut self, site: &Site, rim: &Rim) {
        let look = self.look;
        let m = look.mud;
        let r = m.wall_m;
        self.each(
            [site.min[0] - r, site.min[1] - r],
            [site.max[0] + r, site.max[1] + r],
            |p| {
                let ragged = 0.4 + value_noise(p[0] / 2.6 + 11.0, p[1] / 2.6 + 5.0);
                if rim.away(p) <= r * ragged.min(1.0) * rim.share(p).min(1.0) {
                    Self::heaviest(&look, p)
                } else {
                    0.0
                }
            },
        );
        if let Some(at) = site.dock {
            let r = m.dock_m;
            // Trodden to the cap all round, mud in the patches.
            self.each([at[0] - r, at[1] - r], [at[0] + r, at[1] + r], |p| {
                let left = 1.0 - apart(p, at) / r;
                Self::heaviest(&look, p) * (left * 3.0).clamp(0.0, 1.0)
            });
        }
    }

    fn path_to_ore(&mut self, site: &Site, snap: &SimSnapshot) {
        let mid = site.dock.unwrap_or_else(|| site.middle());
        let ore = snap
            .ore_cells()
            .iter()
            .map(|&(x, y, _)| sf_sim::Cell::new(x, y))
            .filter(|&c| snap.visibility(c) != Visibility::Shroud)
            .map(|c| [c.x, c.y].map(|v| (v as f32 + 0.5) * METRES_PER_CELL))
            .min_by(|a, b| apart(*a, mid).total_cmp(&apart(*b, mid)));
        if let Some(to) = ore.filter(|&o| apart(o, mid) <= self.look.path.max_m) {
            self.path(mid, to, true);
        }
    }

    /// A trodden path from `a` to `b`: it bends a little and its rim is ragged. That of the harvesters (`laden`) has mud in it.
    fn path(&mut self, a: [f32; 2], b: [f32; 2], laden: bool) {
        let look = self.look;
        let l = look.path;
        let mud = if laden { look.mud.route_m * 0.5 } else { 0.0 };
        let long = apart(a, b).max(0.01);
        let way = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
        let half = (l.width_m * 0.5).max(mud);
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
            if off < mud * (0.5 + 0.5 * ragged) {
                return Self::heaviest(&look, p);
            }
            let worn = l.wear * (half + ragged - off).clamp(0.0, 1.0) * (0.8 + 0.2 * ragged);
            worn.min(look.cap)
        });
    }

    /// Every unit on the move leaves a disc for every stretch it went.
    fn traffic(&mut self, snap: &SimSnapshot) {
        let t = self.look.traffic;
        for (i, v) in snap.views().iter().enumerate() {
            let wear = self.by_kind.get(usize::from(v.kind.0)).copied();
            let wear = wear.filter(|&w| w > 0.0 && v.has_stats && !snap.is_structure_at(i));
            let Some(wear) = wear else { continue };
            let laden = self.harvester == Some(v.kind.0);
            let rut = self.ruts_by_kind[usize::from(v.kind.0)];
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
                    laden,
                );
            }
            if discs >= 1.0 {
                let part = discs * t.step_m / long;
                let at = [0, 1].map(|k| from[k] + (pos[k] - from[k]) * part);
                self.last[slot] = Some((v.id, at));
                self.rut(from, at, rut);
            }
        }
    }

    /// One pass from `a` to `b` that adds the share `add` to its ruts. A texel belongs to the stretch it lies beside, so a pass
    /// counts once.
    fn rut(&mut self, a: [f32; 2], b: [f32; 2], add: f32) {
        let long = apart(a, b);
        if add <= 0.0 || long <= 0.0 {
            return;
        }
        let way = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
        let look = self.look.rut;
        let span = |k: usize, end: u32| {
            let lo = (a[k].min(b[k]) - RUT_M).max(0.0) as u32;
            let hi = (a[k].max(b[k]) + RUT_M + 1.0).max(0.0) as u32;
            lo.min(end)..hi.min(end)
        };
        for z in span(1, self.height) {
            for x in span(0, self.width) {
                let to = [x as f32 + 0.5 - a[0], z as f32 + 0.5 - a[1]];
                let along = to[0] * way[0] + to[1] * way[1];
                let off = (to[1] * way[0] - to[0] * way[1]).abs();
                if !(0.0..long).contains(&along) || off > RUT_M {
                    continue;
                }
                let i = (z * self.width + x) as usize;
                let old = self.ruts[i];
                let new = old.passed(off, add, &look);
                self.ruts[i] = new;
                if new.bytes() != old.bytes() {
                    let tile = self.tile_of(x, z);
                    self.dirty[tile] = true;
                }
            }
        }
    }

    /// One disc of traffic. A harvester (`laden`) makes mud in the patches where mud may be.
    fn disc(&mut self, at: [f32; 2], wear: f32, laden: bool) {
        let look = self.look;
        let r = look.traffic.radius_m;
        self.over([at[0] - r, at[1] - r], [at[0] + r, at[1] + r], |p, old| {
            let d = apart(p, at) / r;
            let most = if laden {
                Self::heaviest(&look, p)
            } else {
                look.cap
            };
            (old + wear * (1.0 - d * d).max(0.0)).min(most)
        });
    }

    /// Wears every texel from `lo` to `hi` to at least what `f` says at its middle.
    fn each(&mut self, lo: [f32; 2], hi: [f32; 2], f: impl Fn([f32; 2]) -> f32) {
        self.over(lo, hi, |p, old| old.max(f(p)));
    }

    /// Sets every texel from `lo` to `hi` to `f(its middle, its wear)`, never less than it was.
    fn over(&mut self, lo: [f32; 2], hi: [f32; 2], f: impl Fn([f32; 2], f32) -> f32) {
        let clip = |v: f32, end: u32| (v.max(0.0) as u32).min(end);
        let (x0, x1) = (clip(lo[0], self.width), clip(hi[0] + 1.0, self.width));
        let (z0, z1) = (clip(lo[1], self.height), clip(hi[1] + 1.0, self.height));
        for z in z0..z1 {
            for x in x0..x1 {
                let i = (z * self.width + x) as usize;
                let old = self.wear[i];
                let new = f([x as f32 + 0.5, z as f32 + 0.5], old);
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
    fn flush(&mut self, upload: &mut Upload) {
        let mut room = self.look.upload_kib * 1024 / (TILE * TILE * TEXEL_BYTES);
        let tiles = self.dirty.len();
        let (mut patch, mut ruts) = (Vec::new(), Vec::new());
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
            ruts.clear();
            for row in z..z + h {
                let at = (row * self.width + x) as usize;
                patch.extend(self.wear[at..at + w as usize].iter().map(|&v| byte(v)));
                ruts.extend(
                    self.ruts[at..at + w as usize]
                        .iter()
                        .flat_map(|t| t.bytes()),
                );
            }
            upload([x, z, w, h], &patch, &ruts);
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
