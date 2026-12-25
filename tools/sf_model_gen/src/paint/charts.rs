//! UV charts, the packer and the rasteriser of the painter.
//!
//! **Charts.** A *piece* is a node of the kit's tree (`hull`, `turret`, `barrel`, ...). Its
//! triangles are sorted by the dominant axis and sign of their normal into up to six *buckets* and
//! projected flat on that axis (the chart plane), in millimetres. Triangles of LOD0 that share a
//! corner form a *component*; components of one bucket whose rectangles do not overlap share a
//! *layer* (so a row of wheels is one chart and a seam strip over a deck is another). A layer is a
//! chart. The triangles of LOD1 and LOD2 take the chart of the nearest LOD0 triangle of their
//! bucket (same piece, same direction, nearest in the plane and in depth), so a piece has the same
//! charts in all three levels and the three levels share one image. Faces nobody sees (undersides,
//! the inner track faces) get no chart: all three corners go to one point of a small dark patch.
//!
//! **Packing.** Charts are packed in rows (shelf packer, sorted by height) at the finest uniform
//! texel size that fits ([`Atlas::texel16`], found by bisection on an integer).
//!
//! **Rasterising.** Every triangle is rasterised in chart space with exact integer edge functions
//! (pixel centres inside, edges included); each covered texel keeps the triangle and its position on
//! the model in millimetres (the barycentric blend of the corners, rounded). The colour of a texel
//! is a function of that position (see `layers`), never of where it lies in the image, so charts of
//! different levels and neighbouring charts agree along their seams.

use std::collections::BTreeMap;

use super::config::Config;
use crate::kit::{Mat, Node, P, Tone};

/// One triangle of a level in model space, with where it came from.
#[derive(Clone, Debug)]
pub struct FlatTri {
    /// Index into [`FlatLevel::nodes`].
    pub node: usize,
    /// Index in the node's mesh.
    pub local: usize,
    pub v: [P; 3],
    pub mat: Mat,
    pub tone: Tone,
    pub lathed: bool,
}

#[derive(Clone, Debug)]
pub struct NodeInfo {
    pub name: String,
    /// Translation of the node in model space.
    pub origin: P,
    /// Parent index, `None` for the root.
    pub parent: Option<usize>,
    /// Triangles in the node's own mesh.
    pub tris: usize,
}

/// One level flattened in preorder (the order the GLB writer uses).
#[derive(Clone, Debug, Default)]
pub struct FlatLevel {
    pub nodes: Vec<NodeInfo>,
    pub tris: Vec<FlatTri>,
}

impl FlatLevel {
    /// Flatten a level root. Generator-only nodes ([`crate::stages::GEN_PREFIX`]) are skipped, as in
    /// [`crate::glb`].
    pub fn new(root: &Node) -> Self {
        let mut out = Self::default();
        out.walk(root, [0, 0, 0], None);
        out
    }

    fn walk(&mut self, n: &Node, parent_origin: P, parent: Option<usize>) {
        let origin = [
            parent_origin[0] + n.at[0],
            parent_origin[1] + n.at[1],
            parent_origin[2] + n.at[2],
        ];
        let idx = self.nodes.len();
        self.nodes.push(NodeInfo {
            name: n.name.clone(),
            origin,
            parent,
            tris: n.mesh.len(),
        });
        for (local, t) in n.mesh.tris.iter().enumerate() {
            self.tris.push(FlatTri {
                node: idx,
                local,
                v: t.v
                    .map(|p| [p[0] + origin[0], p[1] + origin[1], p[2] + origin[2]]),
                mat: t.mat,
                tone: t.tone,
                lathed: t.lathed,
            });
        }
        for c in n
            .children
            .iter()
            .filter(|c| !c.name.starts_with(crate::stages::GEN_PREFIX))
        {
            self.walk(c, origin, Some(idx));
        }
    }
}

// ---- Integer geometry ------------------------------------------------------------------

pub fn isqrt(v: i128) -> i128 {
    if v <= 0 {
        return 0;
    }
    let mut x = (v as f64).sqrt() as i128;
    while x * x > v {
        x -= 1;
    }
    while (x + 1) * (x + 1) <= v {
        x += 1;
    }
    x
}

/// The (unnormalised) normal of a triangle.
pub fn normal(v: &[P; 3]) -> [i64; 3] {
    let a = [0, 1, 2].map(|i| i64::from(v[1][i]) - i64::from(v[0][i]));
    let b = [0, 1, 2].map(|i| i64::from(v[2][i]) - i64::from(v[0][i]));
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The unit normal in per mille.
pub fn unit_pm(n: [i64; 3]) -> [i32; 3] {
    let l = isqrt(n.iter().map(|&c| i128::from(c) * i128::from(c)).sum());
    if l == 0 {
        return [0, 1000, 0];
    }
    n.map(|c| {
        let q = (i128::from(c) * 2000 + if c >= 0 { l } else { -l }) / (2 * l);
        q as i32
    })
}

/// Dominant axis (0..3) and sign (+1 or -1) of a normal; ties go to the lower axis.
pub fn dominant(n: [i64; 3]) -> (u8, i8) {
    let a = n.map(i64::abs);
    let axis = if a[0] >= a[1] && a[0] >= a[2] {
        0
    } else if a[1] >= a[2] {
        1
    } else {
        2
    };
    (axis as u8, if n[axis as usize] >= 0 { 1 } else { -1 })
}

/// The point `p` on the chart plane of `(axis, sign)`, in millimetres: seen from outside, up is up
/// on the sides, and the top is seen from above with `+X` to the right and `+Z` down.
pub fn project(axis: u8, sign: i8, p: P) -> [i32; 2] {
    let s = i32::from(sign);
    match axis {
        0 => [-p[2] * s, -p[1]],
        1 => [p[0], p[2] * s],
        _ => [p[0] * s, -p[1]],
    }
}

fn bbox(pts: &[[i32; 2]]) -> [i32; 4] {
    let mut r = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
    for p in pts {
        r[0] = r[0].min(p[0]);
        r[1] = r[1].min(p[1]);
        r[2] = r[2].max(p[0]);
        r[3] = r[3].max(p[1]);
    }
    r
}

fn union(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn area(r: [i32; 4]) -> i64 {
    i64::from(r[2] - r[0]) * i64::from(r[3] - r[1])
}

// ---- Buckets and layers ----------------------------------------------------------------

/// Whether a triangle gets no chart (nobody sees it from the game camera).
pub fn hidden(level: &FlatLevel, t: &FlatTri, n: [i64; 3], cfg: &Config) -> bool {
    let (axis, sign) = dominant(n);
    if axis == 1 && sign < 0 {
        let under = cfg.burnt.as_ref().and_then(|b| b.under.as_ref());
        return under.is_none_or(|(node, top)| {
            level.nodes[t.node].name != *node || t.v.iter().any(|p| p[1] > *top)
        });
    }
    if axis == 2
        && !cfg.hide_inner_node.is_empty()
        && level.nodes[t.node].name == cfg.hide_inner_node
    {
        let cz = t.v.iter().map(|p| p[2]).sum::<i32>() / 3;
        let cy = t.v.iter().map(|p| p[1]).sum::<i32>() / 3;
        if cz.abs() > cfg.hide_inner_z_mm
            && i32::from(sign) * cz.signum() < 0
            && cfg.hide_inner_top_mm.is_none_or(|top| cy <= top)
        {
            return true;
        }
    }
    false
}

type Key = (String, u8, i8);

/// The name of a triangle's piece in its [`Key`]: the node, and with [`Config::split`] its material too.
fn piece(level: &FlatLevel, t: &FlatTri, cfg: &Config) -> String {
    let node = &level.nodes[t.node].name;
    if cfg.split.is_some() {
        format!("{node}#{}", t.mat.0)
    } else {
        node.clone()
    }
}

/// The node of a bin's load (the ore of a harvester).
pub const LOAD_NODE: &str = "load";

struct Comp {
    tris: Vec<usize>,
    rect: [i32; 4],
}

fn components(tris: &[usize], uv: &[[[i32; 2]; 3]], v: &[[P; 3]]) -> Vec<Comp> {
    let n = tris.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    // Triangles that coincide (the same three corners in any order, so either direction: a shared structure triangle
    // and its twin charted for one state alone, WP11.12l-2; the corners are sorted before they are compared) are never one component: a copy number keeps their corners apart, so each twin
    // has its own chart and a texel is painted by one triangle only.
    let mut seen: BTreeMap<[P; 3], usize> = BTreeMap::new();
    let copy: Vec<usize> = tris
        .iter()
        .map(|&t| {
            let mut c = v[t];
            c.sort_unstable();
            let n = seen.entry(c).or_insert(0);
            *n += 1;
            *n - 1
        })
        .collect();
    let mut owner: BTreeMap<(P, usize), usize> = BTreeMap::new();
    for (i, &t) in tris.iter().enumerate() {
        for p in v[t] {
            if let Some(&j) = owner.get(&(p, copy[i])) {
                let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                if a != b {
                    parent[a.max(b)] = a.min(b);
                }
            } else {
                owner.insert((p, copy[i]), i);
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, &t) in tris.iter().enumerate() {
        let r = find(&mut parent, i);
        groups.entry(r).or_default().push(t);
    }
    groups
        .into_values()
        .map(|ts| {
            let rect = ts
                .iter()
                .fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |r, &t| {
                    union(r, bbox(&uv[t]))
                });
            Comp { tris: ts, rect }
        })
        .collect()
}

/// Components into layers: biggest first, into the first layer whose members keep `pad` away and
/// whose union stays compact.
fn layers(comps: &[Comp], cfg: &Config) -> Vec<Vec<usize>> {
    let pad = cfg.layer.pad_mm;
    let mut order: Vec<usize> = (0..comps.len()).collect();
    order.sort_by_key(|&i| (-area(comps[i].rect), i));
    struct L {
        rect: [i32; 4],
        sum: i64,
        members: Vec<usize>,
    }
    let mut out: Vec<L> = Vec::new();
    for i in order {
        let r = comps[i].rect;
        let mut chosen = None;
        for (li, l) in out.iter().enumerate() {
            let clear = l.members.iter().all(|&m| {
                let q = comps[m].rect;
                r[2] + pad < q[0] || q[2] + pad < r[0] || r[3] + pad < q[1] || q[3] + pad < r[1]
            });
            let u = union(l.rect, r);
            let compact = i128::from(area(u)) * 1000
                <= i128::from(cfg.layer.union_permille) * i128::from(l.sum + area(r))
                    + i128::from(cfg.layer.union_slack_mm2) * 1000;
            if clear && compact {
                chosen = Some(li);
                break;
            }
        }
        match chosen {
            Some(li) => {
                let l = &mut out[li];
                l.rect = union(l.rect, r);
                l.sum += area(r);
                l.members.push(i);
            }
            None => out.push(L {
                rect: r,
                sum: area(r),
                members: vec![i],
            }),
        }
    }
    out.into_iter().map(|l| l.members).collect()
}

// ---- The atlas -------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Chart {
    pub node: String,
    pub axis: u8,
    pub sign: i8,
    /// Rectangle in the chart plane (millimetres): `[u0, v0, u1, v1]`.
    pub rect: [i32; 4],
    /// Top-left corner in the image (texels), the gutter included.
    pub x: u32,
    pub y: u32,
    /// Size in texels, the gutter included.
    pub w: u32,
    pub h: u32,
    /// How many times the atlas's texel this chart's texel is (1; the load of a bin takes `Config::load_texel`, a man [`Config::split`]).
    pub coarse: i64,
}

#[derive(Clone, Debug)]
pub struct Atlas {
    pub side: u32,
    pub gutter: u32,
    pub hidden_patch: u32,
    /// Rows at the top of the image kept free of charts (the leaf-card cells of a foliage prop, WP11.12o round 3);
    /// 0 for every other model.
    pub top: u32,
    /// The size of a texel, in sixteenths of a millimetre.
    pub texel16: i64,
    pub charts: Vec<Chart>,
    /// Per level and triangle: its chart, `None` when hidden.
    pub chart_of: Vec<Vec<Option<usize>>>,
}

impl Atlas {
    /// Charts and packing for the three levels (`levels[0]` is LOD0).
    ///
    /// # Panics
    /// When nothing fits in the image even at the coarsest texel size.
    pub fn build(levels: &[FlatLevel], cfg: &Config) -> Self {
        Self::build_below(levels, cfg, 0)
    }

    /// [`Atlas::build`] with the first `top` rows of the image kept free.
    ///
    /// # Panics
    /// As [`Atlas::build`].
    pub fn build_below(levels: &[FlatLevel], cfg: &Config, top: u32) -> Self {
        let mut uv: Vec<Vec<[[i32; 2]; 3]>> = Vec::new();
        let mut keys: Vec<Vec<Option<Key>>> = Vec::new();
        for level in levels {
            let mut u = Vec::new();
            let mut k = Vec::new();
            for t in &level.tris {
                let n = normal(&t.v);
                if n == [0, 0, 0] || hidden(level, t, n, cfg) {
                    k.push(None);
                    u.push([[0; 2]; 3]);
                    continue;
                }
                let (axis, sign) = dominant(n);
                k.push(Some((piece(level, t, cfg), axis, sign)));
                u.push(t.v.map(|p| project(axis, sign, p)));
            }
            uv.push(u);
            keys.push(k);
        }
        // LOD0: components, layers.
        let mut charts: Vec<Chart> = Vec::new();
        let mut chart_of: Vec<Vec<Option<usize>>> =
            levels.iter().map(|l| vec![None; l.tris.len()]).collect();
        let mut buckets: BTreeMap<Key, Vec<usize>> = BTreeMap::new();
        for (i, k) in keys[0].iter().enumerate() {
            if let Some(k) = k {
                buckets.entry(k.clone()).or_default().push(i);
            }
        }
        let v0: Vec<[P; 3]> = levels[0].tris.iter().map(|t| t.v).collect();
        // The texel of a chart, from any triangle of it.
        let coarse = |key: &Key, t: &FlatTri| match &cfg.split {
            Some(s) => {
                let own = s.of.iter().find(|(m, _)| *m == t.mat.0);
                own.map_or(s.texel, |(_, n)| *n)
            }
            None if key.0 == LOAD_NODE => i64::from(cfg.load_texel),
            None => 1,
        };
        let new_chart = |charts: &mut Vec<Chart>, key: &Key, t: &FlatTri| -> usize {
            charts.push(Chart {
                node: key.0.clone(),
                axis: key.1,
                sign: key.2,
                rect: [i32::MAX, i32::MAX, i32::MIN, i32::MIN],
                x: 0,
                y: 0,
                w: 0,
                h: 0,
                coarse: coarse(key, t),
            });
            charts.len() - 1
        };
        let mut chart_range: BTreeMap<Key, Vec<usize>> = BTreeMap::new();
        for (key, tris) in &buckets {
            let comps = components(tris, &uv[0], &v0);
            for members in layers(&comps, cfg) {
                let c = new_chart(&mut charts, key, &levels[0].tris[tris[0]]);
                chart_range.entry(key.clone()).or_default().push(c);
                for m in members {
                    for &t in &comps[m].tris {
                        chart_of[0][t] = Some(c);
                    }
                }
            }
        }
        // LOD1 and LOD2: the chart of the nearest LOD0 triangle of the bucket.
        for lod in 1..levels.len() {
            let vl: Vec<[P; 3]> = levels[lod].tris.iter().map(|t| t.v).collect();
            let mut missing: BTreeMap<Key, Vec<usize>> = BTreeMap::new();
            for (i, k) in keys[lod].iter().enumerate() {
                let Some(k) = k else { continue };
                let Some(near) = buckets.get(k) else {
                    missing.entry(k.clone()).or_default().push(i);
                    continue;
                };
                let axis = usize::from(k.1);
                let c = centre(&uv[lod][i]);
                let depth = vl[i].iter().map(|p| i64::from(p[axis])).sum::<i64>() / 3;
                let best = near
                    .iter()
                    .min_by_key(|&&j| {
                        let r = bbox(&uv[0][j]);
                        let dx = (r[0] - c[0]).max(c[0] - r[2]).max(0);
                        let dy = (r[1] - c[1]).max(c[1] - r[3]).max(0);
                        let d0 = v0[j].iter().map(|p| i64::from(p[axis])).sum::<i64>() / 3;
                        let plane = i64::from(dx).pow(2) + i64::from(dy).pow(2);
                        (plane.isqrt() * 4 + (depth - d0).abs(), j)
                    })
                    .copied()
                    .expect("a bucket is never empty");
                chart_of[lod][i] = chart_of[0][best];
            }
            // A bucket LOD0 does not have (a level that turns a face another way): its own layers.
            for (key, tris) in &missing {
                let comps = components(tris, &uv[lod], &vl);
                for members in layers(&comps, cfg) {
                    let c = new_chart(&mut charts, key, &levels[lod].tris[tris[0]]);
                    for m in members {
                        for &t in &comps[m].tris {
                            chart_of[lod][t] = Some(c);
                        }
                    }
                }
            }
        }
        // Rectangles: every triangle of every level that uses the chart.
        for (lod, level) in chart_of.iter().enumerate() {
            for (i, c) in level.iter().enumerate() {
                if let Some(c) = c {
                    charts[*c].rect = union(charts[*c].rect, bbox(&uv[lod][i]));
                }
            }
        }
        charts.retain(|c| c.rect[0] != i32::MAX);
        let mut atlas = Self {
            side: cfg.side,
            gutter: cfg.gutter,
            hidden_patch: cfg.hidden_patch,
            top,
            texel16: 0,
            charts,
            chart_of,
        };
        atlas.pack();
        atlas
    }

    fn size(&self, c: &Chart, t16: i64) -> (u32, u32) {
        let t16 = t16 * c.coarse;
        let g = 2 * self.gutter;
        let w = (i64::from(c.rect[2] - c.rect[0]) * 16 + t16 - 1) / t16 + 1;
        let h = (i64::from(c.rect[3] - c.rect[1]) * 16 + t16 - 1) / t16 + 1;
        (w as u32 + g, h as u32 + g)
    }

    /// Shelf packing at texel size `t16`; the places, or `None` when they do not fit.
    fn try_pack(&self, t16: i64) -> Option<Vec<(u32, u32, u32, u32)>> {
        let s = self.side;
        let hp = self.hidden_patch + 1;
        let mut items: Vec<(u32, u32, usize)> = self
            .charts
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let (w, h) = self.size(c, t16);
                (h, w, i)
            })
            .collect();
        items.sort_by_key(|&(h, w, i)| (std::cmp::Reverse(h), std::cmp::Reverse(w), i));
        let mut out = vec![(0, 0, 0, 0); self.charts.len()];
        let (mut x, mut y, mut shelf) = (0u32, self.top, 0u32);
        for (h, w, i) in items {
            if w > s {
                return None;
            }
            if x + w > s {
                x = 0;
                y += shelf;
                shelf = 0;
            }
            if y + h > s || (y + h > s - hp && x + w > s - hp) {
                return None;
            }
            out[i] = (x, y, w, h);
            x += w;
            shelf = shelf.max(h);
        }
        Some(out)
    }

    fn pack(&mut self) {
        let (mut lo, mut hi) = (16 * 2, 16 * 4000);
        assert!(self.try_pack(hi).is_some(), "the charts do not fit at all");
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if self.try_pack(mid).is_some() {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let places = self.try_pack(hi).expect("hi fits");
        self.texel16 = hi;
        for (c, (x, y, w, h)) in self.charts.iter_mut().zip(places) {
            c.x = x;
            c.y = y;
            c.w = w;
            c.h = h;
        }
    }

    /// Texels per metre (the texel is `texel16 / 16` millimetres).
    pub fn texels_per_metre(&self) -> f64 {
        16_000.0 / self.texel16 as f64
    }

    /// The image position in texels of the point `p` of a triangle of chart `c`.
    pub fn uv_px(&self, c: usize, p: P) -> [f64; 2] {
        let ch = &self.charts[c];
        let q = project(ch.axis, ch.sign, p);
        let t = (self.texel16 * ch.coarse) as f64;
        [
            f64::from(ch.x + self.gutter) + f64::from(q[0] - ch.rect[0]) * 16.0 / t,
            f64::from(ch.y + self.gutter) + f64::from(q[1] - ch.rect[1]) * 16.0 / t,
        ]
    }

    /// The three corners of a triangle in texture coordinates (0..1); a hidden triangle sits in
    /// the middle of the hidden patch.
    pub fn corner_uv(&self, lod: usize, tri: usize, v: &[P; 3]) -> [[f32; 2]; 3] {
        let s = f64::from(self.side);
        match self.chart_of[lod][tri] {
            Some(c) => v.map(|p| {
                let q = self.uv_px(c, p);
                [(q[0] / s) as f32, (q[1] / s) as f32]
            }),
            None => {
                let m = ((s - f64::from(self.hidden_patch) / 2.0) / s) as f32;
                [[m, m]; 3]
            }
        }
    }

    /// Share of the image covered by chart rectangles (the gutter included) and the hidden patch.
    pub fn used_share(&self) -> f64 {
        let used: u64 = self
            .charts
            .iter()
            .map(|c| u64::from(c.w) * u64::from(c.h))
            .sum();
        let hp = u64::from(self.hidden_patch).pow(2);
        (used + hp) as f64 / (f64::from(self.side) * f64::from(self.side))
    }
}

fn centre(t: &[[i32; 2]; 3]) -> [i32; 2] {
    [
        (t[0][0] + t[1][0] + t[2][0]) / 3,
        (t[0][1] + t[1][1] + t[2][1]) / 3,
    ]
}

// ---- Rasterising -----------------------------------------------------------------------

/// What a texel shows: a triangle of a level and the point on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Texel {
    pub lod: u8,
    pub tri: u32,
    pub pos: P,
}

fn div_round(n: i128, d: i128) -> i128 {
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    if n >= 0 {
        (2 * n + d) / (2 * d)
    } else {
        -((-2 * n + d) / (2 * d))
    }
}

/// Rasterise every chart triangle of every level, LOD2 first so LOD0 wins where they share a texel.
pub fn rasterise(levels: &[FlatLevel], atlas: &Atlas) -> Vec<Option<Texel>> {
    let s = atlas.side as usize;
    let mut out: Vec<Option<Texel>> = vec![None; s * s];
    let g = i64::from(atlas.gutter);
    for lod in (0..levels.len()).rev() {
        for (ti, tri) in levels[lod].tris.iter().enumerate() {
            let Some(ci) = atlas.chart_of[lod][ti] else {
                continue;
            };
            let ch = &atlas.charts[ci];
            let t16 = atlas.texel16 * ch.coarse;
            // Corners in 1/32 mm from the chart's corner.
            let c: [[i64; 2]; 3] = tri.v.map(|p| {
                let q = project(ch.axis, ch.sign, p);
                [
                    i64::from(q[0] - ch.rect[0]) * 32,
                    i64::from(q[1] - ch.rect[1]) * 32,
                ]
            });
            let area2 = (c[1][0] - c[0][0]) * (c[2][1] - c[0][1])
                - (c[1][1] - c[0][1]) * (c[2][0] - c[0][0]);
            if area2 == 0 {
                continue;
            }
            let sgn = area2.signum();
            let span = |a: usize| -> (i64, i64) {
                let lo = c.iter().map(|p| p[a]).min().unwrap_or(0);
                let hi = c.iter().map(|p| p[a]).max().unwrap_or(0);
                let l = (lo.div_euclid(2 * t16) - 1).max(-g);
                // The chart's own extent along this axis (a tall chart is not as wide as it is high).
                let size = if a == 0 { ch.w } else { ch.h };
                let h = (hi.div_euclid(2 * t16) + 1).min(i64::from(size) - g - 1);
                (l, h)
            };
            let (x0, x1) = span(0);
            let (y0, y1) = span(1);
            for ly in y0..=y1 {
                for lx in x0..=x1 {
                    let p = [(2 * lx + 1) * t16, (2 * ly + 1) * t16];
                    let e = |a: [i64; 2], b: [i64; 2]| {
                        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
                    };
                    let w = [e(c[1], c[2]), e(c[2], c[0]), e(c[0], c[1])];
                    if w.iter().any(|&v| v * sgn < 0) {
                        continue;
                    }
                    let pos = [0, 1, 2].map(|k| {
                        let num: i128 = (0..3)
                            .map(|i| i128::from(w[i]) * i128::from(tri.v[i][k]))
                            .sum();
                        div_round(num, i128::from(area2)) as i32
                    });
                    let px = i64::from(ch.x) + g + lx;
                    let py = i64::from(ch.y) + g + ly;
                    out[py as usize * s + px as usize] = Some(Texel {
                        lod: lod as u8,
                        tri: ti as u32,
                        pos,
                    });
                }
            }
        }
    }
    out
}
