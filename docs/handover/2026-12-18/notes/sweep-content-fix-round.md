# Verification sweep, content lane after fix round (Fable low, 17-12-2026)
Fixes present and merged up; #226 #230 #237 #239 #236 green. Open:
1 docs/rules/vehicle_kit.md:150 (harvester tris stale: tracked.rs pins 3624/1016/242, 3250/838/196) and :168 (heavy
  tank geometry share now 8.4/9.2 %).
2 tools/sf_model_gen/tests/wheeled.rs:191 geometry band still 10-18 % (0.101/0.102 measured) -> 8-18 % like sisters.
3 vehicle_look_tests.rs:112-115 + #237 body: comment mixes sheet 0.65 (whole barrel subtree, ~4.48 m) with
  muzzle_x 4.0 m pivot-to-muzzle. Reword.
4 paint/detail.rs:319-321 (#241) doc says 1 vs 8 threads; test is 1, 3, 8. #241 body: "Re-pins: none" false, no
  fix-round section, test counts stale.
5 vehicles.rs:170,177 (#239/#244) comments say others keep v5 geometry: false.
6 #234/#242 red: sf_render terrain_readability.rs:877 (water cases differ) -> join J3. #234 lacks licence rows
  wp11.12h/j (merged #230 before the row commit) -> comes with join.
7 #244 game: damage_screenshot.rs:816 "veyran: no damage puff at the dead plant's anchors" 716 vs 706 (new, from
  #244's own changes) -> round 3. Lint crowd/tests.rs decimals -> round 3.
8 Screenshots wp11.12j/j2/k show old stripe layouts (retake at join). Turret triangles outside stripe-width check
  (tracked.rs:172-181, vehicle_kit.rs:586); merged-neighbour stripes unchecked. #213/#216 not rebased (progress.md).
9 #237 alone covers 8 of 14 masked files: merge #237 and #239 together. #236: no gain -> close (Tijmen/orchestrator).
Stale bodies: #237 round-3 paragraph pins, CI pending lines in #237/#239.
