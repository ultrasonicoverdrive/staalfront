# Plan 1: WP11.11j2c "grass shapes" (`wp/11.11j2c-tuft-atlas`, after #292)

**Goal.** Close up, grassland reads as patches of different plants with bare gaps, not a row of similar cards. Limits unchanged (tuft to ground dE 8, bodies 12).

**Facts**
- Every grass cell is one recipe: 80 to 110 blades crowded to the middle, all rooted on one row (`tools/sf_terrain_gen/src/tufts.rs:236-268`, `root_y` at `:222`). That gives six near-identical domes with a straight foot.
- Atlas: 1024 x 512, 8 cells of 256, border 4 (`assets/config/terrain_gen.ron:63-83`). The engine uploads one array layer per cell with guarded mips (`crates/sf_render/src/tufts_gpu.rs:254-294`), about 2.8 MiB.
- The cell index has 3 bits, so 8 cells is a hard cap (`crates/sf_render/src/tufts.rs:270-285`, `TUFT_CELLS` `:26`; `assets/shaders/tufts.wgsl:117-119, 218`).
- The pick is uniform per kind: `cells[bits % len]` (`tufts.rs:645`). Density depends only on layer and bareness (`tufts_on`, `:408-424`), so the spread is even.
- `shift_onto` holds each cell's mean on the ground tint (`sf_terrain_gen/src/tufts.rs:184-205`). Contrast inside a cell therefore does not move `TUFT_DE`.
- Bit 3 flips something in the shader (`tufts.wgsl:257`), probably a mirror.
- Licence row: `assets/LICENSES.md:775` (own work, generated). It stays; only the wording changes.

**Decisions, the first two carry the package**
1. **Sixteen distinct shapes** (atlas 1024 x 1024, 4 bits, about 5.6 MiB).
   - Green, 6: tall fan; short dense; flat clump (wide, 15 cm high); sparse wisps (15 to 25 blades); seed heads (stalks at least 2 texels, straw tips); weed (broad leaves plus a few muted dots: ochre, dusty white).
   - Dry, 5: tall straw; dead bent grass (high lean and bend); flat mat; seed heads; sparse.
   - Mixed 2, stones 2, one spare.
   - Generator changes: 2 to 4 sub-clumps per cell in place of one dome; back blades drawn first and darker; **ragged foot** (root rows jittered over the lowest 8 %, outer blades start higher).
   - Sizes come per shape through `world_mm`, which exists already.
   - The index bit comes from the yaw, which needs few bits once #292's fix makes cards camera-facing.
2. **The mix: clumps and drifts** in the scatter, at load time, zero frame cost.
   - Seeded value noise on a 5 m lattice scales density from 0 to `clump_max` (start 1.6), mean 1.
   - A second lattice (8 m) picks a favoured shape per patch through weights, so seed heads and weeds come in drifts (weeds about 4 %, seed heads about 10 %).
   - The expected count is summed per metre from the noise, so the early cut stays right.

**Options, not in the first round**
- O1: light over the card (normal bent across u in the shader, after the mirror). Do not bake side light into the atlas, because the mirror would flip it.
- O2: a 2048-wide atlas or normal maps. Rejected for VRAM and work.
- O3: wind per shape.
- O4: more flower colours.

**Steps (about 14 h)**

| Step | Hours |
|---|---|
| Generator shape kinds and config keys (`sub_clumps`, `foot_pct`, `heads`, `leaves`) | 5 |
| 16 layers: bits, `TUFT_CELLS`, uniform arrays, manifest | 2 |
| Scatter noise and weights, plus `clump_max` and `clump_m` in `terrain_look.ron` | 3 |
| Tests, pins, goldens | 2.5 |
| Pictures and docs | 1.5 |

**Tests (CPU first)**
- `sf_terrain_gen/tests/tufts.rs`:
  - `the_shapes_differ`: pairwise alpha-mask overlap of the grass cells at most 60 %.
  - `no_cell_has_a_straight_foot`: the lowest opaque row varies by at least 6 texels across columns. This replaces the foot half of `roots_stand_on_the_ground_line_and_the_top_row_is_clear`.
  - `flowers_are_muted_and_few`: saturation and share capped.
  - Existing coverage, border and mip tests extended to 16 cells.
- `sf_render --lib tufts`:
  - `tufts_stand_in_clumps`: variance of per-25 m2 counts is at least 3 times Poisson, and the map total is within 3 % of the unclumped one.
  - `a_patch_favours_a_shape`.
  - The worker and early-cut tests re-pinned.
- `terrain_readability`: `tufted_grounds_with` multiplies the share by `clump_max`. `TUFT_DE` grows to the new grass cells. `mixed <= 2.5` is kept.

**Mutations**

| Mutation | Fails |
|---|---|
| Noise factor constant 1 | `tufts_stand_in_clumps` |
| Uniform pick | `a_patch_favours_a_shape` |
| `foot_pct` 0 | `no_cell_has_a_straight_foot` |
| Cell mask 4 bits back to 3 | goldens and the cell-range test |
| `clump_max` left out of the share | readability pin |

**May move:** `tufts.png`, the tuft manifest, the pins in `tests/tufts.rs:184-185`, both tuft goldens, scatter count and hash pins, `TUFT_DE`, `LICENSES.md:775`.
**May not move:** splat tiles and their pins, every other golden, `max_drawn` 48000, `max_total`, the limits 8 and 12, `BARE_EARTH_MISSES` (or its empty successor), `sf_sim`.

**Commands**
```
python -I scripts/cargo_slot.py a run -p sf_terrain_gen
python -I scripts/cargo_slot.py a test -p sf_terrain_gen --test tufts
python -I scripts/cargo_slot.py a test -p sf_render --lib tufts
python -I scripts/cargo_slot.py a test -p sf_render --test terrain_readability tuft
python -I scripts/cargo_slot.py a test -p sf_render --test gpu tufts_gpu
python -I scripts/cargo_slot.py a test --release -p sf_render --test gpu tufts_cost -- --ignored --nocapture
```

**Pictures** (`docs/screenshots/wp11.11j2c/`, cameras of the j2b README, riflemen and heavy tank from a match file): close day, units at 0.12, dusk, earth edge, start zoom 0.30, before and after, plus the generator's atlas sheet.

**Risks**
- Thin stalks shimmer at `mip_bias` -1. Keep them at least 2 texels and use the review's 8-shift test.
- Dense clumps raise local overdraw and `mixed`; lower `clump_max` if so.
- Flowers can read as pickups or noise. Drop the weed cell if they do.
- This rests on #292's card fix, so start only after it merges.

**Not verified**
- GTX 1650 cost. The +0.18 ms in #292 is a laptop GPU. Instance count and quad are unchanged, so I expect the same.
- What bit 3 does exactly.
- Whether the WGSL uniform layout has room for 16 entries without other changes.
- The pictures themselves.

# Plan 2: WP11.11j1b "cracked-earth colour" (`wp/11.11j1b-earth-colour`)

**Done:** merged as #295 with mean (114, 91, 62). The hand estimate of the body's Lab below was wrong; the measured values are in `docs/progress.md`.

**Goal.** Empty `BARE_EARTH_MISSES`: the v3 Meridian rifleman reaches about 12.5 on bare cracked earth, by moving the ground only.

**Facts**
- The pins are 10.38, 11.30 and 11.93 (`crates/sf_render/tests/terrain_readability.rs:2411-2415`). They are on `origin/main` already, so this package does not need #292.
- The test measures the layer's `far_mean` (110, 94, 63) lit level under `Lighting::default` (`:2301, 2420`). The splat layers are not in `terrains()`, so no graded, shadow or occlusion test sees them.
- Earth `mean` is (108, 92, 62) (`assets/config/terrain_gen.ron:34`).
- The plan table is (112, 94, 66) with tolerance 6 (`tools/sf_terrain_gen/tests/terrain.rs:368`). Config pin at `:52`; byte pins at `:180, :191`.
- The rifleman wears olive #6B7045 on top, legs and helmet (`tools/asset_gen/set_v3/figure_v4.py:11, 354, 370`).
- The tuft tints use only the grass tiles and the stone tints (`tools/sf_terrain_gen/src/tufts.rs:65-83`).

**Direction, by hand**
- Earth as shown: about L 38.5, a +1.4, b 19.4.
- Olive body at mixed light: about L 37, a -8, b 19; dE about 10 to 11, which matches the pins.
- The gap is almost all on the green-red axis; lightness and yellow are equal. So **push the earth redder**: R up, G slightly down, L kept.
- Darker gains about 0.6 for 8 RGB and nears mud. Lighter nears sand hulls and roads. Both rejected.
- Start value **(113, 91, 62)**, estimated +2 to +2.5. Fallback (114, 91, 63). Both lie inside the table tolerance. The builder prints body and ground Lab first, then tunes to 12.4 to 12.8.

**Effects (estimates on pure paints)**

| Against the earth | Before | After |
|---|---|---|
| Dry grass | 10.0 | about 11.5 (reads more apart, a gain) |
| Road | 24.8 | about 24 |
| Ore, full | 16.9 | about 15.5 (the nearest neighbour) |
| Sand parts in shade | 16.8 | no real change |
| Veyran slate, charcoal, crimson | 25 to 32 | crimson about 2 nearer, still about 29 |
| Meridian blue | 33 | no real change |

Look: a slightly more terracotta brown, warm against the straw grass.

**Steps (about 3 h)**

| Step | Hours |
|---|---|
| Print the Lab values | 0.3 |
| Change `mean`, regenerate | 0.3 |
| Pins and goldens | 1 |
| Rewrite the test | 0.5 |
| Pictures and docs | 0.9 |

**Tests**
- `tufted_grass_keeps_the_body_limit_of_12`: the table is removed, every unit at least 12 on every layer.
- New `the_rifleman_has_room_on_cracked_earth`: the worst case is at least 12.3.
- An ignored report `splat_layer_margins_report`: per shipped light and grade, print only.
- `layer_means_and_contrast_hit_the_plan_table` and the mix test at `terrain.rs:446` stay green.

**Mutations**

| Mutation | Fails |
|---|---|
| `mean` back to (108, 92, 62) | the body test and the config pin |
| A changed `contrast` | the table test |

**May move:** `earth_cracked_albedo.png`, `splat_manifest.ron` (mean and far mean of that row), `terrain.rs:52, 180, 191`, `terrain_splat_close_320.png`, `terrain_splat_far_320.png`, both tuft goldens (their scene has earth: `tufts_gpu.rs:390`), `docs/rules/terrain.md:443-446`.
**May not move:** `earth_cracked_nr.*` (`:181, :192`), the other four layers, `tufts.png` and its pins, `TUFT_DE`, the limits, every other golden.

**Commands**
```
python -I scripts/cargo_slot.py a run -p sf_terrain_gen
python -I scripts/cargo_slot.py a test -p sf_terrain_gen --test terrain
python -I scripts/cargo_slot.py a test -p sf_terrain_gen --test tufts
python -I scripts/cargo_slot.py a test -p sf_render --test terrain_readability tufted
python -I scripts/cargo_slot.py a test -p sf_render --test gpu terrain_splat_gpu
python -I scripts/cargo_slot.py a test -p sf_render --test gpu tufts_gpu
```

**Pictures:** the earth edge round the ore with riflemen of both factions and a tank standing on the earth, day and dusk, before and after; one with the road and dry grass in frame.

**One package with plan 1?** No. Two PRs, this one first.
- It is 3 h, starts from main today and unblocks 11.13c.
- The shared files are only the two tuft goldens and separate rows of separate pin tables.
- Merged together, a golden diff would have two causes.
- Whichever merges later re-makes the tuft goldens; #292's fix round does so as well.

**Risks**
- The real body is a mix (webbing, skin, bedroll), so the start value may be off by about 1 dE.
- The report may show a preset or shadow case under 12. That is a finding to report, not something to hide.
- Ore next to redder earth.

**Not verified**
- The rifleman's true mean Lab.
- That the normal and roughness bytes are independent of `mean`.
- Whether `sf_game` pictures or the 11.12r preview sheets are pinned and move.
- Every dE figure above; all are hand estimates.
