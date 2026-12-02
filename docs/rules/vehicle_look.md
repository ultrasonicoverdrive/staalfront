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
