# Sweep #244 round 2 (65398fd2), Fable low 17-12-2026 — NOT READY. Round 3 (Opus low) AFTER content-lane round merges up.
Defects: A1 determinism lint red: float literals in comments/asserts crowd/tests.rs:102,103,115,116 (reword).
A2 game CI red on siege muzzle (content round fixes on #237 + merges up) -> then run all sf_game integration tests:
 formation_base ai_in_game bench_scene vehicle_body_sizes ai_screenshot placement_/build_/damage_/barrel_pitch_/selection_screenshot.
A3 stale comments say body not used for slots: unit_defs.ron header 27-31, sf_data units/unit.rs ~281-289,
 sf_sim units.rs with_bodies doc ~268-272, sf_game tests/vehicle_body_sizes.rs:3-4, world.rs:1283-1285 collision_radius_of.
A4 sandbox.rs:445-449 unit_lattice doc vs find_unit literal step 2 (two harvesters overlap 0.2 > HARD_OVERLAP): pass step or fix.
A5 ai_march.rs EXIT_SPREAD doc + test name/comment now false; staging rules make spread worse (regression, flag to owner).
A6 ai_screenshot.rs:271-320 tick 12,400 assumption stale (wave 10,477, win 13,177) — run and fix.
Missing pins: path.rs:1305,1350 arrival slots from body (no test/mutation); rules_digest with/without bodies and two
 values (save.rs:1835); checksum.rs omits body_digest (decide: add or document); replays refused too (say in body).
Weigh: satchel charge reach vs wide bodies (1.25 vs 1.35 centres, harvester) and repair_radius 2 — add a test;
 repair_rate explanation weak (2 tanks now faster); leader pace bound 1.40 at 1.37 measured (2 % headroom);
 formation members-near 65->35, 64->41; m1_ai 12,200 needs owner OK; crowd_perf floor 50; M1_AI_LAST_BUILD
 11,657->12,537 not in table; ai.md rename inside historical text; screenshots are round-1 (retake or fix licence row);
 armed sandbox ordering change unpinned.

DECISION Tijmen 17-12-2026: accepts m1_ai bound 12,000 -> 12,200 (measured 12,097, ~3 % slower because tanks take real room). Put this in the #244 body as owner decision.
