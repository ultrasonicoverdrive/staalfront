//! A helper of the program (no tests of its own): the shipped dust of WP11.11p (`effects.ron` `dust`, the effect
//! it names, the road's dust colour) as the discs the game draws, made by the same [`ParticlePool`] calls the
//! game makes (`spawn_ground`, `emit_ground`). `haze_gpu` and `bloom_gpu` draw them with
//! `Renderer::set_ground_effects`: dust is hazed like the ground it lies on, leaves the haze mask alone, never
//! glows and never covers a unit (`docs/rules/dust.md`).

use glam::{Mat4, Vec3};
use sf_data::effects::Effects;
use sf_render::effects::{Burst, BurstDef};
use sf_render::terrain_look::TerrainLooks;
use sf_render::{EffectInstance, EmitView, ParticlePool};

/// `count` discs of the road's dust at `at`, a quarter of the way through their life, `size_m` across and at
/// most `max_px` on the screen (the shipped puff is about a metre: a test that reads single pixels far away
/// wants a cloud, so the size is the test's; the class, the alpha, the life and the colour are the file's),
/// unlit (light 1). `fov_y` in radians.
pub fn cloud(
    at: Vec3,
    count: u32,
    size_m: f32,
    max_px: f32,
    vp: Mat4,
    viewport: [f32; 2],
    fov_y: f32,
) -> Vec<EffectInstance> {
    let effects = Effects::embedded();
    let dust = &effects.dust;
    let colour = dust
        .puff_colour("road", TerrainLooks::embedded().look_for("road").color)
        .expect("the road has a dust entry");
    let def = BurstDef {
        size_m,
        growth_mps: 0.0,
        rise_mps: 0.0,
        spread_mps: 0.0,
        colour,
        ..BurstDef::from(&effects.effects[&dust.effect])
    };
    let mut pool = ParticlePool::new(&effects.limits);
    let made = pool.spawn_ground(
        &Burst {
            position: at.to_array(),
            radius_m: 0.0,
            count,
            def,
            flash: false,
        },
        [0.0; 3],
    );
    assert_eq!(made, count, "the pool takes the cloud");
    pool.update(def.life_s * 0.25);
    let view = EmitView {
        view_proj: vp,
        focal_px: 0.5 * viewport[1] / (0.5 * fov_y).tan(),
        viewport,
        model_weight: 1.0,
        icon_px: 24.0,
        limits: &effects.limits,
    };
    // The ground dust is in neither of the other two draws.
    let (mut rest, mut soft) = (Vec::new(), Vec::new());
    pool.emit(&view, &mut rest);
    assert!(
        rest.is_empty(),
        "dust is not in the effects pass after the models"
    );
    let look = sf_data::smoke_look::SmokeLook::embedded();
    pool.emit_soft(&view, &look, 16, &mut rest, &mut soft);
    assert!(rest.is_empty() && soft.is_empty(), "nor in the smoke pass");
    let mut discs = Vec::new();
    // No fill budget here: these tests are of the drawing rules, every disc of the cloud is drawn (the budget has
    // its own test, `effects::tests::the_ground_dust_keeps_to_its_fill_budget_and_drops_the_oldest`).
    let limits = sf_render::effects::GroundDustLimits {
        max_px,
        max_fill_screens: f32::INFINITY,
    };
    pool.emit_ground(&view, limits, [1.0; 3], &mut discs);
    assert_eq!(discs.len(), count as usize, "every disc is in view");
    discs
}
