//! The line the rock of the ground ends on (WP11.20d-2, `docs/rules/ground_dress.md`): the outline of the rock cells rounded
//! off and wandering, never more than [`RockLine::most_m`] from the border of the cells, so that a unit beside the rock stands
//! beside what is drawn. Along a straight side it goes in less far, [`RockLine::in_m`]: under the rock lies bare earth to near its
//! border, and no grass (`between_the_stones_of_a_rock_lies_earth_and_no_grass`). Made once per map; presentation only.
//!
//! `far_from` and `blur` are those of the shore line (`water_map`, WP11.19c), with a shorter sight.

use sf_data::terrain::TerrainLayer;

use crate::terrain_look::RockLine;
use crate::wear::value_noise;

/// Texels, one a metre, along the side of a cell.
const CELL: usize = sf_math::render_bridge::METRES_PER_CELL as usize;
/// The farthest a distance is measured, metres.
const SIGHT_M: usize = 7;

/// How much of the ground is rock by its line, one byte a square metre: 128 on the line, 255 from `soft_m` inside it, 0 from
/// `soft_m` outside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RockShare {
    pub width: u32,
    pub height: u32,
    pub share: Vec<u8>,
}

/// How far the middle of every square metre lies from the nearest one that is `there`, up to [`SIGHT_M`].
fn far_from(there: &[bool], w: usize, h: usize) -> Vec<f32> {
    let sight = SIGHT_M as f32;
    let mut along = vec![sight; w * h];
    for (row, out) in there.chunks(w).zip(along.chunks_mut(w)) {
        let mut scan = |xs: &mut dyn Iterator<Item = usize>| {
            let mut steps = sight + 1.0;
            for x in xs {
                steps = if row[x] { 0.0 } else { steps + 1.0 };
                out[x] = out[x].min((steps - 0.5).max(0.0));
            }
        };
        scan(&mut (0..w));
        scan(&mut (0..w).rev());
    }
    let mut out = vec![sight * sight; w * h];
    for y in 0..h {
        for k in y.saturating_sub(SIGHT_M)..(y + SIGHT_M + 1).min(h) {
            let up = (k.abs_diff(y) as f32 - 0.5).max(0.0);
            let near = &along[k * w..(k + 1) * w];
            for (o, a) in out[y * w..(y + 1) * w].iter_mut().zip(near) {
                *o = o.min(a * a + up * up);
            }
        }
    }
    out.iter().map(|v| v.sqrt()).collect()
}

/// The mean over `2 r + 1` metres each way, thrice: near enough a round blur.
fn blur(v: &mut [f32], w: usize, h: usize, r: usize) {
    let r = r as i64;
    let n = (2 * r + 1) as f32;
    let mut pass = |step: usize, len: usize, starts: &mut dyn Iterator<Item = usize>| {
        let from = v.to_vec();
        for s in starts {
            let at = |i: i64| from[s + (i.clamp(0, len as i64 - 1) as usize) * step];
            let mut sum: f32 = (-r..=r).map(at).sum();
            for i in 0..len as i64 {
                v[s + i as usize * step] = sum / n;
                sum += at(i + r + 1) - at(i - r);
            }
        }
    };
    for _ in 0..3 {
        pass(1, w, &mut (0..h).map(|y| y * w));
        pass(w, h, &mut (0..w));
    }
}

/// The share of the cells `rock` of `layer`; `None` when it has none.
pub fn build(layer: &TerrainLayer, rock: u8, look: &RockLine) -> Option<RockShare> {
    if !layer.ids().contains(&rock) {
        return None;
    }
    let w = layer.width() as usize;
    let (width, height) = (w * CELL, layer.height() as usize * CELL);
    let is: Vec<bool> = (0..width * height)
        .map(|i| layer.ids()[i / width / CELL * w + i % width / CELL] == rock)
        .collect();
    let to_rock = far_from(&is, width, height);
    let not: Vec<bool> = is.iter().map(|r| !r).collect();
    let to_rest = far_from(&not, width, height);
    // How far inside the border of the cells.
    let cells: Vec<f32> = to_rest.iter().zip(&to_rock).map(|(a, b)| a - b).collect();
    let mut line = cells.clone();
    blur(&mut line, width, height, usize::from(look.round_m));
    let share = line.iter().zip(&cells).enumerate().map(|(i, (l, cell))| {
        // Nothing of the line is near here.
        if cell.abs() > 1.0 + look.most_m + look.soft_m {
            return if *cell > 0.0 { 255 } else { 0 };
        }
        let p = [(i % width) as f32 + 0.5, (i / width) as f32 + 0.5];
        // Crossways to the cells, or the wave would keep step with them.
        let q = [p[0] * 0.64 - p[1] * 0.77, p[0] * 0.77 + p[1] * 0.64].map(|v| v / look.wave_m);
        let slow = 0.6 * value_noise(q[0] + 23.0, q[1] + 7.0)
            + 0.4 * value_noise(q[0] * 2.6 + 3.0, q[1] * 2.6 + 57.0);
        // About the middle between the farthest in and the farthest out.
        let out = 0.5 * (look.most_m - look.in_m) + 2.0 * look.wander_m * (slow - 0.5);
        let at =
            (l + out.clamp(-look.in_m, look.most_m)).clamp(cell - look.most_m, cell + look.most_m);
        ((0.5 + 0.5 * at / look.soft_m).clamp(0.0, 1.0) * 255.0).round() as u8
    });
    Some(RockShare {
        width: width as u32,
        height: height as u32,
        share: share.collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look() -> RockLine {
        crate::terrain_look::TerrainLooks::embedded()
            .rock()
            .expect("the shipped look has rock")
            .line
    }

    fn layer() -> TerrainLayer {
        let rock = |x: i32, y: i32| (4..9).contains(&x) && (3..7).contains(&y) || (x, y) == (12, 9);
        let ids = (0..16 * 12).map(|i| if rock(i % 16, i / 16) { 3 } else { 0 });
        TerrainLayer::new(16, 12, ids.collect()).unwrap()
    }

    #[test]
    fn a_map_without_rock_has_no_line() {
        assert_eq!(build(&layer(), 7, &look()), None);
    }

    /// The line keeps to the cells: what is farther than `most_m + soft_m` inside or outside them is all rock or none, and the
    /// line itself (half) is never farther off than `most_m`.
    #[test]
    fn the_line_stays_by_the_border_of_the_cells() {
        let (l, layer) = (look(), layer());
        let s = build(&layer, 3, &l).unwrap();
        assert_eq!((s.width, s.height), (64, 48));
        let mut moved = 0;
        for z in 0..48u32 {
            for x in 0..64u32 {
                let v = s.share[(z * 64 + x) as usize];
                let near = |r: i32, is: bool| {
                    (-r..=r).any(|dz| {
                        (-r..=r).any(|dx| {
                            let c = |v: u32, d: i32| (v as i32 + d).div_euclid(4);
                            let id = layer.get(c(x, dx).max(0) as u32, c(z, dz).max(0) as u32);
                            (id == Some(3)) == is
                        })
                    })
                };
                let here = layer.get(x / 4, z / 4) == Some(3);
                let far = (l.most_m + l.soft_m).ceil() as i32;
                if !near(far, !here) {
                    assert_eq!(v, if here { 255 } else { 0 }, "{x} {z}");
                }
                if !near(l.most_m.ceil() as i32, !here) {
                    assert_eq!(v >= 128, here, "{x} {z}: {v}");
                }
                moved += u32::from((v >= 128) != here);
            }
        }
        // The square corners at least are gone.
        assert!(
            moved >= 8,
            "{moved} square metres on the other side of the line"
        );
    }
}
