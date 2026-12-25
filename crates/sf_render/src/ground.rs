//! The ground the camera and the picking work against (WP1.8): height at a
//! point and the first hit of a ray, for a flat world ([`FlatGround`]) or the
//! terrain ([`TerrainGround`]).
//!
//! The terrain version is exact: it intersects the ray with the very
//! triangles the full-detail mesh is drawn with (`terrain::cell_triangles`,
//! same diagonals), in `f64`. Coarser levels of detail deviate from that
//! surface by at most their geometric error, which is what the pixel budget
//! allows, so a click lands where the player sees the ground within that
//! tolerance.
//!
//! # Ray traversal
//! The ray is clipped to the map footprint and to the height range of the
//! whole map (rays from a high camera only start to matter once they dip
//! below the highest hill), then walked cell by cell front to back with a 2D
//! DDA (Amanatides and Woo). A cell is only tested against its two triangles
//! if the ray's height range over the cell overlaps the range of the cell's
//! corner heights. Walking in order means the first hit is the nearest one.
//! With the usual relief (a few metres) a camera ray crosses a handful of
//! cells; the cost grows with the horizontal distance the ray spends inside
//! the height range of the map, not with the map size.
//!
//! # Outside the map
//! The terrain is a finite square. Beyond its border the ground is the
//! horizontal plane at the **lowest height of the map**: a ray that leaves
//! the map without a hit lands on that plane, so the cursor still has a
//! ground point when it hovers beyond the border (the camera may look up to a
//! margin past the edge). A ray that points at or above the horizon, or that
//! starts under the ground, has no hit.

use std::fmt::Debug;

use glam::DVec3;
use sf_data::map::Map;
use sf_data::terrain::TerrainTypes;
use sf_math::render_bridge::METRES_PER_CELL;

use crate::terrain::{cell_surface, cell_triangles, diagonal_nw_se};
use crate::terrain_look::TerrainLooks;

/// Tolerance for "on the edge" in the traversal and the triangle test.
const EPS: f64 = 1e-9;
/// A point this near to a bridge is on it, metres: more than the steps of a fixed-point place.
const ON_THE_EDGE_M: f64 = 1e-3;

/// A ground to stand and pick on. Distances along rays are in units of the
/// direction passed in, so `origin + t * dir` is the hit point.
pub trait Ground: Debug + Send + Sync {
    /// Height of the ground at `(x, z)`.
    fn height(&self, x: f64, z: f64) -> f64;

    /// The height at `(x, z)` for something flat that lies on the ground with its middle at `from`: [`Ground::height`], but beside a deck
    /// `from` lies on, where the ground falls away, the height the deck would have there. A sheet on a deck lies on it to the edge.
    fn height_beside(&self, x: f64, z: f64, _from: (f64, f64)) -> f64 {
        self.height(x, z)
    }

    /// The nearest `t >= 0` where the ray `origin + t * dir` meets the
    /// ground, `None` if it never does (pointing at or above the horizon).
    fn raycast(&self, origin: DVec3, dir: DVec3) -> Option<f64>;

    /// The highest point of the ground.
    fn max_height(&self) -> f64;

    /// Whether a shell can dig a crater at `(x, z)` (WP11.20c): not in water, nor on the deck of a bridge.
    fn can_dig(&self, _x: f64, _z: f64) -> bool {
        true
    }
}

/// The horizontal plane `y = height`: the flat world of WP1.5.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlatGround {
    pub y: f64,
}

impl Ground for FlatGround {
    fn height(&self, _x: f64, _z: f64) -> f64 {
        self.y
    }

    fn raycast(&self, origin: DVec3, dir: DVec3) -> Option<f64> {
        if dir.y >= -1e-9 {
            return None; // at or above the horizon
        }
        let t = (self.y - origin.y) / dir.y;
        (t >= 0.0).then_some(t)
    }

    fn max_height(&self) -> f64 {
        self.y
    }
}

/// The terrain of a map as a ground. Holds its own copy of the heights (a
/// `f32` per vertex), so it is independent of the `Map` and of the GPU.
#[derive(Clone, Debug)]
pub struct TerrainGround {
    width: usize,
    depth: usize,
    /// `(width + 1) * (depth + 1)` vertex heights, row-major (`z` rows).
    heights: Vec<f32>,
    /// The bridges over water that lies lower than the land (WP11.19c): their cells keep the heights of the map.
    decks: Option<Decks>,
    /// The plane beyond the border: the lowest height of the map.
    beyond: f64,
    min: f64,
    max: f64,
    /// Gameplay cells in a row, and for each whether it is water or the deck of a bridge; empty without a terrain layer.
    cells_wide: usize,
    closed: Vec<bool>,
}

/// Which gameplay cells of `map` are a liquid or the deck of a bridge, by the looks the terrain is drawn with (`no_ground` of
/// `decal.wgsl` says the same of a cell).
fn closed_cells(map: &Map) -> Vec<bool> {
    let Some(layer) = map.terrain() else {
        return Vec::new();
    };
    let looks = TerrainLooks::embedded();
    let deck = looks.deck().map(|d| d.terrain.as_str());
    let mut closed = [false; 256];
    for t in TerrainTypes::embedded().iter() {
        closed[usize::from(t.id)] = looks.look_for(&t.name).liquid || deck == Some(t.name.as_str());
    }
    let ids = layer.ids().iter();
    ids.map(|id| closed[usize::from(*id)]).collect()
}

/// See [`TerrainGround::with_water`].
#[derive(Clone, Debug)]
struct Decks {
    /// Per square metre, row by row.
    is: Vec<bool>,
    /// The heights of the map, laid out like `heights`.
    heights: Vec<f32>,
}

impl TerrainGround {
    pub fn new(map: &Map) -> Self {
        let (width, depth) = (map.width() as usize, map.height() as usize);
        let mut heights = Vec::with_capacity((width + 1) * (depth + 1));
        for z in 0..=depth {
            for x in 0..=width {
                heights.push(map.vertex_height(x as i64, z as i64));
            }
        }
        let (min, max) = heights
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &h| (lo.min(h), hi.max(h)));
        Self {
            width,
            depth,
            heights,
            decks: None,
            beyond: f64::from(min),
            min: f64::from(min),
            max: f64::from(max),
            cells_wide: map.size_in_cells().0 as usize,
            closed: closed_cells(map),
        }
    }

    /// [`TerrainGround::new`] with the water of `bed` in the land (WP11.19c): the ground is the surface of the water and the bank down
    /// to it, and a bridge is a closed block with its top at the height of the land. Beyond the border it stays the plane of
    /// the map's lowest height.
    pub fn with_water(map: &Map, bed: Option<&crate::water_bed::WaterBed>) -> Self {
        let mut ground = Self::new(map);
        let Some(bed) = bed else {
            return ground;
        };
        let heights = std::mem::replace(&mut ground.heights, bed.tops().to_vec());
        let low = ground.heights.iter().copied().fold(f32::MAX, f32::min);
        ground.min = ground.min.min(f64::from(low));
        let (width, depth) = (ground.width, ground.depth);
        let is = (0..depth)
            .flat_map(|z| (0..width).map(move |x| bed.is_deck(x, z)))
            .collect();
        ground.decks = Some(Decks { is, heights });
        ground
    }

    /// Whether the water of the map lies lower than its land here.
    pub fn is_lowered(&self) -> bool {
        self.decks.is_some()
    }

    /// Whether `(x, z)` is on the deck of a bridge that stands over lower water.
    pub fn on_deck(&self, x: f64, z: f64) -> bool {
        if !self.contains(x, z) {
            return false;
        }
        let (cx, cz) = self.cell_at(x, z);
        self.deck_heights(cx, cz).is_some()
    }

    /// The square metre whose surface counts at `(x, z)` on the map: the edge of a bridge belongs to it, from every side.
    fn cell_at(&self, x: f64, z: f64) -> (usize, usize) {
        let cx = (x.floor() as usize).min(self.width - 1);
        let cz = (z.floor() as usize).min(self.depth - 1);
        if self.decks.is_none() || self.deck_heights(cx, cz).is_some() {
            return (cx, cz);
        }
        let near = |v: f64| [v - ON_THE_EDGE_M, v + ON_THE_EDGE_M].map(|v| v.max(0.0) as usize);
        near(z)
            .into_iter()
            .flat_map(|kz| near(x).map(|kx| (kx, kz)))
            .find(|&(kx, kz)| {
                kx < self.width && kz < self.depth && self.deck_heights(kx, kz).is_some()
            })
            .unwrap_or((cx, cz))
    }

    fn deck_heights(&self, cx: usize, cz: usize) -> Option<&[f32]> {
        let decks = self.decks.as_ref()?;
        decks.is[cz * self.width + cx].then_some(&decks.heights[..])
    }

    /// Map size in cells, `(x, z)`.
    pub fn size(&self) -> (f64, f64) {
        (self.width as f64, self.depth as f64)
    }

    /// The lowest height of the ground, water included. The plane beyond the border lies at the lowest height of the map itself.
    pub fn min_height(&self) -> f64 {
        self.min
    }

    /// True if `(x, z)` is over the map.
    pub fn contains(&self, x: f64, z: f64) -> bool {
        (0.0..=self.width as f64).contains(&x) && (0.0..=self.depth as f64).contains(&z)
    }

    /// Corner heights `[nw, ne, sw, se]` of cell `(cx, cz)`.
    fn corners(&self, cx: usize, cz: usize) -> [f64; 4] {
        self.corners_in(self.deck_heights(cx, cz).unwrap_or(&self.heights), cx, cz)
    }

    fn corners_in(&self, heights: &[f32], cx: usize, cz: usize) -> [f64; 4] {
        let vertex = |x: usize, z: usize| f64::from(heights[z * (self.width + 1) + x]);
        [
            vertex(cx, cz),
            vertex(cx + 1, cz),
            vertex(cx, cz + 1),
            vertex(cx + 1, cz + 1),
        ]
    }

    /// First hit with the terrain triangles only (no outside plane).
    fn raycast_cells(&self, o: DVec3, d: DVec3) -> Option<f64> {
        let (w, h) = (self.width as f64, self.depth as f64);
        // Clip to the footprint and the height range of the map.
        let (mut t0, mut t1) = (0.0_f64, f64::INFINITY);
        for (oa, da, lo, hi) in [
            (o.x, d.x, 0.0, w),
            (o.z, d.z, 0.0, h),
            (o.y, d.y, self.min - 1e-6, self.max + 1e-6),
        ] {
            if da.abs() < 1e-15 {
                if oa < lo - EPS || oa > hi + EPS {
                    return None;
                }
            } else {
                let (a, b) = ((lo - oa) / da, (hi - oa) / da);
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
        }
        if t0 > t1 {
            return None;
        }

        // Walk the cells from the entry point.
        let p = o + d * t0;
        let mut ix = (p.x.floor() as i64).clamp(0, self.width as i64 - 1);
        let mut iz = (p.z.floor() as i64).clamp(0, self.depth as i64 - 1);
        let sign = |v: f64| match v {
            v if v > 0.0 => 1_i64,
            v if v < 0.0 => -1,
            _ => 0,
        };
        let (step_x, step_z) = (sign(d.x), sign(d.z));
        let next = |i: i64, o: f64, d: f64| {
            if d > 0.0 {
                ((i + 1) as f64 - o) / d
            } else if d < 0.0 {
                (i as f64 - o) / d
            } else {
                f64::INFINITY
            }
        };
        let (mut tmax_x, mut tmax_z) = (next(ix, o.x, d.x), next(iz, o.z, d.z));
        let delta = |d: f64| {
            if d != 0.0 {
                1.0 / d.abs()
            } else {
                f64::INFINITY
            }
        };
        let (tdx, tdz) = (delta(d.x), delta(d.z));
        let mut t_cur = t0;
        loop {
            let t_next = tmax_x.min(tmax_z).min(t1);
            if let Some(t) = self.hit_cell(o, d, ix as usize, iz as usize, t_cur, t_next) {
                return Some(t);
            }
            if t_next >= t1 {
                return None;
            }
            if tmax_x < tmax_z {
                ix += step_x;
                tmax_x += tdx;
            } else {
                iz += step_z;
                tmax_z += tdz;
            }
            t_cur = t_next;
            if ix < 0 || iz < 0 || ix >= self.width as i64 || iz >= self.depth as i64 {
                return None;
            }
        }
    }

    /// The hit of the ray with the two triangles of one cell, if the ray's
    /// height range over `t_a..t_b` can reach them at all.
    fn hit_cell(
        &self,
        o: DVec3,
        d: DVec3,
        ix: usize,
        iz: usize,
        t_a: f64,
        t_b: f64,
    ) -> Option<f64> {
        let c = self.corners(ix, iz);
        let (ya, yb) = (o.y + d.y * t_a, o.y + d.y * t_b);
        let (lo, hi) = (ya.min(yb), ya.max(yb));
        let (cmin, cmax) = c
            .iter()
            .fold((f64::MAX, f64::MIN), |(l, h), &v| (l.min(v), h.max(v)));
        let floor = match self.deck_heights(ix, iz) {
            Some(_) => self.min,
            None => cmin,
        };
        if hi < floor - EPS || lo > cmax + EPS {
            return None;
        }
        let (x0, z0) = (ix as f64, iz as f64);
        // A ray that comes in under the top of a bridge has met its side.
        if self.deck_heights(ix, iz).is_some() {
            let p = o + d * t_a;
            let (fx, fz) = ((p.x - x0).clamp(0.0, 1.0), (p.z - z0).clamp(0.0, 1.0));
            let nw_se = diagonal_nw_se(ix as u32, iz as u32);
            if p.y < cell_surface(c, fx, fz, nw_se) - 1e-6 {
                // A little further in, so that the point names this cell.
                return Some((t_a + 1e-6).min(t_b));
            }
        }
        let v = [
            DVec3::new(x0, c[0], z0),
            DVec3::new(x0 + 1.0, c[1], z0),
            DVec3::new(x0, c[2], z0 + 1.0),
            DVec3::new(x0 + 1.0, c[3], z0 + 1.0),
        ];
        cell_triangles(diagonal_nw_se(ix as u32, iz as u32))
            .iter()
            .filter_map(|t| ray_triangle(o, d, v[t[0]], v[t[1]], v[t[2]]))
            .min_by(f64::total_cmp)
    }
}

/// Moeller-Trumbore, two-sided, edges and corners count as hits. `t >= 0`.
fn ray_triangle(o: DVec3, d: DVec3, v0: DVec3, v1: DVec3, v2: DVec3) -> Option<f64> {
    let (e1, e2) = (v1 - v0, v2 - v0);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-14 {
        return None; // parallel to the triangle
    }
    let inv = 1.0 / det;
    let tv = o - v0;
    let u = tv.dot(p) * inv;
    if !(-EPS..=1.0 + EPS).contains(&u) {
        return None;
    }
    let q = tv.cross(e1);
    let v = d.dot(q) * inv;
    if v < -EPS || u + v > 1.0 + EPS {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t >= 0.0).then_some(t)
}

/// The height of the drawn ground of `map` at `(x, z)`, a point on the map: what
/// [`TerrainGround`]'s `height` gives, read from the map (or the water in it) without a copy of its heights. For land and water, not
/// for a bridge.
pub(crate) fn map_height(
    map: &Map,
    bed: Option<&crate::water_bed::WaterBed>,
    x: f64,
    z: f64,
) -> f64 {
    let cx = (x.floor() as i64).clamp(0, i64::from(map.width()) - 1);
    let cz = (z.floor() as i64).clamp(0, i64::from(map.height()) - 1);
    let vertex = |dx, dz| {
        let (x, z) = (cx + dx, cz + dz);
        f64::from(bed.map_or_else(|| map.vertex_height(x, z), |b| b.top_height(x, z)))
    };
    cell_surface(
        [vertex(0, 0), vertex(1, 0), vertex(0, 1), vertex(1, 1)],
        x - cx as f64,
        z - cz as f64,
        diagonal_nw_se(cx as u32, cz as u32),
    )
}

/// The height of the surface of square metre `cell` with corner heights `corners` at `(x, z)`, on it or at its edge.
fn surface_at(corners: [f64; 4], cell: (usize, usize), x: f64, z: f64) -> f64 {
    cell_surface(
        corners,
        (x - cell.0 as f64).clamp(0.0, 1.0),
        (z - cell.1 as f64).clamp(0.0, 1.0),
        diagonal_nw_se(cell.0 as u32, cell.1 as u32),
    )
}

impl Ground for TerrainGround {
    fn height(&self, x: f64, z: f64) -> f64 {
        if !self.contains(x, z) {
            return self.beyond;
        }
        let (cx, cz) = self.cell_at(x, z);
        surface_at(self.corners(cx, cz), (cx, cz), x, z)
    }

    fn height_beside(&self, x: f64, z: f64, from: (f64, f64)) -> f64 {
        let Some(decks) = &self.decks else {
            return self.height(x, z);
        };
        if !self.on_deck(from.0, from.1) || self.on_deck(x, z) {
            return self.height(x, z);
        }
        // The deck lies at the heights of the map, which go on beside it.
        let (x, z) = (
            x.clamp(0.0, self.width as f64),
            z.clamp(0.0, self.depth as f64),
        );
        let cx = (x as usize).min(self.width - 1);
        let cz = (z as usize).min(self.depth - 1);
        surface_at(self.corners_in(&decks.heights, cx, cz), (cx, cz), x, z)
    }

    fn raycast(&self, origin: DVec3, dir: DVec3) -> Option<f64> {
        let len = dir.length();
        if len == 0.0 || !len.is_finite() {
            return None;
        }
        let d = dir / len;
        let mut best = self.raycast_cells(origin, d);
        // Beyond the border the ground is the plane at the lowest height.
        if d.y < -1e-12 {
            let t = (self.beyond - origin.y) / d.y;
            if t >= 0.0 {
                let p = origin + d * t;
                if !self.contains(p.x, p.z) {
                    best = Some(best.map_or(t, |b| b.min(t)));
                }
            }
        }
        best.map(|t| t / len)
    }

    fn max_height(&self) -> f64 {
        self.max
    }

    fn can_dig(&self, x: f64, z: f64) -> bool {
        if self.closed.is_empty() {
            return true;
        }
        // Past the edge the outermost cell counts, as in the shader.
        let cell = |v: f64, n: usize| {
            ((v / f64::from(METRES_PER_CELL)).floor().max(0.0) as usize).min(n - 1)
        };
        let rows = self.closed.len() / self.cells_wide;
        !self.closed[cell(z, rows) * self.cells_wide + cell(x, self.cells_wide)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::surface_height;
    use sf_data::map::generate::generate;

    /// A deterministic stream of numbers in `0..1`.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 11) as f64 / (1_u64 << 53) as f64
        }

        fn range(&mut self, lo: f64, hi: f64) -> f64 {
            lo + (hi - lo) * self.next()
        }
    }

    /// The nearest hit found by testing every triangle of the map, plus the
    /// outside plane: the slow, obviously right version.
    fn brute_force(g: &TerrainGround, o: DVec3, dir: DVec3) -> Option<f64> {
        let len = dir.length();
        let d = dir / len;
        let mut best: Option<f64> = None;
        for cz in 0..g.depth {
            for cx in 0..g.width {
                let c = g.corners(cx, cz);
                let (x0, z0) = (cx as f64, cz as f64);
                let v = [
                    DVec3::new(x0, c[0], z0),
                    DVec3::new(x0 + 1.0, c[1], z0),
                    DVec3::new(x0, c[2], z0 + 1.0),
                    DVec3::new(x0 + 1.0, c[3], z0 + 1.0),
                ];
                for t in cell_triangles(diagonal_nw_se(cx as u32, cz as u32)) {
                    if let Some(hit) = ray_triangle(o, d, v[t[0]], v[t[1]], v[t[2]]) {
                        best = Some(best.map_or(hit, |b| b.min(hit)));
                    }
                }
            }
        }
        if d.y < -1e-12 {
            let t = (g.min - o.y) / d.y;
            if t >= 0.0 {
                let p = o + d * t;
                if !g.contains(p.x, p.z) {
                    best = Some(best.map_or(t, |b| b.min(t)));
                }
            }
        }
        best.map(|t| t / len)
    }

    fn hilly() -> TerrainGround {
        TerrainGround::new(&generate(80, 64, 3))
    }

    #[test]
    fn flat_ground_hits_the_plane_below_and_nothing_above() {
        let g = FlatGround::default();
        let o = DVec3::new(3.0, 10.0, 4.0);
        let t = g.raycast(o, DVec3::new(0.0, -2.0, 1.0)).unwrap();
        assert!((o + DVec3::new(0.0, -2.0, 1.0) * t).y.abs() < 1e-12);
        assert!(g.raycast(o, DVec3::new(1.0, 0.0, 0.0)).is_none());
        assert!(g.raycast(o, DVec3::new(1.0, 1.0, 0.0)).is_none());
        // Below the plane, looking down: behind the origin, no hit.
        assert!(
            g.raycast(DVec3::new(0.0, -1.0, 0.0), DVec3::NEG_Y)
                .is_none()
        );
    }

    #[test]
    fn height_is_the_height_of_the_drawn_mesh() {
        let map = generate(70, 40, 9);
        let g = TerrainGround::new(&map);
        let mut rng = Lcg(1);
        for _ in 0..2000 {
            let (x, z) = (rng.range(0.0, 70.0), rng.range(0.0, 40.0));
            assert!((g.height(x, z) - surface_height(&map, x, z)).abs() < 1e-9);
        }
        // Outside the map: the plane at the lowest height.
        assert_eq!(g.height(-5.0, 10.0), g.min_height());
        assert_eq!(g.height(10.0, 400.0), g.min_height());
    }

    #[test]
    fn rays_agree_with_testing_every_triangle() {
        let g = hilly();
        let mut rng = Lcg(42);
        let mut hits = 0;
        let mut misses = 0;
        for i in 0..3000 {
            // Origins over, beside and well outside the map; mostly downward.
            let o = DVec3::new(
                rng.range(-40.0, 120.0),
                rng.range(0.0, 60.0),
                rng.range(-40.0, 100.0),
            );
            let dir = DVec3::new(
                rng.range(-1.0, 1.0),
                if i % 7 == 0 {
                    rng.range(-0.2, 0.3)
                } else {
                    rng.range(-1.0, -0.05)
                },
                rng.range(-1.0, 1.0),
            );
            let fast = g.raycast(o, dir);
            let slow = brute_force(&g, o, dir);
            match (fast, slow) {
                (Some(a), Some(b)) => {
                    assert!(
                        (a - b).abs() < 1e-6 * (1.0 + b.abs()),
                        "ray {i}: {a} vs {b}"
                    );
                    hits += 1;
                }
                (None, None) => misses += 1,
                other => panic!("ray {i} from {o} along {dir}: {other:?}"),
            }
        }
        assert!(hits > 1500 && misses > 50, "{hits} hits, {misses} misses");
    }

    #[test]
    fn the_hit_point_lies_on_the_surface() {
        let g = hilly();
        let mut rng = Lcg(7);
        for _ in 0..1000 {
            let o = DVec3::new(
                rng.range(5.0, 75.0),
                rng.range(20.0, 80.0),
                rng.range(5.0, 60.0),
            );
            let dir = DVec3::new(rng.range(-0.6, 0.6), -1.0, rng.range(-0.6, 0.6));
            let t = g.raycast(o, dir).expect("a downward ray over the map hits");
            let p = o + dir * t;
            if g.contains(p.x, p.z) {
                assert!((p.y - g.height(p.x, p.z)).abs() < 1e-7, "{p}");
            }
        }
    }

    #[test]
    fn a_hill_hides_what_is_behind_it() {
        // A ridge across the middle of a flat map.
        let (w, h) = (16_usize, 16_usize);
        let mut heights = vec![0_u16; (w + 1) * (h + 1)];
        for z in 0..=h {
            for x in 7..=9 {
                heights[z * (w + 1) + x] = 65535;
            }
        }
        let map = Map::from_parts(
            w as u32,
            h as u32,
            10.0,
            vec!["a".into()],
            heights,
            vec![0; w * h],
        )
        .unwrap();
        let g = TerrainGround::new(&map);
        // From the west, 3 m up, looking slightly down: the ridge (10 m) is hit first.
        let o = DVec3::new(0.5, 3.0, 8.0);
        let dir = DVec3::new(1.0, -0.1, 0.0);
        let t = g.raycast(o, dir).unwrap();
        let p = o + dir * t;
        assert!(p.x < 7.5 && p.y > 2.0, "hit {p}");
        // A flat plane would have been hit far behind the ridge.
        assert!(FlatGround::default().raycast(o, dir).unwrap() * dir.x > 20.0);
    }

    #[test]
    fn rays_that_leave_the_map_land_on_the_plane_at_the_lowest_height() {
        let g = hilly();
        let o = DVec3::new(100.0, 30.0, 30.0); // east of the 80 m wide map
        let t = g.raycast(o, DVec3::new(0.2, -1.0, 0.0)).unwrap();
        let p = o + DVec3::new(0.2, -1.0, 0.0) * t;
        assert!((p.y - g.min_height()).abs() < 1e-9);
        assert!(!g.contains(p.x, p.z));
        // Horizontal and upward rays over the map do not hit.
        assert!(g.raycast(DVec3::new(40.0, 50.0, 30.0), DVec3::X).is_none());
        assert!(g.raycast(DVec3::new(40.0, 50.0, 30.0), DVec3::Y).is_none());
    }

    /// What a pick costs: the rays of a camera over the generated 256 m map
    /// at three zoom levels (printed for the PR; the bound is only a sanity
    /// check that holds in a debug build too).
    #[test]
    fn camera_rays_are_cheap() {
        use crate::camera::{Camera, CameraConfig, DVec2};
        let map = generate(256, 256, 1);
        let ground = std::sync::Arc::new(TerrainGround::new(&map));
        for zoom in [0.0, 0.5, 1.0] {
            let mut cam = Camera::new(CameraConfig::default(), 1920, 1080);
            cam.set_ground(ground.clone());
            cam.set_zoom(zoom);
            cam.set_focus(DVec2::new(128.0, 128.0));
            let started = std::time::Instant::now();
            let mut n = 0;
            for y in (0..1080).step_by(24) {
                for x in (0..1920).step_by(24) {
                    std::hint::black_box(
                        cam.ground_point_3d(DVec2::new(f64::from(x), f64::from(y))),
                    );
                    n += 1;
                }
            }
            let each = started.elapsed() / n;
            println!("zoom {zoom}: {n} picks, {each:?} each");
            assert!(each < std::time::Duration::from_micros(500), "{each:?}");
        }
    }

    #[test]
    fn rays_through_vertices_and_along_cell_edges_do_not_slip_through() {
        // Integer coordinates and axis-aligned directions: the ray runs exactly
        // along cell borders and through vertices.
        let g = hilly();
        for (ox, oz) in [
            (10.0, 10.0),
            (20.0, 33.0),
            (41.0, 7.0),
            (0.0, 0.0),
            (80.0, 64.0),
        ] {
            let o = DVec3::new(ox, 40.0, oz);
            for dir in [
                DVec3::new(0.0, -1.0, 0.0),
                DVec3::new(0.25, -1.0, 0.0),
                DVec3::new(0.0, -1.0, 0.25),
                DVec3::new(0.5, -1.0, 0.5),
                DVec3::new(-0.5, -1.0, -0.5),
            ] {
                let fast = g.raycast(o, dir);
                let slow = brute_force(&g, o, dir);
                assert_eq!(fast.is_some(), slow.is_some(), "{o} {dir}");
                if let (Some(a), Some(b)) = (fast, slow) {
                    assert!((a - b).abs() < 1e-6, "{o} {dir}: {a} vs {b}");
                }
            }
        }
    }

    /// 64 m each way with a river of 16 m along x and a bridge of 8 m across it, all of it rising towards the east by `rise` metres.
    fn river(rise: u16) -> (Map, TerrainGround) {
        use sf_data::terrain::{TerrainLayer, TerrainTypes};
        let ids = (0..16 * 16)
            .map(|i| match ((6..10).contains(&(i / 16)), i % 16) {
                (true, 7 | 8) => 5,
                (true, _) => 2,
                _ => 0,
            })
            .collect();
        let types = TerrainTypes::embedded();
        // A step of `rise` a metre is `rise` metres over the map, as near as makes no difference.
        let heights = (0..65 * 65).map(|i| (i % 65) as u16 * rise * 16);
        let map = Map::from_parts(
            64,
            64,
            64.0,
            vec!["grass".into()],
            heights.collect(),
            vec![0; 64 * 64],
        )
        .unwrap()
        .with_terrain(TerrainLayer::new(16, 16, ids).unwrap(), &types)
        .unwrap();
        let looks = crate::terrain_look::TerrainLooks::embedded();
        let bed = crate::water_bed::WaterBed::new(&map, &types, looks.water().unwrap());
        let ground = TerrainGround::with_water(&map, Some(&bed.unwrap()));
        (map, ground)
    }

    /// On land that is not flat the water lies as far under it as anywhere, a bridge goes on at the height of the land, and the land away from
    /// the bank is as it was; a ray finds that ground.
    #[test]
    fn water_lies_in_sloping_land() {
        let (map, g) = river(4);
        let land = TerrainGround::new(&map);
        assert!(land.height(60.0, 4.0) - land.height(4.0, 4.0) > 3.0);
        for x in [3.5, 12.25, 20.0, 45.5, 60.75] {
            for (z, under) in [(32.0, 0.6), (30.3, 0.6), (8.0, 0.0), (55.5, 0.0)] {
                let want = land.height(x, z) - under;
                let h = g.height(x, z);
                assert!((h - want).abs() < 1e-4, "{x}, {z}: {h}, not {want}");
                let from = DVec3::new(5.0, 40.0, 30.0);
                let eye = DVec3::new(x, h, z) + from;
                let hit = eye - from * g.raycast(eye, -from).expect("a hit");
                assert!((hit - DVec3::new(x, h, z)).length() < 1e-3, "{hit}");
            }
        }
        for (x, z) in [(28.5, 24.5), (32.0, 32.0), (35.5, 39.5)] {
            assert!((g.height(x, z) - land.height(x, z)).abs() < 1e-9);
        }
    }

    /// A point on the edge of a bridge is on it, from every side and also when it lies a step of a fixed-point place beside it; a
    /// centimetre off it is the water.
    #[test]
    fn the_edge_of_a_bridge_belongs_to_it() {
        let (_, g) = river(0);
        for (edge, out) in [(28.0, -1.0), (36.0, 1.0)] {
            for z in [25.0, 32.0, 39.0] {
                for by in [0.0, 0.0005] {
                    assert_eq!(g.height(edge + out * by, z), 0.0, "{edge}, {by}");
                }
            }
            let beside = g.height(edge + out * 0.01, 32.0);
            assert!((beside + 0.6).abs() < 1e-6, "{beside}");
        }
    }

    /// A ray that comes in low over the water stops at the side of the bridge, at a point that names the bridge; one that passes over the deck
    /// does not.
    #[test]
    fn a_low_ray_meets_the_side_of_a_bridge() {
        let (_, g) = river(0);
        for (from, way, edge) in [(20.0, 1.0, 28.0), (44.0, -1.0, 36.0)] {
            let o = DVec3::new(from, -0.3, 32.0);
            let d = DVec3::new(way, -0.01, 0.0);
            let p = o + d * g.raycast(o, d).expect("a hit");
            assert!(
                (p.x - edge).abs() < 1e-3 && (28.0..=36.0).contains(&p.x),
                "{p}"
            );
            assert!((p.y + 0.38).abs() < 1e-3, "{p}");
            let over = o + DVec3::Y * 0.6;
            let past = g.raycast(over, d).map_or(f64::MAX, |t| t);
            assert!(past > 16.0, "{past}");
        }
    }

    /// What lies flat on a bridge lies on its deck to the edge, also where a corner of it hangs out over the lower water: the contact shadow of a
    /// heavy tank (7 m by 3.6) at 2 m and at 3 m from the edge, on a level bridge and on one that rises, and a scorch mark and a crater of the largest size.
    #[test]
    fn a_sheet_on_a_deck_lies_flat_to_the_edge() {
        use crate::instancing::{FrameView, Instancer, Motion};
        use sf_math::render_bridge::metres_to_cells;
        use sf_math::{Facing, Vec2};
        let frustum = {
            let view = glam::camera::rh::view::look_at_mat4(
                glam::Vec3::new(32.0, 50.0, 32.0),
                glam::Vec3::new(32.0, 0.0, 32.0),
                glam::Vec3::NEG_Z,
            );
            let proj =
                glam::camera::rh::proj::directx::orthographic(-40.0, 40.0, -40.0, 40.0, 1.0, 100.0);
            crate::Frustum::from_view_proj(proj * view)
        };
        let lift = sf_data::shadow_look::ShadowLook::embedded().lift;
        for rise in [0, 4] {
            let (map, g) = river(rise);
            let land = TerrainGround::new(&map);
            let mut over_the_edge = 0;
            for (x, facing) in [
                (34.0_f32, 0),
                (33.0, 0),
                (34.0, 40),
                (30.0, 64),
                (31.0, 128),
            ] {
                let style = crate::Style::from_ron(
                    "(palette: [(name: \"a\", srgb: (200, 30, 30))],
                      shapes: [(mesh: Cube, size: (7.0, 2.4, 3.6))])",
                )
                .unwrap();
                let mut inst = Instancer::new(style, (64.0, 64.0));
                inst.set_height_range(-1.0, 10.0);
                let at = Vec2::new(metres_to_cells(x), metres_to_cells(32.0));
                let facing = Facing::new(facing);
                let tank = Motion::from_fixed(0, 0, at, at, facing, facing)
                    .with_id(crate::UnitId::from_parts(1, 0));
                inst.update_tick([tank]);
                inst.build_frame_on(&FrameView::models_only(&frustum, 0.0), &g);
                let [s] = inst.shadow_instances() else {
                    panic!("one shadow")
                };
                let [along, across, angle, _] = s.shape;
                let (sin, cos) = angle.sin_cos();
                for ([a, c], up) in crate::shadow::CORNERS.iter().zip(s.ground) {
                    let (a, c) = (a * along, c * across);
                    let p = [x + cos * a - sin * c, 32.0 + sin * a + cos * c].map(f64::from);
                    let deck = land.height(p[0], p[1]) as f32;
                    let off = s.centre[1] - lift + up - deck;
                    assert!(
                        off.abs() < 0.03,
                        "{x}, {facing:?}: a corner {off} m off the deck"
                    );
                    over_the_edge += u32::from(!g.on_deck(p[0], p[1]));
                }
            }
            assert!(over_the_edge > 5, "{over_the_edge}");
            let marks = &sf_data::decal_look::DecalLook::embedded();
            for size in [marks.scorch.max_m, marks.crater.max_m] {
                let (base, rel) =
                    crate::decal::sample_lattice(&g, [34.0, 32.0], [size / 2.0; 2], 0.4);
                let (sin, cos) = 0.4_f32.sin_cos();
                for (p, up) in crate::decal::LATTICE.iter().zip(rel) {
                    let [a, c] = p.map(|v| v * size / 2.0);
                    let (x, z) = (34.0 + cos * a - sin * c, 32.0 + sin * a + cos * c);
                    let off = base + up - land.height(x.into(), z.into()) as f32;
                    assert!(off.abs() < 0.03, "{size} m across: {off} m off the deck");
                }
            }
            // From the water or the land beside it nothing changes: there the ground is what it is.
            for from in [(27.0, 32.0), (32.0, 22.0)] {
                for (x, z) in [(29.0, 32.0), (26.0, 30.0), (32.0, 23.0)] {
                    assert_eq!(g.height_beside(x, z, from), g.height(x, z));
                }
            }
        }
    }

    /// WP11.20c: which cells of a map a shell can dig in, by the type of the cell.
    #[test]
    fn only_water_and_bridges_cannot_be_dug() {
        use sf_data::terrain::TerrainLayer;
        let types = TerrainTypes::embedded();
        let names = ["grass", "road", "water", "rock", "ore", "bridge"];
        let ids = names.map(|n| types.id_of(n).unwrap());
        // Two rows, the second the other way round.
        let both = ids.iter().chain(ids.iter().rev()).copied().collect();
        let map = Map::from_parts(24, 8, 0.0, vec!["grass".into()], vec![0; 225], vec![0; 192]);
        let bare = map.unwrap();
        assert!(TerrainGround::new(&bare).can_dig(10.0, 2.0), "no layer");
        let layer = TerrainLayer::new(6, 2, both).unwrap();
        let g = TerrainGround::new(&bare.with_terrain(layer, &types).unwrap());
        for (i, name) in names.iter().enumerate() {
            let open = !["water", "bridge"].contains(name);
            let x = i as f64 * 4.0;
            assert_eq!(g.can_dig(x + 0.1, 3.9), open, "{name}");
            assert_eq!(g.can_dig(23.9 - x, 4.1), open, "{name}");
        }
        assert!(g.can_dig(-5.0, -5.0) && !g.can_dig(30.0, 1.0));
        assert!(FlatGround::default().can_dig(0.0, 0.0));
    }
}
