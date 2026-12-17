//! Foliage (WP11.11g, `docs/rules/foliage_look.md`): the wind that sways the cutout leaf cards.
//!
//! A part of a model made of alpha-tested leaf cards ([`crate::mesh::MeshData::foliage`]) carries a
//! sway weight per vertex (glTF `COLOR_0` alpha, 0 = rigid, 1 = the tip). The vertex stage of
//! `scene.wgsl` (`wind_offset`) moves each vertex in the world by that weight times the wind of the
//! frame ([`WindFrame`]); [`sway_offset`] is the CPU copy of that function (keep the two in step), used
//! by the tests to check what the shader draws.
//!
//! Presentation only: render time may use floats, nothing here reaches `sf_sim`, and the clock is the
//! caller's (the game passes its game clock, so a paused game is calm; a test passes any number).

use glam::{Vec2, Vec3};
use sf_data::foliage_look::FoliageLook;

/// The wind of one frame, as the shaders read it (three `vec4` at the end of
/// [`crate::scene::Globals`]): `wind = (dir.x, dir.z, amplitude_m, sway phase)`,
/// `wind2 = (radians per metre, gust phase, gust share, flutter)`, `wind3 = (droop, 0, 0, 0)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindFrame {
    pub wind: [f32; 4],
    pub wind2: [f32; 4],
    pub wind3: [f32; 4],
}

impl WindFrame {
    /// No wind: every vertex stays where the model has it (the shaders skip the sway).
    pub const CALM: WindFrame = WindFrame {
        wind: [0.0; 4],
        wind2: [0.0; 4],
        wind3: [0.0; 4],
    };

    /// The wind of `look` at `time_s` seconds with the camera at `zoom` (`0` close to `1` farthest):
    /// the amplitude is `strength_m` times the zoom's share ([`sf_data::foliage_look::ZoomFade`]).
    /// A look with the wind off, or a share of 0, is [`WindFrame::CALM`]. The phases are made in
    /// `f64` and wrapped to one turn, so a long game does not lose the sway's precision.
    pub fn new(look: &FoliageLook, time_s: f64, zoom: f32) -> WindFrame {
        let w = &look.wind;
        let amplitude = w.strength_m * look.zoom.share(zoom);
        if !w.enabled || amplitude <= 0.0 {
            return WindFrame::CALM;
        }
        let turn = std::f64::consts::TAU;
        let phase = |hz: f32| ((time_s * f64::from(hz)).rem_euclid(1.0) * turn) as f32;
        let angle = w.direction_deg.to_radians();
        WindFrame {
            wind: [angle.cos(), angle.sin(), amplitude, phase(w.sway_hz)],
            wind2: [
                std::f32::consts::TAU / w.wavelength_m,
                phase(w.gust_hz),
                w.gust_share,
                w.flutter,
            ],
            wind3: [w.droop, 0.0, 0.0, 0.0],
        }
    }
}

/// How far the vertex at `world` with sway weight `weight` is moved this frame, in metres: the CPU
/// copy of `wind_offset` in `scene.wgsl`.
///
/// The push is `amplitude x weight x lean`, where `lean` (0..1) leans downwind with the travelling
/// sway wave and the gusts; the tip also flutters across the wind and sinks by `droop` of the push.
pub fn sway_offset(frame: &WindFrame, world: Vec3, weight: f32) -> Vec3 {
    let amp = frame.wind[2] * weight;
    if amp == 0.0 {
        return Vec3::ZERO;
    }
    let dir = Vec2::new(frame.wind[0], frame.wind[1]);
    let across = Vec2::new(-dir.y, dir.x);
    let ground = Vec2::new(world.x, world.z);
    let along = ground.dot(dir) * frame.wind2[0];
    let side = ground.dot(across) * frame.wind2[0];
    let sway = 0.5 + 0.5 * (frame.wind[3] - along).sin();
    let gust = 0.5 + 0.5 * (frame.wind2[1] - along * 0.4).sin();
    let lean = sway * (1.0 - frame.wind2[2] + frame.wind2[2] * gust);
    let flutter = (frame.wind[3] * 3.1 - along * 1.3 + side * 0.7).sin() * frame.wind2[3];
    let push = dir * (amp * lean) + across * (amp * lean * flutter);
    Vec3::new(push.x, -frame.wind3[0] * amp * lean, push.y)
}

#[cfg(test)]
mod tests;
