//! Design sheets (WP11.12g): the ratios a model must keep so it looks like its concept art.
//!
//! A sheet (`assets/design/sheets/<stem>.ron`) is written by hand from the concept image of the
//! unit (`docs/pipeline/likeness.md`) and says how long, wide and high the body is relative to its
//! length, where the turret and the wheels sit, how long the barrel is and how many road wheels
//! there are. [`measure`] reads the same numbers off a generated [`Model`] (level 0, integer
//! millimetres) and [`compare`] lists every number that is off by more than the sheet's tolerance.
//! All integer maths. A sheet describes the **body**: everything except the subtree named
//! [`BARREL_NODE`], so a barrel that grows does not make the hull "longer".

use serde::Deserialize;

use crate::kit::{Model, Node, Tri};
use crate::palette::slot::METAL;

/// The node whose subtree is left out of the body box and measured on its own.
pub const BARREL_NODE: &str = "barrel";
/// The node whose origin is the turret position.
pub const TURRET_NODE: &str = "turret";

/// One design sheet. Every length is a ratio: `lwh` as three integers (only their ratios count),
/// the others in permille of the body length.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    /// The model stem this sheet describes.
    pub id: String,
    /// The concept image it was drawn from, relative to the concept folder (never in the repo).
    pub concept: String,
    /// Relative tolerance of the ratios and absolute tolerance of the positions, in permille.
    pub tolerance_permille: i64,
    /// Length : width : height of the body box (barrel left out); length is X, width Z, height Y.
    pub lwh: (i64, i64, i64),
    /// Turret origin along the body length, from the box centre, permille of the length.
    pub turret_x_permille: Option<i64>,
    /// Barrel length (its own X extent) in permille of the body length.
    pub barrel_permille: Option<i64>,
    /// Road wheels on one side (level 0 wheel discs of the largest size).
    pub road_wheels: Option<u32>,
    /// First and last road-wheel centre along the length, from the box centre, in permille.
    pub wheel_x_permille: Option<(i64, i64)>,
    /// Roof pitch in degrees (buildings). Not measurable yet: a sheet that sets it fails to compare.
    pub roof_pitch_deg: Option<i64>,
}

impl Sheet {
    /// Parse a sheet.
    ///
    /// # Errors
    /// The RON error text.
    pub fn parse(text: &str) -> Result<Self, String> {
        ron::from_str(text).map_err(|e| e.to_string())
    }
}

/// What [`measure`] reads off a model, in the units of [`Sheet`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Measured {
    /// Body box in millimetres: X, Y, Z extent.
    pub size_mm: [i64; 3],
    pub turret_x_permille: Option<i64>,
    pub barrel_permille: Option<i64>,
    pub road_wheels: u32,
    pub wheel_x_permille: Option<(i64, i64)>,
}

fn collect(node: &Node, origin: [i64; 3], skip: Option<&str>, out: &mut Vec<Tri>) {
    if skip == Some(node.name.as_str()) {
        return;
    }
    let o = [
        origin[0] + i64::from(node.at[0]),
        origin[1] + i64::from(node.at[1]),
        origin[2] + i64::from(node.at[2]),
    ];
    let d = [o[0] as i32, o[1] as i32, o[2] as i32];
    out.extend(node.mesh.clone().moved(d).tris);
    for c in &node.children {
        collect(c, o, skip, out);
    }
}

fn world_origin(node: &Node, origin: [i64; 3], name: &str) -> Option<[i64; 3]> {
    let o = [
        origin[0] + i64::from(node.at[0]),
        origin[1] + i64::from(node.at[1]),
        origin[2] + i64::from(node.at[2]),
    ];
    if node.name == name {
        return Some(o);
    }
    node.children.iter().find_map(|c| world_origin(c, o, name))
}

fn extent(tris: &[Tri], axis: usize) -> (i64, i64) {
    let mut lo = i64::MAX;
    let mut hi = i64::MIN;
    for t in tris {
        for v in &t.v {
            lo = lo.min(i64::from(v[axis]));
            hi = hi.max(i64::from(v[axis]));
        }
    }
    (lo, hi)
}

/// Permille of `num / den`, rounded to nearest.
fn permille(num: i64, den: i64) -> i64 {
    (num * 2000 + den).div_euclid(2 * den)
}

/// Centres (X) of the road wheels on the `+Z` side: the connected metal discs facing `+Z` that are
/// roughly square and at least nine tenths of the largest one. Hubs and small fittings drop out
/// because they are smaller. Sorted.
fn wheel_centres(tris: &[Tri]) -> Vec<i64> {
    let discs: Vec<&Tri> = tris
        .iter()
        .filter(|t| {
            let n = t.normal();
            let (nx, ny, nz) = (i128::from(n[0]), i128::from(n[1]), i128::from(n[2]));
            t.mat == METAL && nz > 0 && 100 * nz * nz >= 99 * (nx * nx + ny * ny + nz * nz)
        })
        .collect();
    // Connected components by shared corners (union-find on triangle indices).
    let mut parent: Vec<usize> = (0..discs.len()).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut seen: std::collections::BTreeMap<[i32; 3], usize> = std::collections::BTreeMap::new();
    for (i, t) in discs.iter().enumerate() {
        for v in &t.v {
            if let Some(&j) = seen.get(v) {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                parent[a] = b;
            } else {
                seen.insert(*v, i);
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<&Tri>> =
        std::collections::BTreeMap::new();
    for (i, t) in discs.iter().enumerate() {
        groups.entry(root(&mut parent, i)).or_default().push(t);
    }
    // (diameter, centre x) of every roughly square group of at least three triangles.
    let mut round: Vec<(i64, i64)> = Vec::new();
    for g in groups.values() {
        if g.len() < 3 {
            continue;
        }
        let owned: Vec<Tri> = g.iter().map(|t| **t).collect();
        let (x0, x1) = extent(&owned, 0);
        let (y0, y1) = extent(&owned, 1);
        let (w, h) = (x1 - x0, y1 - y0);
        if w > 0 && (w - h).abs() * 10 <= w {
            round.push((w, (x0 + x1) / 2));
        }
    }
    let Some(max) = round.iter().map(|r| r.0).max() else {
        return Vec::new();
    };
    let mut xs: Vec<i64> = round
        .into_iter()
        .filter(|r| r.0 * 10 >= max * 9)
        .map(|r| r.1)
        .collect();
    xs.sort_unstable();
    xs
}

/// Measure level 0 of a model.
///
/// # Panics
/// When the body is empty.
pub fn measure(model: &Model) -> Measured {
    let root = &model.lods[0];
    let mut body = Vec::new();
    collect(root, [0; 3], Some(BARREL_NODE), &mut body);
    assert!(!body.is_empty(), "{}: empty body", model.stem);
    let (x0, x1) = extent(&body, 0);
    let (y0, y1) = extent(&body, 1);
    let (z0, z1) = extent(&body, 2);
    let (len, centre) = (x1 - x0, (x0 + x1) / 2);
    let turret_x_permille =
        world_origin(root, [0; 3], TURRET_NODE).map(|o| permille(o[0] - centre, len));
    // A barrel node without a mesh (the harvester's empty joint) has no length to measure.
    let barrel_permille = world_origin(root, [0; 3], BARREL_NODE).and_then(|_| {
        let mut b = Vec::new();
        let n = root.find(BARREL_NODE).expect("found above");
        collect(n, [0; 3], None, &mut b);
        if b.is_empty() {
            return None;
        }
        let (a, c) = extent(&b, 0);
        Some(permille(c - a, len))
    });
    let wheels = wheel_centres(&body);
    Measured {
        size_mm: [len, y1 - y0, z1 - z0],
        turret_x_permille,
        barrel_permille,
        road_wheels: wheels.len() as u32,
        wheel_x_permille: wheels
            .first()
            .zip(wheels.last())
            .map(|(a, b)| (permille(a - centre, len), permille(b - centre, len))),
    }
}

fn off_ratio(what: &str, want: i64, got: i64, tol: i64, out: &mut Vec<String>) {
    // |got - want| <= want * tol / 1000, exact in integers.
    if (got - want).abs() * 1000 > want.abs() * tol {
        out.push(format!(
            "{what}: sheet {want}, model {got} (more than {} per mille apart)",
            tol
        ));
    }
}

fn off_position(what: &str, want: i64, got: i64, tol: i64, out: &mut Vec<String>) {
    if (got - want).abs() > tol {
        out.push(format!(
            "{what}: sheet {want}, model {got} (tolerance {tol} permille of the length)"
        ));
    }
}

/// Every number of `sheet` the measured model does not keep. Empty means the model matches.
/// Ratios (width, height, barrel length) are relative within `tolerance_permille`; positions are
/// absolute within `tolerance_permille` of the length; counts are exact.
pub fn compare(sheet: &Sheet, m: &Measured) -> Vec<String> {
    let mut out = Vec::new();
    let t = sheet.tolerance_permille;
    let (l, w, h) = sheet.lwh;
    off_ratio(
        "width / length",
        permille(w, l),
        permille(m.size_mm[2], m.size_mm[0]),
        t,
        &mut out,
    );
    off_ratio(
        "height / length",
        permille(h, l),
        permille(m.size_mm[1], m.size_mm[0]),
        t,
        &mut out,
    );
    if let Some(want) = sheet.turret_x_permille {
        match m.turret_x_permille {
            Some(got) => off_position("turret position", want, got, t, &mut out),
            None => out.push("turret position: the model has no turret node".into()),
        }
    }
    if let Some(want) = sheet.barrel_permille {
        match m.barrel_permille {
            Some(got) => off_ratio("barrel length / length", want, got, t, &mut out),
            None => out.push("barrel length: the model has no barrel node".into()),
        }
    }
    if let Some(want) = sheet.road_wheels
        && want != m.road_wheels
    {
        out.push(format!(
            "road wheels: sheet {want}, model {}",
            m.road_wheels
        ));
    }
    if let Some((a, b)) = sheet.wheel_x_permille {
        match m.wheel_x_permille {
            Some((ga, gb)) => {
                off_position("first wheel position", a, ga, t, &mut out);
                off_position("last wheel position", b, gb, t, &mut out);
            }
            None => out.push("wheel positions: the model has no road wheels".into()),
        }
    }
    if sheet.roof_pitch_deg.is_some() {
        out.push("roof pitch: not measurable yet (no building sheet exists)".into());
    }
    out
}
