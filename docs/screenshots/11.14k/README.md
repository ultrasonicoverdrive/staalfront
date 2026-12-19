# WP11.14k: force fire (screenshots)

Made by `crates/sf_game/tests/force_fire_screenshot.rs` (`SF_SAVE_SHOTS=docs/screenshots/11.14k cargo test -p sf_game --test force_fire_screenshot`), the match
`m1_props`. Two siege guns and a rifleman of the local player are ordered with the game's own ctrl-hover, cursor and right-click functions: gun 1 at the first
hedge (prop 7), the rifleman at the first fence (prop 11), gun 2 at a pine (prop 3). Every frame is made as the runner makes it: prop queue and `PropBook`
(fall animation and dust, WP11.14j), effects queue and `FxPlayer` (muzzle flash, shell, impact). The test runs the world twice, alike: the first run reads the
ticks of the first shots, impact and falls from the sim's own report, the second draws at those ticks. The tick is in each file name.

* `t0005_before.png`: the hedge row, the fences and the pines stand.
* `t0014_gun_fires.png`: tick 14, the muzzle flash of gun 1 (tick of its first fire event).
* `t0008_tree_gun_fires.png`: tick 8, the first shot of gun 2, at the pine.
* `t0017_shell_in_flight.png`: gun 1's shell between the shot and the impact.
* `t0021_shell_hits_hedge.png`: tick 21, the shell goes off on the hedge (blast glow on the hedge and on the pine that gun 2 hit).
* `t0027_hedge_mid_fall.png`: the hedge six ticks after it fell, tipping.
* `t0030_tree_mid_fall.png`: the pine tipping, 14 ticks after it was felled.
* `t0076_tree_lying.png`: the pine lying where it fell (trunk at the upper left), the hedge lying as brown plates.
* `t0006_rifleman_fires.png`: tick 6, the rifleman's first shot at the fence (a small flash at his rifle).
* `t0292_fence_mid_fall.png`: the fence the rifleman shot, mid-fall (a rifle needs about 280 ticks for a fence).
* `t0501_after.png`: the end state of the order run.
* `t0701_ground_fire.png`: 200 ticks after a ground order for gun 1 at bare ground (15, 66); the test compares every prop's hit points: none was hurt.
