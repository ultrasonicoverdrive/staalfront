//! A small bounding volume hierarchy of triangles for the ambient-occlusion rays. Built by a median
//! split on the longest axis of the centroids (sorted by an integer key and the triangle index, so
//! the tree is the same on every platform); traversed with the slab test and Moeller-Trumbore using
//! only `+ - * /` on `f32`, which IEEE 754 rounds the same everywhere.

type V = [f32; 3];

const LEAF: usize = 4;

struct Node {
    lo: V,
    hi: V,
    /// Leaf: first triangle; inner: index of the second child (the first is the next node).
    a: u32,
    /// Leaf: triangle count; inner: 0.
    n: u32,
}

struct Tri {
    a: V,
    e1: V,
    e2: V,
}

pub struct Bvh {
    nodes: Vec<Node>,
    tris: Vec<Tri>,
}

fn v(p: [i32; 3]) -> V {
    [p[0] as f32, p[1] as f32, p[2] as f32]
}

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Bvh {
    /// The hierarchy of triangles given by their integer corners.
    pub fn build(tris: &[[[i32; 3]; 3]]) -> Self {
        let mut order: Vec<usize> = (0..tris.len()).collect();
        let centroid = |i: usize| -> [i64; 3] {
            [0, 1, 2].map(|a| tris[i].iter().map(|p| i64::from(p[a])).sum::<i64>())
        };
        let mut nodes = Vec::new();
        Self::split(tris, &mut order, 0, tris.len(), &centroid, &mut nodes);
        let tris = order
            .iter()
            .map(|&i| {
                let [a, b, c] = tris[i].map(v);
                Tri {
                    a,
                    e1: sub(b, a),
                    e2: sub(c, a),
                }
            })
            .collect();
        Self { nodes, tris }
    }

    fn split(
        tris: &[[[i32; 3]; 3]],
        order: &mut [usize],
        from: usize,
        to: usize,
        centroid: &impl Fn(usize) -> [i64; 3],
        nodes: &mut Vec<Node>,
    ) -> usize {
        let idx = nodes.len();
        let mut lo = [i32::MAX; 3];
        let mut hi = [i32::MIN; 3];
        for &t in &order[from..to] {
            for p in tris[t] {
                for a in 0..3 {
                    lo[a] = lo[a].min(p[a]);
                    hi[a] = hi[a].max(p[a]);
                }
            }
        }
        nodes.push(Node {
            lo: v(lo),
            hi: v(hi),
            a: from as u32,
            n: (to - from) as u32,
        });
        if to - from <= LEAF {
            return idx;
        }
        let mut clo = [i64::MAX; 3];
        let mut chi = [i64::MIN; 3];
        for &t in &order[from..to] {
            let c = centroid(t);
            for a in 0..3 {
                clo[a] = clo[a].min(c[a]);
                chi[a] = chi[a].max(c[a]);
            }
        }
        let axis = (0..3)
            .max_by_key(|&a| (chi[a] - clo[a], 3 - a))
            .unwrap_or(0);
        order[from..to].sort_by_key(|&t| (centroid(t)[axis], t));
        let mid = (from + to) / 2;
        Self::split(tris, order, from, mid, centroid, nodes);
        let second = Self::split(tris, order, mid, to, centroid, nodes);
        nodes[idx].a = second as u32;
        nodes[idx].n = 0;
        idx
    }

    /// The distance to the nearest hit of the ray `o + t d` with `min_t < t < max_t`, if any.
    pub fn nearest(&self, o: V, d: V, min_t: f32, max_t: f32) -> Option<f32> {
        // A zero component would make 0 * inf; a tiny one only widens the slab test.
        let inv = d.map(|c| 1.0 / if c.abs() < 1e-9 { 1e-9 } else { c });
        let mut best = max_t;
        let mut hit = false;
        let mut stack = [0u32; 64];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let at = stack[sp];
            let node = &self.nodes[at as usize];
            // Slab test against the box and the best distance so far.
            let (mut t0, mut t1) = (0.0f32, best);
            for a in 0..3 {
                let ta = (node.lo[a] - o[a]) * inv[a];
                let tb = (node.hi[a] - o[a]) * inv[a];
                let (near, far) = if ta < tb { (ta, tb) } else { (tb, ta) };
                t0 = t0.max(near);
                t1 = t1.min(far);
            }
            if t0 > t1 {
                continue;
            }
            if node.n > 0 {
                for t in &self.tris[node.a as usize..(node.a + node.n) as usize] {
                    if let Some(h) = intersect(o, d, t)
                        && h > min_t
                        && h < best
                    {
                        best = h;
                        hit = true;
                    }
                }
            } else {
                // The nearer-in-order child is not sorted: both are pushed, the box test and the
                // best distance so far cut the far one.
                stack[sp] = node.a;
                stack[sp + 1] = at + 1;
                sp += 2;
            }
        }
        hit.then_some(best)
    }

    /// Triangles in the hierarchy.
    pub fn len(&self) -> usize {
        self.tris.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tris.is_empty()
    }
}

fn intersect(o: V, d: V, t: &Tri) -> Option<f32> {
    let p = cross(d, t.e2);
    let det = dot(t.e1, p);
    if det.abs() < 1e-6 {
        return None;
    }
    let inv = 1.0 / det;
    let s = sub(o, t.a);
    let u = dot(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, t.e1);
    let w = dot(d, q) * inv;
    if w < 0.0 || u + w > 1.0 {
        return None;
    }
    Some(dot(t.e2, q) * inv)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(y: i32, half: i32) -> [[[i32; 3]; 3]; 2] {
        [
            [[-half, y, -half], [half, y, -half], [half, y, half]],
            [[-half, y, -half], [half, y, half], [-half, y, half]],
        ]
    }

    #[test]
    fn a_ray_hits_the_nearest_plane_and_misses_beside_it() {
        let mut tris = Vec::new();
        for (i, y) in [100, 300, 500, 700, 900, 1100].iter().enumerate() {
            tris.extend(quad(*y, 1000 + i as i32));
        }
        let bvh = Bvh::build(&tris);
        assert_eq!(bvh.len(), 12);
        let up = bvh.nearest([10.0, 0.0, 20.0], [0.0, 1.0, 0.0], 0.5, 5000.0);
        assert_eq!(up, Some(100.0));
        let down = bvh.nearest([10.0, 2000.0, 20.0], [0.0, -1.0, 0.0], 0.5, 5000.0);
        assert_eq!(down, Some(900.0));
        assert_eq!(
            bvh.nearest([5000.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.5, 5000.0),
            None
        );
        assert_eq!(
            bvh.nearest([10.0, 0.0, 20.0], [0.0, 1.0, 0.0], 0.5, 50.0),
            None
        );
    }
}
