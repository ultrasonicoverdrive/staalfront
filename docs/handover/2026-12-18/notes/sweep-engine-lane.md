# Pre-review sweep, engine lane #211 #215 #217 -> #219 #221 #224 #228 #238 #240 #243 (Fable low, 17-12-2026, read-only)

Staleness: lane bottom #211 (11.11a-0) -> #215 (a) -> #217 (b) -> #219..#243. Merge-base 3fb9ea46 (#210), 3 commits
behind main (#214, #212, #235). #211 CONFLICTING (docs/progress.md); runner.rs conflicts with main from #224 up.
#224/#228 depend on #216 (11.12f fx-gen, open vs main) for real atlas/flipbook.

Concrete defects:
1 #219 terrain receiver of sun shadow unpinned (terrain.wgsl:347; no test with set_terrain + set_sun_shadow).
2 #219 skinned caster unpinned (no skinned + shadow test).
3 #219 strength 0 not "off": sun_shadow.rs:66 halves blobs when sun Some, pass still runs.
4 #221 VRAM claim 124,416,000 / +99.5 MB wrong; code 116,121,600 / +91.2 MB (msaa_gpu.rs:324, rules/msaa.md:14,
  progress.md:4506, body).
5 #224 PR body is #225's body (crushing props). Needs own body with checklist, mutations, re-pins.
6 #224 decal sun shadow unpinned (decal_gpu.rs:196 no set_sun_shadow).
7 #228 smoke sun shadow unpinned (smoke.wgsl:188; smoke_gpu.rs no shadow).
8 #238 foliage_look.rs:188 test matches "\n" -> fails on CRLF Windows checkout (same class as I1 in destruction lane:
  add .gitattributes eol=lf for *.ron and fix tests).
9 #238 docs/conventions.md:328 still says MASK is refused.
10 #238 sf_asset_check check.rs:540 counts MASK atlas as team mask -> false team-mask finding on every tree.
11 #238 wind uses wall clock (runner.rs:3937 started.elapsed()) -> sways when paused, --shots not reproducible.
12 #240 team-material vertices in a detail part take surface path with texel at uv (0,0) (scene.wgsl:257/:233/:161):
  wrong rough/metal on team colour, possible NaN. No test.
13 #240 sf_asset_check check.rs:472 warns "engine reads no other slot"; detail image outside texture budget count.
14 #243 zoom spins the gear: GearPhase::at (instancing.rs:533) divides accumulated phase by drawn scale; camera scale
  ramps 0.45..2.5 -> wheels spin during zoom. Divide the per-tick increment instead. Test gear_tests.rs:154 pins the
  wrong formula.
15 #243 gear/cutout exclusion per primitive (glb.rs:1310) not per part -> mesh drawn twice (gear opaque + cutout).

Reviewer notes: shadow readability exceptions list (owner decision), fading units cast full shadow, golden tol 2 % any
amount, unused SunShadowGpu.sampler, busy-machine GPU numbers; no centroid interpolation (atlas bleed at MSAA);
decal CPU +1.3-1.4 ms frame p99 with full ring; smoke 1,500 puffs scene p99 6.8 ms (44 % of frame), sun_visibility
per fragment could be per vertex; set_scene cutout meshes draw opaque; foliage cost claim weak; gear: view_shown drop
resets phase, GearLook clone per tick, test assets ship in assets/. Globals copies all consistent; no golden moved.
VRAM budget PLAN B10 is 2 GB.
Scratch copies of diffs: C:\Users\Tijmen!\AppData\Local\Temp\claude\s\217019419651\scratchpad\pr<n>.diff
