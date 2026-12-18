# Pre-review sweep, content/vehicle lane (Fable low, 17-12-2026, read-only)
Repo HAS .gitattributes (binaries only); text still CRLF on Windows. #213 (11.12a painter) is the real bottom, open,
conflicts with main (progress.md). #216 conflicts (progress.md). Vehicle lane merge-base 5971dbba (#214), lacks #212 #235.
CI fail-fast: sf_game red since #237 hides all later sf_game integration tests.

Defects:
- #226, #230, #239, #244: licence rows missing for docs/screenshots/wp11.12h, wp11.12j, wp11.12k, wp11.12p.
- #237: CI red vehicle_look_tests.rs:91 siege artillery muzzle rise 1.878 m vs 2.6 +-0.15 (pivot-muzzle ~4.0 m vs 5.5).
  Stale body (heavy tank 20 % gap fixed). Stale docs: vehicle_kit.md:150 "20-30 %", art-style.md:76,117 "20-25 %" and
  "not enforced", rust_painter.md:91,117,153,188 band 3-25 %.
  G-C1 gap: top-down 10-18 % asserted on unpainted TEAM geometry (tracked.rs:163, vehicle_kit.rs:560, wheeled.rs:188),
  not on shipped glb mask; checker TEAM_MASK_TOP_SHARE still (0.05,0.40) check.rs:45; vehicles.rs:216 only <=0.40.
  Fix: assert facts.mask_top_share[0] in 0.10..=0.18 on the 14 masked files; set checker top band. 1.2 m cap: no check
  that neighbouring stripes merge; turret triangles not in the triangle check.
- #239: stale body after round 2.
- #241: CI red source_assets.rs:78 (want list 52-58 lacks meridian_heavy_tank_v6_detail.glb) -> paint_detail never ran
  in CI. Check detail_image thread-count independence (detail.rs:317). Conflict with #242 in paint/out.rs.
- #244: CI red tournament_decided.rs:138 (1275 vs 1224) unreported. FALSE claims: mass unchanged (crowd.rs:542 ceil ->
  harvester 2.2 -> mass 3); "only spacing changes": size/2 = radius_of feeds weapon reach (orders.rs:700,735,
  targeting.rs:627,666,711, weapons.rs:1286), projectile hit radius projectiles.rs:285, splash weapons.rs:1202, seen
  targeting.rs:342, guard leash orders.rs:680, formation spacing formation.rs:1362 path.rs:1304,1349, wrecks,
  units digest units.rs:310 (old saves digest mismatch). Stuck unit pinned (formation_base.rs:590-600 far_from_goal
  6 -> 31/42). repair_rate balance moved 3 -> 4 tanks. Bounds loosened (crowd_perf, formation, ai_in_game, ai_march).
  crowd_jam/bridge_200 run on frozen defs (old sizes).
- #234: CI red anim_tests.rs:227,244 (textured lists now include neutral_prop_*); terrain_readability.rs:877 shadow
  exception list moves with v6 vehicles (lane-join effect); CRLF prop_fx.rs:311 (from #232). Diff includes #230 + #238
  merges (unreviewable vs base).
- #242: inherits #234 reds.
- #236: duplicate of #235 (main has profile.dev opt-level 1) -> close or reduce to package."*" opt-level 2 + re-measure.

Semantic join failures: terrain_readability pins (engine x v6), anim_tests lists (vehicles x props), mission_files
count (5 vs 7 vs #233), source_assets list, #244 sizes vs destruction-lane sf_game tests, decal/smoke look need #216
files, #240 ignored loader test needs #241 asset.
Scratch: C:\Users\Tijmen!\AppData\Local\Temp\claude\s\217019419651\scratchpad\
