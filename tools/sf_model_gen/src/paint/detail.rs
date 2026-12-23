//! The detail image (WP11.11h): per texel a tangent-space normal (x, y), a roughness and a metal
//! value, the second image of a painted model. The engine reads it as the material's `normalTexture`
//! (`docs/rules/surface_look.md`: R, G = normal x, y with y up in the picture, B = roughness, A = metal,
//! linear, the size of the base-colour image).
//!
//! Like the colour it is a pure function of where the texel is on the model (position, the normal and
//! material of its triangle, the distance to hard edges): never of the image position or a light
//! direction. The roughness and metal come from the material's role, varied by a cast grain, and
//! where the base-colour layer chips the paint off an edge bare steel shows. The normal is the slope of
//! a height field (rivets, weld beads and track-link gaps of [`VehicleLayers`], plus the grain),
//! differenced across the neighbouring texels **of the same chart** (a chart edge is never
//! differenced over: the neighbour there is another surface). Integers only, so the bytes are the
//! same on every platform. The numbers are in `assets/design/model_paint_detail.ron`.

use serde::Deserialize;

use super::Painter;
use super::charts::isqrt;
use super::layers::{Ctx, Role, TriInfo, along_edge, line_distance, role_name};
use super::noise::{eased, fbm, ramp};
use crate::kit::P;

/// The shipped file.
pub const DETAIL_RON: &str = include_str!("../../../../assets/design/model_paint_detail.ron");

/// Roughness, metal and grain of one slot role.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RoleSurface {
    pub slot: String,
    /// Per mille, 0 smooth, 1000 rough.
    pub rough: i32,
    /// Per mille, 0 paint, 1000 bare metal.
    pub metal: i32,
    /// The share of the cast grain this role gets (per mille).
    pub grain: i32,
}

/// The cast grain: value noise on the surface.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Grain {
    pub cell_mm: i32,
    pub height_um: i32,
    /// The roughness varies by this much either way (per mille).
    pub rough_jitter: i32,
}

/// The numbers of the detail image.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DetailLayers {
    pub roles: Vec<RoleSurface>,
    pub outside_rough: i32,
    pub grain: Grain,
    pub rivet_um: i32,
    pub weld_um: i32,
    pub link_gap_um: i32,
    pub link_pin_um: i32,
    pub slope_gain: i32,
    pub wear_metal: i32,
    pub wear_rough: i32,
}

fn within(name: &str, v: i64, lo: i64, hi: i64) -> Result<(), String> {
    if (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} = {v}: must be {lo} to {hi}"))
    }
}

/// The slot roles the table must name, each once.
const ROLES: [&str; 7] = [
    "paint", "paint2", "paint3", "accent", "metal", "rubber", "team",
];

impl DetailLayers {
    /// Parse and range-check the layers.
    ///
    /// # Errors
    /// Text naming the field that does not parse or is out of range.
    pub fn parse(text: &str) -> Result<Self, String> {
        let l: DetailLayers = ron::from_str(text).map_err(|e| e.to_string())?;
        l.check()?;
        Ok(l)
    }

    /// The shipped layers.
    ///
    /// # Panics
    /// When the shipped file is wrong (a test pins it).
    pub fn shipped() -> Self {
        Self::parse(DETAIL_RON).expect("assets/design/model_paint_detail.ron")
    }

    fn check(&self) -> Result<(), String> {
        let pm = |n: &str, v: i32| within(n, i64::from(v), 0, 1000);
        for want in ROLES {
            if self.roles.iter().filter(|r| r.slot == want).count() != 1 {
                return Err(format!("roles: `{want}` must appear exactly once"));
            }
        }
        for r in &self.roles {
            if !ROLES.contains(&r.slot.as_str()) {
                return Err(format!("roles: unknown slot `{}`", r.slot));
            }
            pm("roles.rough", r.rough)?;
            pm("roles.metal", r.metal)?;
            pm("roles.grain", r.grain)?;
        }
        pm("outside_rough", self.outside_rough)?;
        within("grain.cell_mm", i64::from(self.grain.cell_mm), 8, 2000)?;
        within(
            "grain.height_um",
            i64::from(self.grain.height_um),
            0,
            20_000,
        )?;
        pm("grain.rough_jitter", self.grain.rough_jitter)?;
        within("rivet_um", i64::from(self.rivet_um), 0, 20_000)?;
        within("weld_um", i64::from(self.weld_um), 0, 20_000)?;
        within("link_gap_um", i64::from(self.link_gap_um), -20_000, 0)?;
        within("link_pin_um", i64::from(self.link_pin_um), 0, 20_000)?;
        within("slope_gain", i64::from(self.slope_gain), 0, 8000)?;
        pm("wear_metal", self.wear_metal)?;
        pm("wear_rough", self.wear_rough)?;
        Ok(())
    }

    fn role(&self, name: &str) -> &RoleSurface {
        self.roles
            .iter()
            .find(|r| r.slot == name)
            .expect("check() made sure every role is named")
    }
}

/// What the detail image holds for one point of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surface {
    /// The height of the surface above its triangle, micrometres.
    pub height_um: i32,
    /// Per mille.
    pub rough: i32,
    pub metal: i32,
}

impl Ctx {
    /// The role whose roughness and metal the point `pos` of a triangle `ti` takes: a `team` face that
    /// points up (and the paint round it, where the mask grows) is the painted team stripe, a team face
    /// on a side the config's `side_slot`. The same decision as [`Ctx::paint`].
    fn surface_role(&self, pos: P, ti: &TriInfo) -> &'static str {
        let cfg = &self.cfg;
        let role = self.roles[usize::from(ti.mat)];
        let team = ti.n[1] >= cfg.team.min_ny
            && (role == Role::Team
                || (role != Role::Metal && !role.is_ore() && self.near_team(pos)));
        if team {
            "team"
        } else if role == Role::Team {
            role_name(Role::from_name(&cfg.team.side_slot).unwrap_or(Role::Paint2))
        } else if role.is_ore() {
            // Dull and rough like the stowage; the table has no row of its own for a load.
            role_name(Role::Paint3)
        } else {
            role_name(role)
        }
    }

    /// The share (per mille) of chipped paint at `pos`: the same chip as [`Ctx::paint`] (same noise,
    /// same edge distance), so where the colour shows steel the detail says metal.
    fn chip_share(&self, pos: P, ti: &TriInfo, role: Role) -> i32 {
        let cfg = &self.cfg;
        let painted = matches!(
            role,
            Role::Paint | Role::Paint2 | Role::Accent | Role::Paint3
        );
        if !painted || ti.hard.is_empty() {
            return 0;
        }
        let c = &cfg.chip;
        let d = ti
            .hard
            .iter()
            .map(|e| line_distance(pos, e[0], e[1]))
            .min()
            .unwrap_or(i64::MAX);
        if d >= i64::from(c.width_mm) {
            return 0;
        }
        let near = ramp(c.width_mm - d as i32, 0, c.width_mm);
        let nv = if cfg.noise {
            fbm(pos, [c.cell_mm; 3], 2, cfg.seed.wrapping_add(13))
        } else {
            512
        };
        let gate = eased(nv, c.from, c.from + c.gate);
        near * gate / 1000 * c.strength / 1000
    }

    /// The surface of the point `pos` of triangle `ti`: roughness, metal and height.
    pub fn surface(&self, pos: P, ti: &TriInfo, layers: &DetailLayers) -> Surface {
        let cfg = &self.cfg;
        let name = self.surface_role(pos, ti);
        let rs = layers.role(name);
        let role = Role::from_name(name).unwrap_or(Role::Paint);
        // Ore has the stowage's roughness and none of the marks of painted plate.
        let ore = self.roles[usize::from(ti.mat)].is_ore();
        let noise = |cell: i32, octaves: u32, off: u32| -> i32 {
            if cfg.noise {
                fbm(pos, [cell; 3], octaves, cfg.seed.wrapping_add(off))
            } else {
                512
            }
        };
        let g = &layers.grain;
        let grain = noise(g.cell_mm, 2, 61) - 512;
        let mut rough = rs.rough + grain * g.rough_jitter / 512;
        let mut metal = rs.metal;
        let mut height = grain * g.height_um / 512 * rs.grain / 1000;
        // Chipped paint shows bare steel.
        let chip = if ore {
            0
        } else {
            self.chip_share(pos, ti, role)
        };
        if chip > 0 {
            rough += (layers.wear_rough - rough) * chip / 1000;
            metal += (layers.wear_metal - metal) * chip / 1000;
        }
        // The kit's vehicles: rivets, weld beads and track links, where the colour layer puts them.
        if let Some(v) = &cfg.vehicle {
            let plate = !ore
                && matches!(
                    role,
                    Role::Paint | Role::Paint2 | Role::Paint3 | Role::Accent
                );
            if plate {
                let (r, w) = (&v.rivets, &v.weld);
                for e in &ti.hard {
                    let Some((d, t, len)) = along_edge(pos, e[0], e[1]) else {
                        continue;
                    };
                    if len >= i64::from(w.min_edge_mm) && d < i64::from(w.width_mm) {
                        let ripple =
                            if t.rem_euclid(i64::from(w.pitch_mm)) < i64::from(w.pitch_mm) / 2 {
                                1000
                            } else {
                                600
                            };
                        let cone = (1000 - d * 1000 / i64::from(w.width_mm)) as i32;
                        height += layers.weld_um * ripple / 1000 * cone / 1000;
                    }
                    let sp = i64::from(r.spacing_mm);
                    if len >= i64::from(r.min_edge_mm) && t > sp && t < len - sp {
                        let dx = t.rem_euclid(sp) - sp / 2;
                        let dy = d - i64::from(r.inset_mm);
                        let r2 = i64::from(r.radius_mm) * i64::from(r.radius_mm);
                        let d2 = dx * dx + dy * dy;
                        if d2 <= r2 {
                            height += layers.rivet_um * (1000 - (d2 * 1000 / r2) as i32) / 1000;
                        }
                    }
                }
            }
            let l = &v.links;
            if role == Role::Rubber && ti.tone == l.tone && ti.n[0].abs() < 700 {
                let u = i64::from(pos[0]).rem_euclid(i64::from(l.pitch_mm)) as i32;
                if u < l.gap_mm {
                    height += layers.link_gap_um;
                } else if (u - l.pitch_mm / 2).abs() < l.pin_mm / 2 {
                    height += layers.link_pin_um;
                }
            }
        }
        Surface {
            height_um: height,
            rough: rough.clamp(0, 1000),
            metal: metal.clamp(0, 1000),
        }
    }
}

/// A byte from per mille.
fn pm_byte(v: i32) -> u8 {
    ((i64::from(v.clamp(0, 1000)) * 255 + 500) / 1000) as u8
}

/// The byte of a normal component given in per mille of the unit vector (-1000..=1000), `128` = 0.
fn component_byte(v: i64) -> u8 {
    (((v.clamp(-1000, 1000) + 1000) * 255 + 1000) / 2000) as u8
}

/// The normal of a height field from the heights left, right, up and down of a texel (micrometres,
/// `texel_um` apart, a neighbour that is not the same surface passes the texel's own height), as the
/// bytes (x to the right, y up in the picture). `gain` is per mille.
pub fn normal_bytes(
    left: i32,
    right: i32,
    up: i32,
    down: i32,
    texel_um: i64,
    gain: i32,
) -> [u8; 2] {
    // The slope, per mille: dh / dx = (right - left) / (2 texels).
    let slope = |a: i32, b: i32| -> i64 {
        i64::from(b - a) * 1000 / (2 * texel_um.max(1)) * i64::from(gain) / 1000
    };
    // n = (-dh/dx, -dh/dy_up, 1) with dh/dy_up = (up - down) / 2 texels.
    let (nx, ny) = (-slope(left, right), -slope(down, up));
    let len = isqrt(i128::from(nx * nx + ny * ny + 1_000_000)) as i64;
    [
        component_byte(nx * 1000 / len.max(1)),
        component_byte(ny * 1000 / len.max(1)),
    ]
}

impl Painter {
    /// The detail image: `side * side * 4` bytes (R, G = normal x, y, B = roughness, A = metal), top row
    /// first. A texel no triangle covers takes the nearest painted one's values within `dilate_steps` (so
    /// the filtered edge of a chart does not blend in a flat default) and the neutral
    /// `(flat, outside_rough, 0)` beyond.
    pub fn detail_image(&self, layers: &DetailLayers) -> Vec<u8> {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
        self.detail_image_on(layers, threads)
    }

    /// [`Self::detail_image`] on `threads` threads (at least one). Every texel is a function of its own
    /// surface and the chunks are joined in order, so the bytes do not depend on the count
    /// (`tests/paint_detail.rs` compares one thread with three and with eight).
    pub fn detail_image_on(&self, layers: &DetailLayers, threads: usize) -> Vec<u8> {
        let threads = threads.max(1);
        let cfg = &self.ctx.cfg;
        let s = cfg.side as usize;
        let todo: Vec<usize> = (0..s * s).filter(|&i| self.texels[i].is_some()).collect();
        let chunk = todo.len().div_ceil(threads).max(1);
        let parts: Vec<Vec<Surface>> = std::thread::scope(|sc| {
            let handles: Vec<_> = todo
                .chunks(chunk)
                .map(|ids| {
                    sc.spawn(move || {
                        ids.iter()
                            .map(|&i| {
                                let t = self.texels[i].expect("covered");
                                let info = &self.infos[usize::from(t.lod)][t.tri as usize];
                                self.ctx.surface(t.pos, info, layers)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("a painter thread panicked"))
                .collect()
        });
        let mut surf: Vec<Option<Surface>> = vec![None; s * s];
        for (&i, p) in todo.iter().zip(parts.iter().flatten()) {
            surf[i] = Some(*p);
        }
        // The chart of every covered texel: the neighbours are differenced only inside one.
        let chart = |i: usize| -> Option<usize> {
            self.texels[i].and_then(|t| self.atlas.chart_of[usize::from(t.lod)][t.tri as usize])
        };
        let texel_um = self.atlas.texel16 * 1000 / 16;
        let mut out = vec![0u8; s * s * 4];
        for i in 0..s * s {
            out[i * 4..i * 4 + 4].copy_from_slice(&[128, 128, pm_byte(layers.outside_rough), 0]);
        }
        for y in 0..s {
            for x in 0..s {
                let i = y * s + x;
                let Some(me) = surf[i] else { continue };
                let c = chart(i);
                // The height of the neighbour, or the texel's own where it is not the same surface.
                let h = |dx: isize, dy: isize| -> i32 {
                    let (nx, ny) = (x as isize + dx, y as isize + dy);
                    if nx < 0 || ny < 0 || nx >= s as isize || ny >= s as isize {
                        return me.height_um;
                    }
                    let j = ny as usize * s + nx as usize;
                    match surf[j] {
                        Some(o) if chart(j) == c => o.height_um,
                        _ => me.height_um,
                    }
                };
                let n = normal_bytes(
                    h(-1, 0),
                    h(1, 0),
                    h(0, -1),
                    h(0, 1),
                    texel_um,
                    layers.slope_gain,
                );
                out[i * 4..i * 4 + 4].copy_from_slice(&[
                    n[0],
                    n[1],
                    pm_byte(me.rough),
                    pm_byte(me.metal),
                ]);
            }
        }
        // Dilation: ring by ring, an unpainted texel next to a painted one takes the values of the first
        // painted neighbour in a fixed scan order.
        let mut reached: Vec<bool> = surf.iter().map(Option::is_some).collect();
        for _ in 0..cfg.dilate_steps {
            let mut next = out.clone();
            let mut next_reached = reached.clone();
            for y in 0..s {
                for x in 0..s {
                    if reached[y * s + x] {
                        continue;
                    }
                    'scan: for dy in -1isize..=1 {
                        for dx in -1isize..=1 {
                            let (nx, ny) = (x as isize + dx, y as isize + dy);
                            if (dx, dy) == (0, 0)
                                || nx < 0
                                || ny < 0
                                || nx >= s as isize
                                || ny >= s as isize
                            {
                                continue;
                            }
                            let j = ny as usize * s + nx as usize;
                            if reached[j] {
                                let i = y * s + x;
                                next[i * 4..i * 4 + 4].copy_from_slice(&out[j * 4..j * 4 + 4]);
                                next_reached[i] = true;
                                break 'scan;
                            }
                        }
                    }
                }
            }
            out = next;
            reached = next_reached;
        }
        // The hidden patch is flat and neutral.
        let hp = cfg.hidden_patch as usize;
        for y in s - hp..s {
            for x in s - hp..s {
                let i = (y * s + x) * 4;
                out[i..i + 4].copy_from_slice(&[128, 128, pm_byte(layers.outside_rough), 0]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_height_field_is_the_flat_normal() {
        assert_eq!(normal_bytes(100, 100, 100, 100, 50_000, 1000), [128, 128]);
    }

    #[test]
    fn the_normal_leans_away_from_a_rise() {
        // Higher to the left of the texel: the normal leans right (+x), a larger R.
        let [x, y] = normal_bytes(2_000, 0, 0, 0, 1000, 1000);
        assert!(x > 128 + 40 && y == 128, "{x} {y}");
        // Higher above the texel: the surface slopes up towards the top of the picture and away from
        // the viewer, so the normal leans down (-y): a smaller G.
        let [x, y] = normal_bytes(0, 0, 2_000, 0, 1000, 1000);
        assert!(y < 128 - 40 && x == 128, "{x} {y}");
        // Higher below: leans up, a larger G.
        let [_, y] = normal_bytes(0, 0, 0, 2_000, 1000, 1000);
        assert!(y > 128 + 40);
        // The gain scales the lean, zero flattens it.
        let [x2, _] = normal_bytes(2_000, 0, 0, 0, 1000, 2000);
        let [x1, _] = normal_bytes(2_000, 0, 0, 0, 1000, 1000);
        assert!(x2 > x1);
        assert_eq!(normal_bytes(2_000, 0, 0, 0, 1000, 0), [128, 128]);
    }

    #[test]
    fn the_shipped_numbers_are_pinned() {
        let l = DetailLayers::shipped();
        let r = |s: &str| {
            let r = l.role(s);
            (r.rough, r.metal, r.grain)
        };
        assert_eq!(r("paint"), (720, 0, 800));
        assert_eq!(r("paint2"), (740, 0, 800));
        assert_eq!(r("paint3"), (780, 0, 800));
        assert_eq!(r("accent"), (620, 150, 600));
        assert_eq!(r("metal"), (380, 1000, 400));
        assert_eq!(r("rubber"), (920, 0, 1000));
        assert_eq!(r("team"), (650, 0, 600));
        assert_eq!(l.outside_rough, 800);
        assert_eq!(
            l.grain,
            Grain {
                cell_mm: 40,
                height_um: 1600,
                rough_jitter: 90
            }
        );
        assert_eq!(
            (l.rivet_um, l.weld_um, l.link_gap_um, l.link_pin_um),
            (4000, 3200, -5000, 2500)
        );
        assert_eq!(
            (l.slope_gain, l.wear_metal, l.wear_rough),
            (5000, 1000, 300)
        );
    }

    #[test]
    fn a_broken_file_is_refused() {
        let good = DETAIL_RON;
        let bad = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            DetailLayers::parse(&good.replacen(from, to, 1))
        };
        assert!(bad("rough: 720", "rough: 1500").is_err());
        assert!(bad("metal: 1000, grain: 400", "metal: -1, grain: 400").is_err());
        assert!(bad("slope_gain: 5000", "slope_gain: 9000").is_err());
        assert!(bad("link_gap_um: -5000", "link_gap_um: 5000").is_err());
        assert!(bad("cell_mm: 40", "cell_mm: 1").is_err());
        assert!(bad("(slot: \"rubber\", rough: 920, metal: 0, grain: 1000),", "").is_err());
        assert!(bad("slot: \"rubber\"", "slot: \"paint\"").is_err());
        assert!(bad("outside_rough: 800", "outside_rough_x: 800").is_err());
    }
}
