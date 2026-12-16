# WP11.14k: force fire (screenshots)

Made by `crates/sf_game/tests/force_fire_screenshot.rs` (`SF_SAVE_SHOTS=docs/screenshots/11.14k cargo test -p sf_game --test force_fire_screenshot`),
the match `m1_props`, drawn as the game draws it. A siege gun (left of the base) and a rifleman (below it) of the local player are ordered with the game's own
ctrl-hover, cursor and right-click functions: the gun at the first hedge (prop 7), the rifleman at the first fence (prop 11). The tick is in the file name.

* `t0003_before.png`: the hedge row (left) and the fences (right of it) stand.
* `t0011_firing.png`: 8 ticks after the orders; the units are on their way into reach.
* `t0411_after.png`: the hedge the gun shelled and the hedge beside it (the howitzer splash) lie where they fell, the fence the rifleman shot at lies too, the
  others stand.
* `t0611_ground_fire.png`: 200 ticks after a ground order for the gun at bare ground (15, 66); no prop was hurt (the test compares every prop's hit points).
