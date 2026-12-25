//! The paint of a burnt-out vehicle (WP11.12n-2): in place of every colour layer of [`super::layers`] a wreck gets rust,
//! flakes of bleached paint, bare steel on the edges, ash on what points up and soot round the holes the fire came out
//! of. There is no team mask: the alpha is 255 everywhere. Numbers in `assets/design/wreck_v6.ron`. Set by a wreck
//! recipe alone ([`super::Config::burnt`]), so every other model paints as before.

use serde::Deserialize;

use super::layers::{Ctx, Role, TriInfo, line_distance, vehicle_marks};
use super::noise::{eased, fbm, ramp};
use crate::kit::{P, PLAIN};

type Rgb = [u8; 3];

/// The numbers of the burnt paint, see the file.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Burnt {
    pub hole_tone: u16,
    pub hole: Rgb,
    pub rust: [Rgb; 3],
    pub rust_cell_mm: i32,
    pub rust_fine_mm: i32,
    /// The bleached rest of the paint, from the model's own look.
    #[serde(skip)]
    pub paint: Rgb,
    pub paint_cell_mm: i32,
    pub paint_from: i32,
    pub paint_ramp: i32,
    pub paint_strength: i32,
    pub steel: Rgb,
    pub steel_mm: i32,
    pub steel_cell_mm: i32,
    pub steel_from: i32,
    pub steel_strength: i32,
    pub steel_in_soot: i32,
    pub ash: Rgb,
    pub ash_cell_mm: i32,
    pub ash_from: i32,
    pub ash_ramp: i32,
    pub ash_strength: i32,
    pub soot: Rgb,
    pub soot_cell_mm: i32,
    pub soot_strength: i32,
    pub torn_soot: i32,
    pub gear: Rgb,
    pub metal: Rgb,
    /// Where the fire came out, in model space, and how far its soot reaches: from the recipe.
    #[serde(skip)]
    pub spots: Vec<(P, i32)>,
    /// A node whose faces that look down get paint too, below this height in model space: the turret that may lie tipped
    /// beside its hull. From the recipe.
    #[serde(skip)]
    pub under: Option<(String, i32)>,
}

impl Burnt {
    /// Range-check the numbers.
    ///
    /// # Errors
    /// Text naming the field that is out of range.
    pub fn check(&self) -> Result<(), String> {
        let within = |n: &str, v: i32, lo: i32, hi: i32| {
            if (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("burnt.{n} = {v}: must be {lo} to {hi}"))
            }
        };
        within("hole_tone", i32::from(self.hole_tone), 1, 400)?;
        for (n, v) in [
            ("rust_cell_mm", self.rust_cell_mm),
            ("rust_fine_mm", self.rust_fine_mm),
            ("paint_cell_mm", self.paint_cell_mm),
            ("steel_cell_mm", self.steel_cell_mm),
            ("ash_cell_mm", self.ash_cell_mm),
            ("soot_cell_mm", self.soot_cell_mm),
        ] {
            within(n, v, 20, 8000)?;
        }
        for (n, v) in [
            ("paint_from", self.paint_from),
            ("steel_from", self.steel_from),
            ("ash_from", self.ash_from),
        ] {
            within(n, v, 0, 1023)?;
        }
        within("paint_ramp", self.paint_ramp, 1, 1023)?;
        within("ash_ramp", self.ash_ramp, 1, 1023)?;
        within("steel_mm", self.steel_mm, 1, 300)?;
        for (n, v) in [
            ("paint_strength", self.paint_strength),
            ("steel_strength", self.steel_strength),
            ("steel_in_soot", self.steel_in_soot),
            ("ash_strength", self.ash_strength),
            ("soot_strength", self.soot_strength),
            ("torn_soot", self.torn_soot),
        ] {
            within(n, v, 0, 1000)?;
        }
        Ok(())
    }
}

fn mix(a: [i32; 3], b: Rgb, t: i32) -> [i32; 3] {
    [0, 1, 2].map(|k| a[k] + (i32::from(b[k]) - a[k]) * t / 1000)
}

fn distance(a: P, b: P) -> i32 {
    let d = [0, 1, 2].map(|k| i64::from(a[k] - b[k]));
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).isqrt() as i32
}

impl Ctx {
    /// The colour of a point of a wreck, with the occlusion measured there.
    pub(super) fn paint_burnt(&self, b: &Burnt, pos: P, ti: &TriInfo, ao: (i32, i32)) -> [u8; 4] {
        let cfg = &self.cfg;
        if ti.tone <= b.hole_tone {
            return [b.hole[0], b.hole[1], b.hole[2], 255];
        }
        let n = |cell: i32, oct: u32, off: u32| -> i32 {
            if cfg.noise {
                fbm(pos, [cell; 3], oct, cfg.seed.wrapping_add(off))
            } else {
                512
            }
        };
        let role = self.roles[usize::from(ti.mat)];
        let up = ti.n[1];

        // Rust: a slow noise and a fine one together pick between the three.
        let r = (n(b.rust_cell_mm, 3, 101) * 6 + n(b.rust_fine_mm, 3, 102) * 4) / 10;
        let mut base = mix(b.rust[0].map(i32::from), b.rust[1], eased(r, 300, 520));
        base = mix(base, b.rust[2], eased(r, 520, 740));
        match role {
            Role::Rubber => base = mix(base, b.gear, 650),
            Role::Metal => base = mix(base, b.metal, 600),
            _ => {
                // What is left of the paint, in flakes.
                let f = (n(b.paint_cell_mm, 3, 103) * 7 + n(b.rust_fine_mm, 2, 104) * 3) / 10;
                let a = ramp(f, b.paint_from, b.paint_from + b.paint_ramp);
                base = mix(base, b.paint, a * b.paint_strength / 1000);
            }
        }
        base = base.map(|c| c * i32::from(ti.tone) / 1000);
        let fine = n(70, 2, 105);
        base = base.map(|c| c * (1000 + (fine - 512) * 220 / 512) / 1000);
        if let Some(v) = &cfg.vehicle {
            base = vehicle_marks(v, pos, ti, role, base);
        }

        // Mud from the ground up.
        let m = &cfg.mud;
        let ragged = pos[1] + (n(m.cell_mm, 2, 9) - 512) * m.ragged_mm / 512;
        let a = ramp(m.height_mm - ragged, 0, m.height_mm) * m.strength / 1600;
        base = mix(base, m.colour, a);

        // Soot, thickest at the hole, torn at its border by a noise; what points up holds more of it than a wall.
        let torn = (n(b.soot_cell_mm, 3, 106) - 512) * 700 / 512;
        let mut soot = 0;
        for (at, reach) in &b.spots {
            let near = 1000 - i64::from(distance(*at, pos)) * 1000 / i64::from(*reach);
            soot = soot.max(ramp(near as i32 * 3 / 2 + torn, 0, 1000));
        }
        if ti.tone > PLAIN {
            // Plate that was torn out: the fire had less time on it.
            soot = soot * b.torn_soot / 1000;
        }
        base = mix(base, b.soot, soot * b.soot_strength / 1000);

        // Ash settles on what points up, on the soot as well.
        let a = ramp(
            n(b.ash_cell_mm, 3, 107),
            b.ash_from,
            b.ash_from + b.ash_ramp,
        );
        base = mix(
            base,
            b.ash,
            a * ramp(up, 300, 900) / 1000 * b.ash_strength / 1000,
        );

        // Bare steel along the edges, over everything.
        let edge = ti
            .hard
            .iter()
            .map(|e| line_distance(pos, e[0], e[1]))
            .min()
            .unwrap_or(i64::MAX);
        if edge < i64::from(b.steel_mm) {
            let gate = ramp(n(b.steel_cell_mm, 2, 108), b.steel_from, b.steel_from + 160);
            let near = ramp(b.steel_mm - edge as i32, 0, b.steel_mm / 2);
            let bare = 1000 - soot * (1000 - b.steel_in_soot) / 1000;
            let a = near * gate / 1000 * b.steel_strength / 1000 * bare / 1000;
            base = mix(base, b.steel, a);
        }

        let a = &cfg.ao;
        let f = (1000 - a.gain * ao.0 / 1000).max(a.floor)
            * (1000 - a.cavity_strength * ao.1 / 1000)
            / 1000
            * (1000 - cfg.underside * (-up).max(0) / 1000)
            / 1000;
        let c = base.map(|c| (c * f / 1000).clamp(0, 255) as u8);
        [c[0], c[1], c[2], 255]
    }
}
