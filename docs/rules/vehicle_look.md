# Barrel pitch, recoil and exhaust of vehicles (WP11.8b)

Engine side of the photoreal vehicles (`PLAN.md` WP11.8; plan `onderzoeker` 01-12-2026). Presentation only: nothing in
`crates/sf_sim/` or `sf_ai` changed (`crates/sf_sim/src/turret.rs` is as it was), no checksum depends on any of it. The turret
still turns by the simulation's own turret facing; this adds what the sim never decided.

Code: `crates/sf_data/src/vehicle_look.rs` (the look file and the recoil curve), `crates/sf_game/src/recoil.rs` (which barrels
are sliding), `crates/sf_game/src/roster.rs` + `looks.rs` + `runner::motion_of` (the pitch of a role),
`crates/sf_game/src/fx.rs` (`exhaust_smoke`), `crates/sf_render/src/model.rs` (`PartAngles::recoil`, `pose_parts`) and
`instancing.rs` (`Instancer::set_recoils`, `joint_angles`). Data: `assets/config/vehicle_look.ron` (pitch and recoil) and the
`exhaust` section and the `smoke_exhaust` effect of `assets/config/effects.ron`.

## The rules

| Rule | Where it is decided and pinned |
|---|---|
| **Barrel pitch is fixed per weapon.** A unit's `barrel` node is drawn at the pitch `pitch_deg` gives its **first weapon** (degrees above level, -10 to 60); a weapon not listed is level. Shipped: the howitzer 28 degrees, everything else level. The sim does not aim in height. It reaches the picture through `Motion::with_barrel_pitch`, set in `runner::motion_of`, the one function the game and its tests share. It is drawn for every unit with a `barrel` joint, whether its simulation has a turret (`turret_rate`) or not: a motion without a simulated turret (a gunboat, a gun team) has the pitch it was given instead of the demo aim's guess (the demo aim, `Instancer::set_aim`, only shows where no pitch is set). A muzzle anchor under the `barrel` follows it. | `the_drawn_motion_carries_the_pitch_of_the_roles_first_weapon` (sf_game, roster), `a_raised_barrel_lifts_the_muzzle_anchor`, `a_pitch_on_a_motion_without_a_turret_is_drawn` (sf_render), `the_shipped_look_is_pinned` |
| **Recoil starts on the shot the picture shows.** When a `Fire` event of a weapon that has an entry in `recoil.weapons` is shown (the same frame that draws its flash and starts its `fire` clip), the shooter's `barrel` slides back along its own, pitched, local -X and returns. A weapon not listed (rifles, rockets) does not recoil. A second shot while the barrel is out starts the movement over from 0, so a recoil longer than the delay between shots (a burst's delay in `weapon_defs.ron`; the shipped `twin_cannon` recoil of 0.25 s fits its 0.25 s delay exactly) snaps back to rest at each shot instead of finishing. A shooter in a wreck's slot (it died since it fired) starts nothing. The list is keyed by the shooter's slot, not its generation (a shot event carries the slot only): a unit that dies and whose slot a new unit takes within the recoil's second inherits the tail of it. | `a_shot_of_a_recoiling_weapon_slides_the_shooters_barrel_back_and_returns_it`, `a_second_shot_restarts_it_and_shooters_are_independent` (`recoil.rs`) |
| **The curve is a function of time**: 0 at the shot, `distance_m` at `back_s`, 0 again at `back_s + return_s` and outside. `curve: Linear` is straight lines; `Smooth` eases out going back (1 - (1-u)^2) and returns with a smoothstep. The time is the animation clock (sim time), so a paused game holds the barrel where it is. | `the_recoil_curve_is_zero_at_both_ends_and_peaks_at_back_s` |
| **The muzzle anchor follows the sliding barrel**, and the flash starts at the *drawn* muzzle: the instancer's `joint_angles` is the one place the draw and `anchor_world` get the recoil from. The flash of a shot is asked for in the frame that starts the recoil, when the barrel has barely moved; a quick second shot starts its flash at the barrel as it is still sliding. | `recoil_slides_the_barrel_and_its_muzzles_back_along_the_pitched_bore` (sf_render) |
| **Burst weapons share one barrel.** A model with `muzzle_l` and `muzzle_r` has one `barrel` node, so both muzzles recoil together and the whole barrel slides on every shot of the burst; there is no per-barrel recoil until a model has two barrel nodes. | documented gap |
| **Exhaust**: a vehicle that covered at least `exhaust.min_speed_mps` in the last sim tick, and whose drawn model has an anchor whose name starts with `exhaust.anchor` (`fx_exhaust`, `fx_exhaust_l`; the first one is used), makes `per_second` puffs of `exhaust.effect` at it, `lift_m` above it in a disc of `radius_m`. A model without the anchor makes nothing, and neither does a unit that stands (no event: it stops at once). Infantry and structures make none today only because no model of theirs has the anchor; nothing else excludes them. Nothing at strategic zoom, the middle factor at middle zoom (exactly half the puffs). **Order of the checks, cheapest first**: speed, fog (a vehicle the local player does not see makes none), whether the model has the anchor at all (`Instancer::has_anchor`, a count, no pose work), the screen (`cull_margin`), the `max_sources` cap (counted in `exhaust_sources_capped` without any lookup), and only then the anchor's place (`anchor_world`). **A paused game makes none**: its snapshot keeps the last tick's step, so after `still_after_s` (0.3) of frames on one tick the exhaust stops, and it resumes when the tick moves. | `crates/sf_game/src/fx/exhaust_tests.rs` (`a_paused_game_makes_no_exhaust`, `a_fogged_moving_vehicle_makes_no_exhaust`, `the_cap_is_checked_before_the_lookup`, `a_model_with_an_exhaust_node_puffs_at_the_drawn_node`, `exhaust_follows_the_zoom_like_the_rest`) |
| **Everything is data.** `vehicle_look.ron` is range-checked when it is parsed (bad pitch, distance or times are refused; a weapon that does not exist is refused against `weapon_defs.ron`); the exhaust section is checked with the rest of `effects.ron`. Every shipped number is pinned by a test that states it as a literal. | `a_broken_look_is_refused`, `the_loader_refuses_a_broken_exhaust_section`, `the_shipped_limits_are_these_numbers` (exhaust numbers), `every_shipped_effect_is_these_numbers` (`smoke_exhaust`) |

A wreck has none of this: its turret and guns lie in the pose of the way it is broken (`Motion::with_wreck`,
[`wreck_models.md`](wreck_models.md)).

## Defaults and what the pictures show

On for every vehicle with a `barrel`, in the shipped game, set v5 included (decision of this WP; the alternative was on only for
`--vehicle-trial`). What that changes:

* The **siege artillery** (both factions) is drawn with its barrel raised 28 degrees. It was level.
* Every unit with a cannon, twin cannon, anti-tank gun, naval cannon or howitzer slides its barrel back when it fires.
* Exhaust: set v5 has no `fx_exhaust` anchor, so **nothing is drawn** until a model has one (WP11.8a/d). The tank spike source
  (`tools/vehicles/`) was not touched in this WP (WP11.8a is working in `tools/`); adding the node there is a one-line job for it.
* The golden images (`crates/sf_render/tests/golden/`) are made by `sf_render` tests that build `Motion`s themselves: their barrel
  pitch is 0 and no recoil is set, so they do not move. No sim checksum moves (`sf_sim` and `sf_ai` are untouched).

## Gaps

* Recoil is one distance per weapon, not scaled by the model; a model whose barrel is much shorter or longer than 3.6 m wants its own number.
* The pitch is the first weapon's; a unit with two weapons of different pitch shows the first.
* Recoil and pitch exist for a unit with a `barrel` joint only (a model without one ignores both); a structure with a turret and barrel would recoil if its weapon were listed, none is.
* Exhaust walks every view each frame (one distance test, most units stop there, and a model without the anchor stops at a count); the cost with thousands of moving units is **not measured** in this WP, and neither is the recoil list in `Instancer::joint_angles` (one empty-check per drawn part-unit while nobody fires, a binary search while some do). No GPU benchmark was run (this PC cannot run them; the laptop benchmarks M0b/M0c do).
* The exhaust cap (`max_sources`) takes the vehicles in slot order, not the nearest to the camera: with more moving vehicles on the screen than the cap, near ones can go without exhaust while far ones have it.
* The model reach bound (`glb::bounds_of`, culling margins) adds the longest recoil the loader accepts (`MAX_RECOIL_M`, 2.0 m) to every barrel, not the shipped 0.5 m.
* The recoil clock is the sim clock, so recoil at a very high game speed is as short as the game, not as the wall clock.

# Running gear: wheels, tracks, scoop roller (WP11.11o)

Presentation only: `crates/sf_sim/` and `sf_ai` are untouched; no checksum, golden of an earlier phase or `*.expected` moved. The glb convention
(attributes, kinds, channels, frames, loader refusals) is in `docs/rules/gear_data.md`. Code: `crates/sf_render/src/gear.rs` (the CPU mirror of the
shader math), `assets/shaders/scene.wgsl` (`vs_gear`, `instance_model`), `renderer.rs` (gear pipeline, sun-shadow gear caster), `instancing.rs`
(`GearPhase`, phases in the bottom row of the instance), `crates/sf_game/src/gear_book.rs` (the per-unit phases from motion), `runner.rs`
(`apply_gear`). Data: the `gear` section of `assets/config/vehicle_look.ron` (switch, `max_lod`, `slip`, gauge, scoop speed) and
`assets/config/gear_trial.ron` (which roles `--gear-trial` draws with the test models of `assets/testpack_gear/`).

## The rules

| Rule | Pinned by |
|---|---|
| A vertex with gear data (kind spin, slide or scroll, channel left, right or aux) is moved in the vertex stage by the phase of its channel; the phases (metres driven by the left side, the right side, the aux channel) ride in the `w` of the first three instance matrix columns. Phase 0 or kind 0 is the model as authored, bit for bit. | `gear_gpu.rs`: `a_gear_mesh_at_phase_0_is_the_model_as_authored`, `a_marker_on_a_wheel_sits_where_the_mirror_says_after_a_quarter_turn`, `left_and_right_counter_rotate_in_a_pivot_turn`, `the_aux_channel_moves_only_the_vertices_on_it`, `a_slide_wraps_at_its_pitch_in_the_shader`, `the_band_scrolls_by_the_phase`; `gear::tests` (CPU mirror) |
| Forward rolling is clockwise seen from +Z (the top of a wheel goes to the front); the two sides run opposite in a turn on the spot; reverse runs the other way. | `a_marker_on_a_wheel_...`, `left_and_right_counter_rotate_in_a_pivot_turn`, `gear::tests::rolling_forward_takes_the_top_of_the_wheel_to_the_front`, `a_pivot_runs_the_sides_against_each_other` |
| Every vertex stage of `scene.wgsl` builds its matrix with `instance_model` (bottom row 0 0 0 1), so a phase in an instance of a model without gear data changes nothing (`vs_main`, `vs_skinned`, `vs_cutout`, and the sun-shadow stages that reuse them). | `every_vertex_stage_builds_its_matrix_with_instance_model`, `a_model_without_gear_data_ignores_phases_in_the_bottom_row` |
| The sun shadow of a gear mesh uses the same vertex stage (`vs_gear`), so a turning wheel's shadow is the wheel's. | `the_sun_shadow_of_a_gear_mesh_follows_the_gear` (compares with the same bar turned by a matrix) |
| The loader reads `TEXCOORD_1..3` (all three or none), moves the axle with the node and scales it with `metres_per_unit`, and refuses what cannot be drawn. | `the_loader_reads_the_three_sets...`, `the_loader_moves_the_gear_with_the_node_and_the_units_of_the_file`, `the_loader_refuses_what_cannot_be_drawn` in `gear_gpu.rs` |
| The instancer writes phases only into instances of meshes that carry gear, interpolated with `alpha`; **each tick's step** is divided by the drawn size of the model the unit was last drawn at (no slip when a model is scaled) and added to the phase drawn so far, so a zoom never turns the wheels of a vehicle that stands (sweep fix: before, the whole phase was divided, and the zoom's scale of 0.45 to 2.5 spun them); only for levels up to `gear.max_lod` (shipped 1), and zero for a unit without phases. | `instancing::gear_tests` (7 tests, `zooming_does_not_turn_the_gear_of_a_parked_vehicle` among them) |
| The phases of a unit are the distance driven along its facing (signed) and the turn since the last tick: left = (moved + gauge/2 turn) * slip, right = (moved - gauge/2 turn) * slip; the aux channel advances at `scoop_m_s` while a harvester is in `HarvestStage::Mining`. A reused slot or a different generation starts at 0, a gone unit is forgotten, the phase wraps at 4096 m with prev and cur shifted together, a tick that goes back resets the book. | `gear_book::tests` (11 tests), `gear::tests::the_phase_wraps_at_4096_metres_and_keeps_its_sign`, `instancing::gear_tests::a_step_of_a_motion_...` |
| Everything tunable is data: `vehicle_look.ron` `gear` is range-checked and pinned (`vehicle_look::tests::the_shipped_look_is_pinned`, `a_broken_look_is_refused`, `the_gauge_is_the_unit_s_own_or_a_share_of_the_width`), `gear_trial.ron` too (`gear_trial::tests`). `--gear on|off` switches it. | `sf_data` tests, `args::tests::the_running_gear_is_on_unless_switched_off` |
| The shipped test models are what the generator writes. | `the_checked_in_test_models_are_what_the_generator_writes` |

## Mutations (each reverted; the failing tests named)

| Mutation | Fails |
|---|---|
| shader: left channel reads the right phase | `a_marker_on_a_wheel...`, `left_and_right_counter_rotate...`, `the_band_scrolls_by_the_phase`, the golden, the shadow test |
| shader: spin sign dropped | `a_marker_on_a_wheel...`, `left_and_right_counter_rotate...`, `the_aux_channel_moves_only...`, the shadow test |
| `vs_main` builds its matrix from the raw columns | `every_vertex_stage_builds_its_matrix_with_instance_model`, `a_model_without_gear_data_ignores_phases...`, the golden |
| renderer: the sun gear caster is not drawn | `the_sun_shadow_of_a_gear_mesh_follows_the_gear` |
| shader: slide wrap dropped | `a_slide_wraps_at_its_pitch_in_the_shader` (the first draft of the test set did not catch it; this test was added for it) |
| CPU mirror: slide wrap dropped | `gear::tests::a_slide_wraps_at_the_pitch` |
| instancer: phases not divided by the model scale | `a_model_drawn_larger_runs_its_gear_slower` |
| gear book: a reused generation keeps its phase | `gear_book::tests::a_reused_slot_starts_at_phase_0` |

## Cost (release, `sf_game --crowd --fight --focus 512,512 --bench --seconds 12`, one Windows PC with a GPU, not otherwise idle: other agents' cargo builds ran on it at times)

Three alternating rounds of three modes: shipped models (`default`), the test models with the gear off (`--gear-trial --gear off`, phases never written) and on
(`--gear-trial`). GPU timestamps, means over about 3,000 frames each:

| Mode | scene pass mean (ms), 3 runs | sun shadow mean (ms) | frame ms avg |
|---|---|---|---|
| default | 0.951, 0.970, 0.957 (0.959) | 0.125, 0.125, 0.125 | 4.23, 4.17, 3.98 |
| gear-trial, gear off | 0.965, 0.954, 0.969 (0.963) | 0.145, 0.144, 0.143 | 3.95, 3.89, 3.97 |
| gear-trial, gear on | 0.957, 0.975, 0.954 (0.962) | 0.143, 0.142, 0.147 | 3.93, 4.29, 4.02 |

Reading: gear on against gear off, same models: the scene pass differs by 0.001 ms and the sun shadow by 0 (inside the spread of three runs, about 0.02 ms).
Test models against shipped models: scene pass +0.003 ms (noise), sun shadow +0.019 ms (the gear caster and the different meshes cannot be told apart here).
**The bench camera sees only about 64 models and few of them are vehicles (2,300 triangles); this does not measure a screen full of tanks.** The same alternating
runs with `--zoom 0.12` gave the same view (the bench camera does not follow `--zoom`), numbers in the same spread; they are not repeated here. The fps
requirement is checked by the laptop benchmarks M0b/M0c (PLAN section 13), not here.

VRAM: 24 bytes a vertex of a gear part, computed from the shipped test models: the tank 3,332 gear vertices = 79,968 bytes (80 KB), the truck 996 = 23,904 bytes.
A model without gear data has no gear buffer. No extra draw call: a gear mesh is drawn by its own pipeline in the same draw group.

## Pictures

`docs/screenshots/11.11o/` (see its README): the game with `--gear-trial` at zoom 0.06 and 0.12 at four ticks (hulls turning, wheels with different spoke
angles, track shoes), the probe tank at phase 0 and at fixed phases, and the v6 heavy tank (from `origin/wp/11.12j-heavy-tank-look`, read into a scratch copy, not
into this PR) in the fight with `--vehicle-trial`: its twin barrels and muzzle flashes go through the recoil path of WP11.8b unchanged.

## Gaps

* No shipped model carries gear data yet: the set v6 generator does not write it (another work package edits those files). Until it does, only `--gear-trial` and
  the tests draw gear. The probe models are boxes and discs.
* The recoil screenshot shows the v6 heavy tank fighting with muzzle flashes; a still frame cannot show how far a barrel has slid back, so there is no
  new proof of recoil beyond the WP11.8b tests (this PR changes no recoil code).
* A zoom while the game is paused right after a tick in which a vehicle moved re-divides that one tick's step by the new scale: a wheel can shift by a fraction of one tick's turn. A parked vehicle never moves.
* A frame that spans several sim ticks (the sim thread ahead) advances the phases once per drawn snapshot, so a wheel can lose the metres of skipped ticks.
* The phase wraps every 4,096 m with prev and cur shifted together; a wheel's picture does not jump, a slide's does not either (its own wrap divides the
  pitch), but a scroll whose `u` repeats do not divide 4,096 m would jump once per 4 km driven.
* Track shoes in the probe slide on a straight run; a real track that wraps round the sprocket on an arc is not modelled (the slide is along one direction).
* A unit that leaves the snapshot (fog, death) is forgotten by the book and starts again at phase 0 when it returns (by the book's design; no test of the fog case).
* The bench numbers above are for a view with few vehicles (see Cost).
* The `Globals` struct did not change (320 bytes, shader copies in step: the existing test passes).

# The load of the harvester (WP11.12h, harvester load)

Presentation only: `crates/sf_sim/` is untouched; the picture reads the load the snapshot already carries for the cargo bar, which stays. Before, the bin
had a fixed brown lid at 2200 mm and looked the same empty and full.

Code: `tools/sf_model_gen/src/v6/load.rs` (the heap), `v6/tracked.rs` (the bin, open down to its floor), `src/paint` (ore roles), `crates/sf_render/src/model.rs`
(`Joint::Load`), `instancing.rs` (`set_loads`), `crates/sf_game/src/cargo_view.rs` (`loads`), `runner.rs` (`apply_loads`, from `build_units`). Data: `load` in
`assets/design/model_paint_vehicle.ron` (the heap) and `load` in `assets/config/vehicle_look.ron` (how it sinks).

## The rules

| Rule | Pinned by |
|---|---|
| The model of a harvester has a node `load` under its `hull`: the heap of a **full** bin, coarse chunks of ore with flat broken faces in small broken ore, two mounds with a valley under the team bars. A picture made without a load list (HUD, editor) shows the full bin. | `tracked::every_model_keeps_the_node_tree_and_the_anchors_of_set_v5`, `the_heap_slide_follows_the_load`, `rules::turret_hangs_under_hull_and_barrel_under_turret` (the asset checker) |
| `load.steps` of `vehicle_look.ron` say how far the heap has sunk and shrunk at a load; between two steps the numbers run straight. A quarter load is two piles on the bare floor, half a load reaches the walls below the rim, a full one is heaped over it. Over capacity is full; at 0 the part is not drawn and the bin shows its floor. The heap follows every bite without a filter. | `vehicle_look::tests::the_load_sinks_with_what_is_gone_and_an_empty_bin_has_none`, `the_heap_slide_follows_the_load`, `glb::tests::a_node_called_load_is_a_part_that_sinks` |
| At every load and in every level the heap stays inside the walls and under the bars; full, it stands 400 to 700 mm over the rim, and its top falls at least 250 mm with every quarter that is gone. | `harvester_load::the_heap_stays_inside_the_walls_and_under_the_bars_at_every_load`, `the_heap_stands_over_the_rim_when_full_and_sinks_to_the_floor` |
| The ore has one colour, `resource.stone_color` of `terrain_look.ron`; the three shades of the heap are shares of it. No emissive term: the load does not glow. | `harvester_load::the_shades_of_the_load_come_from_the_ore_s_one_colour` |
| The painter gives ore no team colour, camouflage, rivets, chips, dust or mud, and coarser texels (`load_texel`); the bin is shaded as if it were empty, because the heap comes and goes; the lining of the bin is painted (`hide_inner_top_mm`). | `harvester_load::the_painter_paints_ore_as_ore_and_the_lining_of_the_bin` |
| The game sets the list before every frame, harvesters only. | `runner::vehicle_look_tests::the_default_game_fills_the_bins_of_its_harvesters`, `cargo_view::tests::the_share_of_a_bin_is_clamped_and_no_capacity_is_empty`; in pixels, both factions at the start zoom, `harvester_load_pictures::the_ore_in_the_bins_grows_with_the_load` |

## Gaps

* The readability test measures a harvester's body without its load (cargo, as the team colour is held apart); with a full bin the body limits hold on every ground in the test's list of what the game draws by default (`a_full_harvester_keeps_the_body_limits_on_every_ground_of_the_game`), but not on the brown photo bridge of the dev switch `--terrain-photo`: there a full Meridian harvester has dE 11.4 by day against the limit of 12 (10.8 under the mean occlusion). The full bin is measured plain and at occlusion 0.85, not in a structure's shadow, in haze or in dust: by a reviewer's estimate a full Meridian harvester is a little under 12 (about 11) by day on the default bridge in a structure's shadow. The splat layer `mud` is not in the list either; there the harvester, full or empty, is estimated under 12. Later: print or pin both cases in the shadow test.
* The heap sinks as one piece; its stones are not taken one by one, and ore neither falls in from the scoop nor pours out at the refinery.
* Where the three scales of a step differ the light on the faces is a few degrees off (the shader turns normals with the model matrix).
* The heap is baked with the shade of a full bin, so it does not darken as it sinks between the walls.
