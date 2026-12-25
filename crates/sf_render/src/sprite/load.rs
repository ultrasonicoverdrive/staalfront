//! A full load of sprites for a measurement (`--fx-full`).

use glam::{Mat4, Vec3};

use super::*;

/// The mix of a fight: much smoke and dust, some fire, small things.
const MIX: [&str; 8] = [
    "wisp",
    "dust",
    "wisp",
    "earth",
    "flame",
    "chunk",
    "fireball",
    "muzzle_cannon",
];
/// Lights in the load, at most, and the screens they cover together.
const LIGHTS: u32 = 16;
const LIGHT_SCREENS: f32 = 0.5;

/// Sprites spread over the picture until their cards cover `screens` screens (or [`SPRITE_CAPACITY`] is reached), and up to
/// 16 lights of a cannon that cover half a screen together. `ground` is the height of the ground the camera looks at. The same for the same camera.
pub fn full_load(
    sheet: &SpriteSheet,
    view_proj: Mat4,
    size: (u32, u32),
    ground: f32,
    screens: f32,
) -> (Vec<SpriteInstance>, Vec<FxLight>) {
    let inverse = view_proj.inverse();
    let eye = crate::surface::eye_from_view_proj(view_proj);
    let part = |i: u32, k: u32| crate::decal::mix_bits(i * 8 + k + 77) as f32 / u32::MAX as f32;
    // Where the line of sight through a place on the screen meets the ground.
    let place = |i: u32| {
        let on_screen = Vec3::new(part(i, 0) * 1.8 - 0.9, part(i, 1) * 1.8 - 0.9, 0.5);
        let d = inverse.project_point3(on_screen) - eye;
        (d.y < -1e-4).then(|| eye + d * ((ground - eye.y) / d.y))
    };
    let turn = |i: u32| part(i, 2) * std::f32::consts::TAU;
    let budget = screens * size.0 as f32 * size.1 as f32;
    let (mut sprites, mut filled) = (Vec::new(), 0.0);
    for i in 0..2 * SPRITE_CAPACITY as u32 {
        if sprites.len() == SPRITE_CAPACITY || filled >= budget {
            break;
        }
        let name = MIX[i as usize % MIX.len()];
        let Some((k, at)) = sheet.index_of(name).zip(place(i)) else {
            continue;
        };
        let e = &sheet.entries[k];
        let up = at + Vec3::Y;
        let s = match e.turn {
            Turn::Along => {
                let axis = Vec3::new(turn(i).cos(), 0.0, turn(i).sin());
                SpriteInstance::along(k, up + Vec3::Y, 1.0, axis, false)
            }
            Turn::Upright => SpriteInstance::upright(k, up, 1.0, i.is_multiple_of(2), 1.0),
            Turn::Free => SpriteInstance::free(k, up, 1.0, turn(i)),
        }
        .frame(part(i, 3) * (e.frames - 1) as f32)
        .colour(e.colour([0.6; 3], 0.8, [1.0; 3]));
        filled += s.fill_px(e, view_proj, size);
        sprites.push(s);
    }
    let mut left = LIGHT_SCREENS * size.0 as f32 * size.1 as f32;
    let lights = (0..LIGHTS)
        .filter_map(|i| place(9000 + i))
        .map(|at| FxLight::new(at + Vec3::Y, 7.0, [2.0, 1.2, 0.5]))
        .take_while(|l| {
            left -= l.fill_px(view_proj, size);
            left >= 0.0
        })
        .collect();
    (sprites, lights)
}
