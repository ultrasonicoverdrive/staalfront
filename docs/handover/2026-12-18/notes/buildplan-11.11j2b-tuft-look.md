# Build plan WP11.11j2b "tuft look" (read-only, 22-12-2026)

Nothing was compiled, run or written. All line numbers are `origin/wp/11.11j2-tufts` at d861179d (PR #288). The four pictures named in the brief were viewed from that branch. No EA, OpenRA or Relic source was consulted.

Branch `wp/11.11j2b-tuft-look`, from `main` after #288 merges. About 10 h. **Complex** (pipeline state, shader geometry, scatter hash, look file, goldens), though each step is small.

## 1. Goal and out of scope

Goal: tufts read as soft grassland that never competes with units.
- The ambient occlusion no longer sees tufts.
- A tuft is one card turned to the eye, not a cross.
- Grass tufts thin out where the ground already reads as bare earth.
- The scatter of a 1024 m map takes 50 ms or less at the shipped density.
- The three test points of the review are closed.

Out of scope: the atlas and its generator, `sf_sim`, wear stamping (j3), the cracked-earth colour (section 9), lazy per-chunk scatter (section 12).

## 2. Facts

| Fact | Where |
|---|---|
| Tufts write depth, compare `Less`, blend `REPLACE`, haze mask `untouched_target()` | `crates/sf_render/src/tufts_gpu.rs:333-353` |
| Draw slot: terrain, cell overlay, decals, **tufts**, contact shadows, haze islands, ground dust, static meshes, units, cutouts, effects | `crates/sf_render/src/renderer.rs:3206-3258`, `:3262-3284`, `:3286` on |
| Decals and contact shadows test `LessEqual` and do not write depth | `decal.rs:770`, `shadow.rs:197` |
| The occlusion runs after the scene pass and reads sample 0 of the scene depth; a tap counts by how far it rises over the pixel's surface within `radius_m` 0.7 | `renderer.rs:3508-3516`; `assets/shaders/ao.wgsl:63-66, 159-160`; `assets/config/ao_look.ron` |
| The composite reads the same depth for the upsample and for the haze's world position | `assets/shaders/composite.wgsl:83-84, 175-176` |
| Soft smoke reads the same depth, in its own pass after the composite | `assets/shaders/smoke.wgsl:240-243`; `renderer.rs:3526` on |
| The camera has no yaw: eye at +z of the focus, forward `(0, -sin p, -cos p)` | `crates/sf_render/src/camera.rs:306-308, 323` |
| The scatter walks chunks and rows in ascending z, so the buffer runs far to near for that camera; `select` puts the chosen chunks back in index order | `crates/sf_render/src/tufts.rs:463-470, 613` |
| A tuft is two vertical cards a quarter turn apart, 8 vertices, 12 indices | `assets/shaders/tufts.wgsl:222-226`; `tufts_gpu.rs:20` |
| The colour pull is `max(ground_blend, fade)` towards `splat_far_mean` of the leading layer | `tufts.wgsl:254-256` |
| Kind and density come from `leading()` alone: the layer with the largest weight, green being the remainder | `tufts.rs:353-365`; `crates/sf_data/src/terrain_weights.rs:270` |
| The ground shows every layer whose score (height times ramp plus weight) is within `height_sharpness` 0.15 of the best, so a layer 0.15 to 0.2 behind in weight still wins where its height texel is higher | `assets/shaders/terrain.wgsl:423-424, 448-455` |
| Earth reaches weight 200 of 255 within 3 m of a road | `assets/config/terrain_weights.ron:5` |
| Per candidate: FNV-1a over 16 bytes, PCG seeding (2 steps), up to 4 draws, `family.clear`, `ground.height` in `f64`, two pushes into unreserved vectors | `tufts.rs:343-350, 526-549`; `crates/sf_math/src/hash.rs:49-66`; `rng.rs:72-80` |
| The loop runs `k in 0..=whole`: at `per_m2` 2.0 that is 3 generators a metre, the third always thrown away (`part` is 0) | `tufts.rs:522-530` |
| `thin` runs after every candidate was built: copies all ranks, `select_nth_unstable`, copies the kept | `tufts.rs:627-646` |
| `TerrainGround::new` copies `(w+1)(h+1)` heights per scatter | `tufts.rs:457`; `ground.rs:92-98` |
| Shipped numbers: `per_m2` 2.0, scale 1.0 to 1.5, `ground_blend` 0.1, `max_drawn` 48000, `max_total` 400000 | `assets/config/terrain_look.ron:134-162` |
| `a_tuft_is_close_to_the_ground_it_stands_on` asserts only dE <= 8 (measured 6.3 to 7.0) | `crates/sf_render/tests/terrain_readability.rs:2327-2343` |
| The screen share bound assumes two cards: `sqrt(2) / tan(pitch)` | `terrain_readability.rs:2311-2315` |
| `tufts_follow_the_splat_decision` builds a whole runner | `crates/sf_game/src/runner/terrain_photo_tests.rs:76-90` |
| The decision is two free functions on `Options` plus one wiring line | `crates/sf_game/src/runner.rs:1492-1497, 5386` |
| Blockers: structures with `view_shown` only; aprons follow the same rule | `crates/sf_game/src/decal_feed.rs:82-98, 136-139` |
| Ghosts of structures are drawn as models, after the tufts | `crates/sf_game/src/fog_view.rs:205-226` |
| `BARE_EARTH_MISSES`: rifleman 10.38 / 11.30 / 11.93 against the `far_mean` of `earth_cracked` (110, 94, 63) | `terrain_readability.rs:2348-2352`; `assets/terrain/splat/splat_manifest.ron` |
| The earth tile is graded onto `mean: (108, 92, 62)` by the generator | `assets/config/terrain_gen.ron:31-32` |

What the pictures show:
- `tufts_ao_on_off.jpg`: with occlusion every tuft is a dark cross with a dark rim; without it the same tufts are light crosses.
- `tufts_units.jpg`: the field reads as dark blotches at unit scale.
- `tufts_on_day_close.jpg`, `tufts_dusk.jpg`: green tufts stand on the cracked earth beside the apron.

## 3. Decisions (the builder does not choose)

**D1. Tufts stop writing depth; everything else about the slot stays.** `depth_write_enabled: Some(false)`, compare `Less`, same place in the pass.

| Option | Verdict |
|---|---|
| (a) Draw tufts after the occlusion read | Rejected. They would land on the resolved one-sample target while the depth is 4-sample: no alpha to coverage, a hand-made depth test against sample 0, a copy of the haze in the tuft shader, one more pass |
| (b) Mask the occlusion | Rejected. A mask on tuft pixels removes the blob but not the halo, which comes from taps that land on tufts. Fixing that means a mask read per tap or a second mask channel through every scene pipeline, plus 8 MB at 1080p MSAA 4 |
| (c) No depth write | **Chosen.** One line. The depth under a tuft is the ground's, so occlusion, haze and smoke treat it as ground |
| (d) Write the ground's depth from the fragment stage | Same result as (c), costs early depth |

What (c) does to the rest:
- **Occlusion:** blob and halo are gone. A tuft at a wall or under a hull takes the contact darkening of its ground.
- **Units and structures in grass:** they are drawn later and tested against the ground, so they always cover tufts. A tuft never hides a foot or a track. This is the wanted rule, and the cost is that feet do not sink into grass. Only tufts rooted within one card height in front of a model are affected (0.55 m with the new sizes).
- **Contact shadows and ground dust:** now drawn over the tufts in them. Before, the shadow skipped tuft pixels.
- **Haze mask and islands:** unchanged. The haze amount uses the ground point behind the tuft, under 1 m off.
- **Soft smoke:** fades against the ground instead of against card edges.
- **Decals:** unchanged, they come before.
- **Order among tufts:** not sorted. The buffer runs far to near for the fixed camera between metre rows; inside a row the order is by x. Wrong pairs are at most 1 m apart, the same colour, and never change from frame to frame. Judge on picture P1. Fallback if it shows: sort each chunk's kept instances by z after `thin`, estimated 10 to 15 ms at the cap.
- **GTX 1650:** no multisampled depth writes, slightly more overdraw between tufts; D2 halves vertices and fragments. Expect a lower cost than #288, not measured.

**D2. One card a tuft, turned to the eye and leaned back.**
- With an eye: `right` is the horizontal perpendicular of `eye - root`; the card's up axis is the vertical leaned away from the eye by `lean` times the eye's elevation over the root.
- New key `lean`, start 0.5, range 0..=0.8. Visible height share: 0.92 at pitch 45 degrees, 0.77 at 80 (a vertical card: 0.71 and 0.17).
- Without an eye (orthographic): the instance yaw, no lean, as today.
- Yaw bit 0 mirrors `u` for variety; the other yaw bits are used only in the fallback.
- `INDICES` becomes 6. `TuftParams` gets one `vec4` (`lean, 0, 0, 0`), 288 to 304 bytes.
- CPU copy `tufts::card_axes(eye, root, lean) -> (right, up)`.
- Not chosen: a third card (an asterisk from above, 50 % more fragments), a fade of edge-on cards (at pitch 80 every vertical card is edge-on), outward tilt of two cards (still a figure).

**D3. Grass tufts thin out on bare ground.** For a metre whose leading layer is `GrassGreen` or `GrassDry`: `bare = (earth + mud + stone) / 255`, and the density is times `1 - smoothstep(bare_from, bare_until, bare)`. New keys `bare_from` 0.08 and `bare_until` 0.30, range 0..=1, from < until. Stones keep their rule. CPU only.

**D4. Scatter speed.** In this order:
1. One generator a metre: `words(seed, x, z)`, candidates drawn in sequence, the fraction word drawn only for the last candidate.
2. A count pass first (sum of the density per family metre, no hashing). If it exceeds `max_total`, a candidate whose rank is at or over `1.1 * max_total / expected` of the range is dropped right after its rank draw, before place, border test, height and push. The exact `thin` still runs on the rest, so the cap and the equal chance hold.
3. Reserve `instances` and `ranks` from the count.
4. Reserve option if still over 50 ms: read the four corner heights from the map directly instead of building `TerrainGround`.

Step 1 changes every tuft: the pinned hash of the 64-cell map and both goldens are re-made once, together with the look.

**D5. The decision on tufts becomes one pure function.** `terrain_sets(options, root) -> (photo, splat, tufts)`; `decide_terrain_photo` only assigns the three.

**D6. A structure remembered in the fog: documented, not changed.** The fix is not one line (signature, loop, call site, test). The behaviour matches the aprons, which also go when the structure is not seen. After D1 the ghost model covers the tufts it stands on anyway; only the apron margin grows back.

**D7. Starting numbers.**

| Key | #288 | Start | Why |
|---|---|---|---|
| `per_m2` | 2.0 | 2.5 | many small tufts instead of few large |
| `scale_min`, `scale_max` | 1.0, 1.5 | 0.7, 1.1 | tallest card 0.55 m |
| `ground_blend` | 0.1 | 0.25 | 0.1 was chosen to fight the occlusion |
| `density` | 1.0 / 0.7 / 0.15 / 0.3 | 1.0 / 0.8 / 0.10 / 0.25 | fewer stones on earth |
| `max_drawn` | 48000 | 48000 | half the vertices of before |
| `max_total` | 400000 | 600000 | `m2` had 312,986 at 2.0; 9.6 MB of instances at the cap |
| `lean`, `bare_from`, `bare_until` | - | 0.5, 0.08, 0.30 | D2, D3 |

Coverage (`per_m2` times mean scale squared) drops from about 3.1 to about 2.0.

## 4. Steps

| Step | What | Files | Hours |
|---|---|---|---|
| S0 | Fetch, branch from `main` with #288 in it | - | 0.1 |
| S1 | D1, the three depth tests, comment and doc wording | `tufts_gpu.rs`, `tests/gpu/tufts_gpu.rs` | 1.0 |
| S2 | D2: shader, indices, params, `card_axes`, key `lean` | `tufts.wgsl`, `tufts_gpu.rs`, `tufts.rs`, `terrain_look.rs` | 2.0 |
| S3 | D3: keys, scatter, tests | `tufts.rs`, `terrain_look.rs`, their tests | 1.0 |
| S4 | D4 with the ignored measure; measure before and after | `tufts.rs`, `tufts/tests.rs` | 1.5 |
| S5 | D5, D6, readability pins and the new share bound | `runner.rs`, `terrain_photo_tests.rs`, `terrain_readability.rs` | 1.0 |
| S6 | Tune on pictures (section 5), cost probe once on the laptop GPU | `terrain_look.ron` | 2.0 |
| S7 | Goldens, pins, docs, mutations, PR body | tests, docs | 1.5 |

Mechanics first, numbers last: goldens and pins are written once, at S7.

## 5. Tuning on pictures

Four fixed shots at the cameras of #288 (close day, units, dusk, earth edge), occlusion on, MSAA 4. One knob per round, at most three rounds, in this order: `ground_blend` (0.15 / 0.25 / 0.35), scale, `per_m2` (2.0 / 2.5 / 3.0).

Stop when all hold:
1. Printed tuft-to-ground dE of the six grass cells is between 4 and 6.
2. The printed mean shift (`mixed`) is at most 2.5 on every ground.
3. `tufted_grass_keeps_the_body_limit_of_12` passes with no new entry.
4. Close shot: no tuft reads as a figure; no dark rim round any tuft.
5. Units shot at the start zoom: the grass reads as texture, and no tuft covers any part of a unit.
6. Earth-edge shot: no green tuft on ground that reads as plates.
7. `tufts_cost`: no more than #288's +0.21 ms at 4 samples, 20 m.

If three rounds do not reach it, ship the best round and name the criteria that failed in the PR.

## 6. Tests (all small)

`crates/sf_render/src/tufts/tests.rs`:

| Test | Asserts |
|---|---|
| `the_same_map_gives_the_same_tufts` (re-pinned) | count and hash of the 64-cell map |
| `the_early_cut_keeps_the_tufts_of_the_full_thin` | `max_total` 500 on the 64 m map: instances equal to the path without the early cut |
| `grass_tufts_thin_out_towards_bare_ground` | hand masks: bare 0 full count; bare at `bare_until` no grass tuft; halfway 30 to 70 %; earth leading still gives stones |
| `the_card_turns_to_the_eye_and_leans_back` | `card_axes`: right is square to the eye's direction; up has `cos(lean * elevation)` on y; no eye gives the yaw |
| `what_the_scatter_costs` (ignored) | prints ms for `m1` and a generated 256-cell map, release |

`terrain_look/tests.rs`: `the_shipped_tuft_numbers_are_pinned` and `the_loader_refuses_broken_tuft_numbers` extended with `lean`, `bare_from`, `bare_until`.

`tests/gpu/tufts_gpu.rs`:

| Test | Asserts |
|---|---|
| `the_occlusion_does_not_see_the_tufts` | occlusion on with `set_ao_debug(true)`: tufts on and off give the same bytes, at 1 and 4 samples |
| `a_contact_shadow_darkens_the_tufts_in_it` | inside the shadow, at least 90 % of the tuft pixels are darker with the shadow than without |
| `no_tuft_covers_a_model` | a box at the focus: every pixel of the box is equal with tufts on and off |
| `tufts_show_their_face_from_above` | at pitch 80 the tuft pixel count with `lean` 0.5 is at least 1.8 times that with `lean` 0 |
| `the_ground_blend_pulls_the_colour` | tuft pixels are nearer the tufts-off picture at blend 1 than at blend 0; pin the measured ratio |
| `tufts_goldens_match_on_the_software_adapter` | both goldens re-made |

`tests/terrain_readability.rs`:
- `a_tuft_is_close_to_the_ground_it_stands_on`: a table `TUFT_DE` of the six measured values, each within 0.1, and each smaller by at least 0.3 than the same cell at blend 0 (`tufted_grounds_with(light, look)`).
- Share bound for one leaned card: `1 / sin(pitch)` in place of `sqrt(2) / tan(pitch)`.

`sf_game`: `tufts_follow_the_splat_decision` calls `terrain_sets` on `Options::parse` for the four cases, no runner.

## 7. Mutations that must fail a named test

| Mutation | Fails |
|---|---|
| Depth write back on | `the_occlusion_does_not_see_the_tufts`, `no_tuft_covers_a_model`, `a_contact_shadow_darkens_the_tufts_in_it` |
| `lean` not read in the shader | `tufts_show_their_face_from_above` |
| Card not turned to the eye | the goldens, and `card_axes` if the copy is mutated |
| `ground_blend` 0 in the RON | `a_tuft_is_close_to_the_ground_it_stands_on` |
| `ground_blend` ignored in the shader | `the_ground_blend_pulls_the_colour` |
| Bare factor dropped, or applied to stones | `grass_tufts_thin_out_towards_bare_ground` |
| Early-cut margin 1.1 to 0.9 | `the_early_cut_keeps_the_tufts_of_the_full_thin`, `the_map_total_holds_the_cap` |
| Seed left out of the per-metre hash | `the_same_map_gives_the_same_tufts` |
| `terrain_sets` gives tufts without the splat | `tufts_follow_the_splat_decision` |

## 8. What may and may not move

- May move: `tufts_msaa1_256.png`, `tufts_msaa4_256.png`, the 64-cell count and hash, the shipped tuft numbers, `TUFT_DE`, the counts and costs in `docs/rules/terrain.md`.
- Must not move: every other golden under `crates/sf_render/tests/golden/` (splat, decal, foliage, occlusion, haze), the three values of `BARE_EARTH_MISSES` (they depend on the bare ground only), `AO_MEAN_FLOOR`, `MIN_MEAN_DE`, `sf_sim` goldens, `assets/scenarios/*.expected`, the generator's byte pins.
- `sf_game` pictures taken through the game path with tufts on may move; the builder lists each by file or says there is none.

## 9. Point 7: the rifleman on cracked earth

- **Smallest honest fix: the ground.** Move `mean` of `earth_cracked` in `terrain_gen.ron` and regenerate. j1 chose that colour without measuring it per layer, and the ground stays. The v3 rifleman's paint would be thrown away by 11.13c.
- **Size:** the worst case needs +1.62 dE; aim for 12.5. The direction depends on the body's Lab against the ground's. The builder prints both first.
- **Not in this package.** It moves the albedo PNG, `splat_manifest.ron`, the generator's byte pins and the two splat goldens, which this package lists as must-not-move. Mixing them would give the tuft goldens two causes.
- **Recommendation:** its own simple package, about 3 h, before 11.13c picks cloth colours. Whichever of the two merges second re-makes the two tuft goldens.
- **Until then:** the pin stays exact. It names `set_v3/meridian_rifleman.glb`, so the test fails by itself when 11.13 swaps the model. Add to the 11.13c brief that the v6 rifleman must reach 12 on all five layers and the table must end empty.

## 10. Commands (slot a)

```
python -I scripts/cargo_slot.py a fmt -p sf_render -p sf_game -- --check
python -I scripts/cargo_slot.py a clippy -j 2 -p sf_render -p sf_game --all-targets -- -D warnings
python -I scripts/cargo_slot.py a test -p sf_render --lib tufts
python -I scripts/cargo_slot.py a test -p sf_render --lib terrain_look
python -I scripts/cargo_slot.py a test -p sf_render --test gpu tufts_gpu
python -I scripts/cargo_slot.py a test -p sf_render --test terrain_readability tuft
python -I scripts/cargo_slot.py a test -p sf_game --lib tufts_follow_the_splat_decision
python -I scripts/cargo_slot.py a test --release -p sf_render --lib what_the_scatter_costs -- --ignored --nocapture
python -I scripts/cargo_slot.py a test --release -p sf_render --test gpu tufts_cost -- --ignored --nocapture
python -I scripts/pick_tests.py --check
```

Goldens on the software adapter. No wide picker run.

## 11. Pictures (`docs/screenshots/wp11.11j2b/`, JPG, same cameras as #288)

| # | File | Look at |
|---|---|---|
| P1 | `tufts_on_day_close.jpg` | no crosses, no wrong overlaps between tufts |
| P2 | `tufts_ao_on_off.jpg` | the halves differ only at walls and hulls |
| P3 | `tufts_units.jpg` | units fully in front; shadows lie over the grass |
| P4 | `tufts_dusk.jpg` | no light specks in the low sun |
| P5 | `tufts_earth_edge.jpg` | grass thins out before the plates begin |
| P6 | `tufts_far_pitch.jpg` (steepest zoom that still draws tufts) | cards show their face, the fade has no ring |
| P7 | `before_after_close.jpg` | #288 beside this package |

Docs: `docs/rules/terrain.md` "Grass tufts" (table, the depth rule, the card, the bare rule, the ghost line, counts, cost, mutations), `docs/progress.md`, the header comments of `tufts.wgsl` and `tufts_gpu.rs`.

## 12. Risks

- Unsorted overlap may show on P1; the fallback is in D1.
- A leaned card pokes into ground that rises steeply behind it (top 0.35 m back).
- Large maps stay sparser than small ones: 600,000 on a 1024 m map is 0.6 per square metre against 2.5 wanted. The real fix is scattering per chunk on demand, a package of its own.
- A unit no longer stands "in" the grass. If that reads as floating on P3, the answer is the contact shadow's strength, not depth.
- The early cut assumes at least 10 % spare candidates. With fewer the map ends just under the cap, which still holds.

## 13. Not verified

- Every cost figure for D4 is from reading. By my count the shipped density costs more than the 78 ms measured at 1.2, perhaps 110 to 130 ms; the target after D4 is a guess until `what_the_scatter_costs` runs.
- The cost on a GTX 1650; #288 measured a laptop GPU only.
- The rifleman's body colour, so the direction of the earth move is open.
- Whether the generator shifts the stone cells of the atlas onto the earth mean.
- How `--shots` was driven for #288's pictures, and which `sf_game` picture tests see tufts by default.
- The names of the other GPU test modules (splat, decal, haze, occlusion); they are left out of the commands for that reason.
- That `AoLook::embedded()` exists under that name for the new GPU test; `Renderer::set_ao` and `set_ao_debug` do (`renderer.rs:1512, 1674`).
- The start numbers of D7 are reasoned from the pictures, not rendered.
