# Pre-review sweep, destruction lane #218 #222 #225 #227 #231 #232 #233 (Fable low, 17-12-2026, read-only, nothing run)

Concrete defects (go to a fix round before review):
- A1 #218 stale base: #212 squash-merged to main 16-12; lane lacks 202d8ea3, 1c045ff7. merge-tree main vs 11.14k tip
  conflicts in 11 files (ci.yml, LICENSES.md, sf_data tests buildings/mission_files, sf_game sim_thread.rs, sf_sim
  triggers.rs + triggers/tests/actions.rs, progress.md, rules/triggers.md, sf_headless scenario.rs + tests/save_game.rs).
  Fix: rebase lane onto main, retarget #218 to main.
- B1 #222 production.rs:1085 free_spot ignores props (passable via ground() with occupancy None) -> factory with prop on
  exit cell never delivers (WaitingForExit forever). spawn_unit refuses prop cell (world.rs:2190). No test.
- B2 #222 placement.rs:284/:349 preview says prop cell Free; place_structure refuses -> filed as EntityLimit
  (placement.rs:474-481); AI (sf_ai observe.rs:409) can retry forever. Test uses legacy Command::Place only.
- I1 #231 prop_looks.rs:317-329 test uses replacen with \n -> fails on CRLF checkout. Fix test (normalise) and/or add
  .gitattributes (eol=lf for *.ron).
- K1 #233 world.rs:836-850 end_fallen_prop_orders checks only current order; queued AttackProp on fallen prop starts and
  fires one volley. No test.
- K2 #233 prop_view.rs:263-279 prop_at reads true rows, not fog `seen` -> cursor leaks a fall in fog.
- K3 #233 save rules changed (reachable() point target all kinds projectiles.rs:489-493, tags 9/10 save.rs:812-841,
  restore check save.rs:2406-2430) but docs/rules/save.md not updated; deleted corruption case in save/combat_tests.rs
  not replaced.
- K4 #233 PR body names wrong base (#229 / 11.14e, SimSnapshot::prop_at); real base 11.14j, PropBook::prop_at; say what
  was re-run after the port.

Reviewer notes (brief, not defects): duplicated MAX_PROPS/MAX_SIDE/MAX_PERCENT sf_data vs sf_sim untied; props not
checked against terrain/ore/start objects; mission.rs doc "Nothing reads it yet"; World::cost/passable ignore props;
reap_props refresh per prop (epoch count in #227 depends on it); crusher ignores movement.restricts; #227 epoch lag
holds only via refresh_sectors early return; #231 vs #233 comment disagree on picking props; #229 must be closed not
merged; FORMAT_VERSION stays 8 though section E widened (state the decision); restore check could verify at/edge for
fallen AttackProp; force-fire Shot target=attacker hp_after 0 vs field doc; weapon at 0 % vs a kind fires forever;
Ctrl shared with GroupAssign.

Lane clash (merge-tree #233 tip vs #243 tip): 7 files: runner.rs (2 hunks), instancing.rs ~1383 (fall pose vs gear
model_matrix: needs design, both must reach the matrix), sf_render lib.rs pub use (FallPose vs GearPhase), sf_data
mission.rs (props vs light: keep both), rules/README.md, progress.md, LICENSES.md. fx.rs auto-merges but prop smoke
uses old puffs (port to 11.11f soft smoke later). Content lane #242 inherits the same instancing/lib hunks. Vehicle lane
#241/#244 vs #233: LICENSES, mission_files.rs count (4->5), progress.md.
Cheapest order: rebase lane onto main (A1), then one engine-lane join resolving instancing.rs + mission.rs by hand.
