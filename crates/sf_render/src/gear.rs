//! The running gear of vehicles (WP11.11o, `docs/rules/gear_data.md` and `docs/rules/vehicle_look.md`).
//!
//! A mesh that carries **gear data** (six floats a vertex, [`MeshData::gear`](crate::mesh::MeshData::gear))
//! is drawn by the gear pipeline: its vertex stage (`vs_gear` in `scene.wgsl`, the one the sun shadow's
//! gear caster uses too) moves every vertex by what the instance's three **phases** say. The phases are
//! metres driven by the left side, the right side and the aux channel (the scoop roller), carried in the
//! bottom row of the instance matrix, which no rigid instance uses.
//!
//! This module holds what the CPU side shares with the shader: the numbering of kinds and channels, the
//! mirror of the vertex math ([`displace`], which the GPU tests compare with the picture) and the phase
//! arithmetic ([`wrap_phase`], [`side_phases`]).

pub mod probe;

/// The six floats of a gear vertex: `[ax, ay, rate, wrap_m, kind, channel]`.
pub type GearVertex = [f32; 6];

/// A vertex that does not move.
pub const NONE: GearVertex = [0.0; 6];

/// Kind 0: the vertex stays where it is.
pub const KIND_NONE: u8 = 0;
/// Kind 1: the vertex turns about the axle through `(ax, ay)`, parallel to the model's Z axis, by
/// `phase * rate` radians (rolling forward turns it clockwise seen from `+Z`).
pub const KIND_SPIN: u8 = 1;
/// Kind 2: the vertex slides by `phase mod wrap_m` metres along the unit direction `(ax, ay)`.
pub const KIND_SLIDE: u8 = 2;
/// Kind 3: the vertex's `u` coordinate moves by `phase * rate`.
pub const KIND_SCROLL: u8 = 3;

/// Channel 0: the phase of the left side (`-Z` of the model, the side to the left when facing `+X`).
pub const CHANNEL_LEFT: u8 = 0;
/// Channel 1: the phase of the right side (`+Z`).
pub const CHANNEL_RIGHT: u8 = 1;
/// Channel 2: the aux phase (the scoop roller of a harvester).
pub const CHANNEL_AUX: u8 = 2;

/// Metres at which a phase wraps round (`sf_game::gear_book`), so that `f32` keeps its precision.
pub const PHASE_WRAP_M: f32 = 4096.0;

/// Whether the vertex has anything to do.
pub fn is_gear(g: &GearVertex) -> bool {
    g[4] != 0.0
}

/// The position, normal and texture coordinate of a vertex after the gear moved it (model space; the
/// normal and the position are the `x, y` parts, `z` is never touched by the gear).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Displaced {
    pub position: [f32; 2],
    pub normal: [f32; 2],
    pub uv: [f32; 2],
}

/// `x` modulo `m` in `0..m` (floored, so a negative phase gives a positive offset).
pub fn modulo(x: f32, m: f32) -> f32 {
    x - m * (x / m).floor()
}

/// The CPU copy of the shader's `gear_apply` (keep the two in step): where the vertex goes for these
/// `phases` (left, right, aux; metres in the model's frame).
pub fn displace(
    g: &GearVertex,
    phases: [f32; 3],
    position: [f32; 2],
    normal: [f32; 2],
    uv: [f32; 2],
) -> Displaced {
    let mut out = Displaced {
        position,
        normal,
        uv,
    };
    let phase = match g[5] as u32 {
        0 => phases[0],
        1 => phases[1],
        _ => phases[2],
    };
    // Phase 0 is the model as authored, exactly.
    if g[4] == 0.0 || phase == 0.0 {
        return out;
    }
    let (rate, wrap) = (g[2], g[3]);
    let phase = if wrap > 0.0 {
        modulo(phase, wrap)
    } else {
        phase
    };
    match g[4] as u32 {
        1 => {
            let mut theta = -phase * rate;
            // One whole turn is the same picture: keep the angle small so that the sine stays exact.
            if wrap <= 0.0 {
                theta -= std::f32::consts::TAU * (theta / std::f32::consts::TAU + 0.5).floor();
            }
            let (s, c) = theta.sin_cos();
            let d = [position[0] - g[0], position[1] - g[1]];
            out.position = [g[0] + c * d[0] - s * d[1], g[1] + s * d[0] + c * d[1]];
            out.normal = [c * normal[0] - s * normal[1], s * normal[0] + c * normal[1]];
        }
        2 => {
            out.position = [position[0] + g[0] * phase, position[1] + g[1] * phase];
        }
        3 => {
            out.uv = [uv[0] + phase * rate, uv[1]];
        }
        _ => {}
    }
    out
}

/// The phases of the left and the right side after the vehicle drove `moved` metres along its facing
/// (negative = backwards) and turned by `turn` radians (positive = to the right, the sense of the
/// facings), on tracks `gauge` metres apart, at `slip` times the ground speed. A turn on the spot
/// (`moved` 0) runs the sides against each other.
pub fn side_phases(moved: f32, turn: f32, gauge: f32, slip: f32) -> [f32; 2] {
    let half = 0.5 * gauge * turn;
    [(moved + half) * slip, (moved - half) * slip]
}

/// `phase` brought back under [`PHASE_WRAP_M`] in size, keeping its sign. The gear's own wrap is
/// periodic; this one is not (no gear period divides 4096 m), so it shows once, as a jump of the
/// wheels' angle, every 4 km a vehicle drives.
pub fn wrap_phase(phase: f32) -> f32 {
    if phase.abs() >= PHASE_WRAP_M {
        phase - PHASE_WRAP_M * (phase / PHASE_WRAP_M).trunc()
    } else {
        phase
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHEEL: GearVertex = [1.0, 0.5, 2.0, 0.0, 1.0, 0.0];

    #[test]
    fn phase_zero_is_the_model_exactly() {
        for g in [
            WHEEL,
            [0.0, 0.0, 1.0, 0.0, 2.0, 1.0],
            [0.0; 6],
            [1.0, 0.0, 0.3, 1.0, 3.0, 2.0],
        ] {
            let d = displace(&g, [0.0; 3], [1.5, 0.75], [0.6, 0.8], [0.25, 0.5]);
            assert_eq!(d.position, [1.5, 0.75]);
            assert_eq!(d.normal, [0.6, 0.8]);
            assert_eq!(d.uv, [0.25, 0.5]);
        }
    }

    /// A wheel of radius 0.5 (rate 2) that rolled a quarter of its circumference forward: the point on
    /// top went forward to the front, so the top is where the front was.
    #[test]
    fn rolling_forward_takes_the_top_of_the_wheel_to_the_front() {
        let quarter = std::f32::consts::FRAC_PI_2 * 0.5;
        let d = displace(
            &WHEEL,
            [quarter, 0.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0],
            [0.0; 2],
        );
        assert!((d.position[0] - 1.5).abs() < 1e-5, "{:?}", d.position);
        assert!((d.position[1] - 0.5).abs() < 1e-5, "{:?}", d.position);
        // The normal turned with it: up became forward.
        assert!((d.normal[0] - 1.0).abs() < 1e-5 && d.normal[1].abs() < 1e-5);
        // Backwards is the other way.
        let back = displace(
            &WHEEL,
            [-quarter, 0.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0],
            [0.0; 2],
        );
        assert!((back.position[0] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn a_channel_reads_only_its_own_phase() {
        let q = 0.4;
        let at = |channel: f32| {
            let g = [1.0, 0.5, 2.0, 0.0, 1.0, channel];
            displace(&g, [q, 0.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.0; 2]).position
        };
        assert_ne!(at(0.0), [1.0, 1.0]);
        assert_eq!(at(1.0), [1.0, 1.0], "the right phase is 0");
        assert_eq!(at(2.0), [1.0, 1.0], "so is the aux one");
    }

    /// A shoe moved by one pitch is where it was (the shoes are alike and evenly spaced): the slide wraps.
    #[test]
    fn a_slide_wraps_at_the_pitch() {
        let g = [1.0, 0.0, 0.0, 0.1, 2.0, 0.0];
        let at = |phase: f32| {
            displace(&g, [phase, 0.0, 0.0], [0.0, 0.0], [0.0, 1.0], [0.0; 2]).position[0]
        };
        assert!((at(0.04) - 0.04).abs() < 1e-6);
        assert!((at(0.14) - 0.04).abs() < 1e-5);
        assert!(
            (at(-0.06) - 0.04).abs() < 1e-5,
            "reverse wraps the other way round"
        );
        assert_eq!(at(0.1), 0.0);
    }

    #[test]
    fn a_scroll_moves_u_only() {
        let g = [0.0, 0.0, 0.5, 0.0, 3.0, 1.0];
        let d = displace(&g, [0.0, 3.0, 0.0], [2.0, 3.0], [0.0, 1.0], [0.25, 0.75]);
        assert_eq!(d.uv, [1.75, 0.75]);
        assert_eq!(d.position, [2.0, 3.0]);
    }

    /// A pivot turn: the sides run against each other by half the gauge times the turn each; a
    /// straight drive runs them alike; a turn to the right runs the left side the faster.
    #[test]
    fn a_pivot_runs_the_sides_against_each_other() {
        let [l, r] = side_phases(0.0, 0.5, 2.0, 1.0);
        assert_eq!((l, r), (0.5, -0.5));
        let [l, r] = side_phases(1.0, 0.0, 2.0, 1.0);
        assert_eq!((l, r), (1.0, 1.0));
        let [l, r] = side_phases(1.0, 0.5, 2.0, 2.0);
        assert_eq!((l, r), (3.0, 1.0), "slip scales both");
        let [l, r] = side_phases(-1.0, 0.0, 2.0, 1.0);
        assert_eq!((l, r), (-1.0, -1.0), "reverse is negative");
    }

    #[test]
    fn the_phase_wraps_at_4096_metres_and_keeps_its_sign() {
        assert_eq!(PHASE_WRAP_M, 4096.0);
        assert_eq!(wrap_phase(10.0), 10.0);
        assert_eq!(wrap_phase(4096.0 + 8.0), 8.0);
        assert_eq!(wrap_phase(-4096.0 - 8.0), -8.0);
        assert_eq!(wrap_phase(4095.5), 4095.5);
    }

    #[test]
    fn the_numbers_of_kinds_and_channels_are_pinned() {
        assert_eq!(
            [KIND_NONE, KIND_SPIN, KIND_SLIDE, KIND_SCROLL],
            [0, 1, 2, 3]
        );
        assert_eq!([CHANNEL_LEFT, CHANNEL_RIGHT, CHANNEL_AUX], [0, 1, 2]);
        assert!(is_gear(&WHEEL));
        assert!(!is_gear(&NONE));
    }
}
