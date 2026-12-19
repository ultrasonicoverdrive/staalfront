# Sweep #244 after round 3 (head 7a10db73, Fable low, 17-12-2026): NOT READY -> round 4 (Opus low)
D1 CI test (game) red: harvest_screenshot.rs:352 (panic :191 "not reached within 9000 ticks"); 7 harvesters 2 cells
   apart overlap with body 2.2; queue spots/approach in harvest.rs not spaced for the body; one queued harvester at
   dy -0.92 vs assert >= 1.0. Measure the rule before any re-pin.
D2 26 sf_game test binaries after harvest_screenshot never ran. Round 4: run `cargo test -p sf_game --no-fail-fast`.
D3 damage_screenshot.rs:815-830: assertion switched off whenever another structure is damaged (always, Veyran pass).
   Narrow it: count anchor puffs per entity/footprint, or assert the check ran in one pass.
D4 PR body: says selection_screenshot back at main's values (false); D1 not mentioned.
D5 stale docs: sandbox.rs:19 ("lattice of two cells"), crowd.rs:3 ("radius is half the size").
Weak pins: sandbox overlap test checks after world.step() (check planned cells); start_harvest lattice untested;
   neutral front unchanged only by distance; mixed-kind groups unpinned; no pin that the bridge's digest holds bodies.
DECISION (orchestrator, 17-12-2026) satchel vs harvester: option 1, contact rule. A weapon also reaches a target when
   the two collision bodies touch: in reach if d <= range + size_t/2 OR d <= (body_a + body_t)/2; min_range unchanged.
   One helper used at arrival (orders.rs:700,735), fire check (weapons.rs:1286) and target choice (targeting.rs).
   Only satchel (range 0.5) qualifies; no data/digest change. Flip the test to expect a hit, with mutation. Measure
   whether the team rests <= 1.35; if not add REST_OVERLAP slack. Check no shipped pin has a team attacking a harvester.
