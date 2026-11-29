# WP11.7a: contact shadow, before and after

Made by `crates/sf_game/tests/shadow_screenshot.rs` (`SF_SAVE_SHOTS=docs/screenshots/wp11.7a`) through the production path
(the scripted `match` scenario on M1 at tick 2300, `view_motion`, `Instancer::build_frame` with the blend and model scale of
`camera.ron`, `Renderer::upload_units`), 960 x 540, software adapter. `before` is the same frame with `enabled: false` in the
shadow look, `after` with the shipped `shadow_look.ron`. Pixels that differ, none of them lighter (measured by the test):

| Picture | Zoom | Shadows | Pixels that differ | Largest channel step |
|---|---|---|---|---|
| `m1_t02300_default_0.30_*` | 0.30 (the default) | 9 | 1,526 | 42 |
| `m1_t02300_close_0.12_*` | 0.12 | 9 | 5,167 | 43 |
| `m1_t02300_farthest_1.00_*` | 1.00 (the farthest; the models are drawn 2.5 times larger there, the icons faintly over them) | 15 | 99 | 19 |
| `m1_t02300_lone_unit_close_0.12_*` | 0.12 on the harvester (a vehicle) | 9 | 25,950 | 87 |
| `m1_t02300_lone_unit_default_0.30_*` | 0.30 on the harvester | 9 | 5,444 | 84 |

What they show: the six riflemen at the rally point and the harvester stand on a soft dark patch instead of floating; the structure
next to the harvester (left of `lone_unit_close`) has none. At the farthest zoom a unit is a few pixels, so its shadow is too
(99 pixels in the whole picture): the farthest picture is there to show that nothing breaks and the draw is still one call, not
that it is a big effect. No picture shows a vessel: the `match` scenario has none and a vessel needs a shore map. The vessel is covered by `a_vessel_on_water_gets_the_vessel_shadow_at_the_water_height` (the instance on a water cell of M1: class opacity and size, height of the game's own ground plus the lift).
