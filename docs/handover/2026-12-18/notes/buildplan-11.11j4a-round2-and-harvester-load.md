_Written by reading only, before round two of WP11.11j4a. Parts 1 and 2 are done in PR #305; where the code went another way it wins (pieces of rock on a lattice instead of the value noise, a lighter earth instead of a darker one, 4 m patches instead of 9), see `docs/rules/terrain.md` "Ore ground". Part 3 is a later package._

# Sweep PR #305 (WP11.11j4a ore ground), look fix plan, harvester load plan

Read-only: diff `origin/main...origin/wp/11.11j4a-ore-ground`, PR text, two pictures. Nothing compiled or run. CI at sweep time: only `lint` and `game-lib-rest` had finished (green); the other 11 jobs were still running.

## Part 1. Sweep

**Defects for the builder before review**

1. `crates/sf_game/tests/gpu/ore_screenshot.rs:239` and `:277`: both assertions are now `abs()`. A swapped level order or a sign flip passes. Give them a direction again: full is cooler (blue minus red) than empty, regrown lies between.
2. `ore_fleck_blobs_are_small` (`tests/cpu/ore_look.rs`): 1800 texels is 11 % of the tile and 55 % of all stone at the full level. The measured largest group is only printed. Pin measured value times 1.3 per level.
3. `docs/rules/terrain.md` "Ore ground" disagrees with the data: "of 24 percent" and "0, 7.7, 15.7, 23.9" (data: 20; PR: 0, 6.5, 13.1, 20.0), minimap "(114,100,108)" twice (data 114,98,106), ground "to 120,84,56" (data 120,76,52). The `glint_texels` comment says the glint blue is 192 (it is 164).
4. `glint_texels`: the bar "blue over ground + 55" sits 1 below a half-blended texel (164 against 52 gives +56). Every share test hangs on that one unit.
5. `nothing_in_the_terrain_is_neon` (`terrain_readability.rs:693`) reads only `color`; the new `bright` (200,210,228) is unchecked.
6. Loader (`terrain_look.rs:340-360`): `period` up to 128 on a 128 texel tile is allowed, so features under 1.5 texels are legal (the cause of the crosses, below). No check `cluster_period <= period`.
7. Minimap rule: `ore[2] + 8 >= ore[0]` holds with zero margin (106 + 8 = 114). "Cool grey" still has red over blue; levels 0 to 2 are warm (-66, -49, -32).

**For the reviewer's brief**

- Shade list: 4 to 17 body misses, counts only, no unit names. The PR itself calls it a real loss.
- `level_textures_agree...` now pins luminance within 8 of level 0: fill is by rule not readable by lightness. No test says adjacent levels differ as seen (for example dE of means).
- `terrain_photo.rs:278-285`: the four old minimap colours are literals; the test name still says "tile mean within 40 of its minimap colour". With the dev switch, ground is copper and minimap grey, unpinned. Fine as a listed gap.
- `gpu::ore_glints_gpu`: no absolute bar at zoom 0.3; the PR admits it pins the mip chain, not the look.
- Band 180 to 255: five mask pins moved. The plan's "may move" items tuft counts and ore dust colour are not mentioned in the PR. Not verified by me.
- Bridge rule flip follows from ore turning grey; harmless. A `LICENSES.md` row for a test source file is unusual.

## Part 2. Fix plan for the look

**Where the grid and crosses come from.** Every ore cell samples the same 128 px tile (`terrain.wgsl:502`, plain sample `:283`); the repeat fix at `:240-281` is photo tiles only and ore is outside the splat family. The bright points are the top 10 % of the same noise as the stone (`terrain_look.rs:532`, `:647`). At 88 lattice points on 128 texels a peak is one texel plus its four axial neighbours half blended: a plus. About 100 of them at the same place in every cell, brightest thing on screen.

**1. Hide the repeat.** Cheapest: extend the generated path at `terrain.wgsl:283` with the existing patch-offset blend (`:251-257`) and slow vary (`:277-278`), behind a per-layer mask like `splat_family_mask` (`:97`). Cost on ore pixels only: one more texture sample and two value noises. Numbers: patches 9 m, vary 0.08. Mean is kept, mips unchanged. `terrain_readability` samples the CPU texture (`:336-404`), not the shader, so it does not move. The shimmer test renders the shader: rerun it.

**2. Rock in earth.** `terrain_look.ron:95-104`: `period` 88 to 28 (pieces about 15 cm, 4 to 5 px at zoom 0.3), `cluster_period` 12 to 5, `cluster` 0.5 to 1.0, `share_percent` 20 to 12, `ramp` 0.08 to 0.05, `color` (112,116,128), `bright_percent` 0. Dark side: about 15 lines in `texel()` (`terrain_look.rs:634-654`), new field `relief: 0.35`, shading from the stone mask sampled one texel down-right. Loader: `period <= 64`.

**3. Browner earth.** Levels now lose green with fill, which gives the brick red. Keep the hue of level 0: (128,96,62), (126,94,61), (123,91,60), (120,88,58). Less and darker stone lifts the mean less, so shade cases should fall toward the ore0 line (1). Not verified; needs the run. Real for a player: the test shades unit and ground together in a structure's full shadow, so only at a field rim beside a refinery. Which units: unknown, the pin has counts only; have the builder print names. Other levers: contact shadows (exist, not counted by the test) and the planned screen-space rim 11.11k3.

**Plainly:** yes, make the ground calm now. "How much is left" is then weak in j4a (12 % stone in four steps plus minimap) and must be carried by j4b crystals and the cargo bar.

**One fix round, 5 h**

| Step | Hours |
|---|---|
| A. Texture numbers, `relief`, loader bound | 2 |
| B. Level colours, minimap re-derived | 0.5 |
| C. Shader repeat break for flagged layers | 1.5 |
| D. Sweep defects 1-7, pictures | 1 |

Tests: `the_shipped_levels_are_pinned`, `ore_levels_differ_by_fleck_share`, `ore_fleck_blobs_are_small`, `the_stone_is_dim_with_a_few_bright_points` (rewrite as "has a dark side"), `bad_glint_numbers_are_refused`, `empty_ore_is_close_to_cracked_earth`, `terrain_readability`, `the_glints_do_not_shimmer_when_zoomed_out`, `ore_screenshot`, new `ore_repeat_is_broken` (two cells 4 m apart differ).

Stop: any island or ring tier miss; shade misses over 17; shimmer at 0.6 over 1.5; goldens beyond the current two; C over 2 h (then drop C, A alone removes the brightest repeat cue).

## Part 3. Build plan "the harvester shows its load"

**Facts**

- Both factions come from one function, `tools/sf_model_gen/src/v6/tracked.rs:950`; bin at `:1157-1211`. The Veyran bin is open at the top (same code; `assets/design/sheets/veyran_harvester.ron:5` "big open bin").
- Mouth at 2700 (`:941`), inner walls 130 inset from 1250 to 2640, levels 0 and 1 only (`:1186-1191`). Inner half size about 1.43 x 1.30 at 2200 and 1.34 x 1.08 at 1250, centred on x -1450.
- The "ore" is a fixed flat brown face at 2200 in every level (`:1207-1211`), half a metre under the rim. That is why the bed reads as empty.
- Node tree `hull > turret > barrel`; turret and barrel are empty on the harvester (`:5-6`, `tests/fast/tracked.rs:105-109`).
- Budget 4000 / 1200 / 300; pins 3624 / 1016 / 242 and 3250 / 838 / 196 (`tests/fast/tracked.rs:122-132`). Room at least 376 / 184 / 58.
- Per instance a part gets yaw, pitch and a slide along its own -X (`crates/sf_render/src/model.rs:156-183`); no scale, no free height. `MAX_PARTS` is 4 (`model.rs:64`). Slides are fed by `Instancer::set_recoils` (`instancing.rs:886`).
- Load: `SimSnapshot::cargo_of` (`sim_snapshot.rs:868`); the bar already shrinks in bites (`cargo_view.rs:6-7`).
- Wrecks are drawn by size class, not the unit model (`roster.rs:587-604`). HUD pictures: `assets/ui/pictures/harvester_*` in three sizes.

**Cheapest good way.** A heap mesh in the empty `barrel` node, turned so its slide axis points down. Rest pose is a full bin; slide = (1 - load / capacity) x 1.3 m, so the heap sinks under a lowered floor (1300) and the closed outer walls hide it. No shader or instance-format change. Heap: 6 to 8 lumps on a low mound, in the stone colour of part 2, brown earth between.

**Steps, 6 h**

1. Generator: floor to 1300, heap in `barrel`, three levels (about 120 / 40 / 12 triangles): 2 h.
2. `sf_game`: load to slide, merged into the recoil list in slot order: 1.5 h.
3. Guard: a harvester has no simulated turret, so `joint_angles` falls back to the demo aim (`instancing.rs:1005-1020`), which would swing the heap. Give it a fixed zero aim: 0.5 h.
4. Tests, pictures, docs: 2 h.

**Tests (CPU, fast).** `the_heap_slide_follows_the_load` (0, 1/3, 2/3, full; over capacity clamps), `a_full_bin_shows_the_heap_over_the_floor`, `an_empty_bin_hides_the_heap`, `the_harvester_heap_does_not_turn`, node tree and triangle pins updated. Mutations: slide fixed at 0; slide sign flipped; guard removed; heap in `hull`.

**May move.** Triangle pins, node-tree pin, the seven-material pin if the stone gets its own material, far-level pins, the six HUD pictures, model hashes, `terrain_readability` body means of both harvesters, `harvest_screenshot`.

**Pictures.** 0, 1/3, 2/3, full; both factions; default zoom and close; one unloading sequence.

**Risks.** Demo aim on the heap; the rest matrix turn surviving the GLB loader; heap poking through the belly at level 2; body mean of the harvester shifting on ore.

**Not verified.** That units are millimetres; that the runner's recoil list accepts weaponless units; whether parts cast into the sun shadow map; how the HUD pictures are regenerated.

**With j4b?** Not together: different files, one WP per branch. Harvester load first: self-contained, answers the owner's complaint, no dependency on n4. j4b second. Both take the stone colour from the `Flecks` colour in `terrain_look.ron`, so do the part 2 fix round before either.
