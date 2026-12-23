# Build plan WP11.11k3 `haze-rim` (branch `wp/11.11k3-haze-rim`)

## Goal
By day no round patch in the ground under far units. The readability tiers stay: 12 on clear ground at the unit, 10.5 on ring and far ground behind a silhouette, none within 128 px of a glow.

## Facts
- **Cause: the haze island.** It is not grass, fog of war or occlusion. In `hud_factory_selected_1920x1080.jpg` the rifleman's disc is sRGB (81,90,45), the same as unhazed grass at screen centre (80,89,43). The ground beside it is (92,100,76). Solving per channel against the day haze colour (0.30,0.34,0.40) gives haze 0.11 / 0.11 / 0.12. Disc against surround is dE 13.4 (dL 4.6); the squad's is 14.3.
- In `tufts_units.jpg` the green patch is mostly a static green-grass area of the weight mask: it is off-centre from the tank and the riflemen have none. The tank's island adds to it: blue 52 right of the tank against 72 at the same row on the left.
- The island is a world ellipse per contact shadow: flat `half*1.25 + 1 m`, outer `half*2.5 + 2 m`, strength 1 (`assets/config/haze_look.ron` `units`; `assets/shaders/haze_island.wgsl:71-80`). It is drawn at `crates/sf_render/src/renderer.rs:3283` with `Max` blend and depth `Always` (`haze_mask.rs:68-77`, `:245`).
- Units write the mask on their own pixels (`renderer.rs:3328`); the composite multiplies the haze by `1 - mask` (`assets/shaders/composite.wgsl:182-183`).
- The disc's contrast is the haze's own visibility. `haze_gpu.rs:1368` asserts dE at least 7 at the top edge and 4 in the top third (measured 11.4 / 7.4).
- Tier (a) for day is 12.16, so the ground at the unit can take almost no haze. A unit clear on fully hazed ground is 5.70 for day (`terrain_readability.rs:1300-1305`, reported, not held). The earlier `clear_strength` 0.6 try failed (`docs/rules/haze_look.md:226`).
- **No config value removes most of the disc within the limits.**
  - `near.max` low enough to hide it (about 0.1) takes the visible haze away.
  - A smaller ellipse fails tier (b) (`haze_look.md:184`).
  - A narrower fade read worse (`haze_look.md:186-190`).
- **The best single value is the day haze colour.** At the scene's own brightness (about (0.12,0.14,0.18)) my ungraded calculation gives dL 5.0 → 1.0 and dE 12.6 → 7.5 at haze 0.12. The lightness step goes; a saturation step stays.

## Decision
1. Darken the day haze colour (step 1, data only).
2. Replace the world island by a **screen-space rim**: the unit's own mask pixels, widened by a few pixels and faded. The contact shadow also writes the mask in its own shape.

Why: the tiers need clear ground only directly behind the silhouette. A rim follows the silhouette, covers roughly a quarter of the island's area for a rifleman, and merges within squads. The mask comes from depth-tested pixels, so a hidden unit clears nothing (closes A7). It works on the resolved mask, so it is the same at 1 and 4 samples.

Rejected:
- **Unit pixels only:** tier (b) becomes the far figure, day 5.70.
- **Weaker haze near the ground, or lower strength by day:** the game camera only sees the near layer (the far layer starts at 2.15), so this removes the haze the owner asked to see.
- **Wider merged islands:** a larger patch.
- **Compensation in unit shading:** unit colour would change with screen position, and bodies near the haze colour cannot be moved away. Kept as the probe in step 2 only.

## Steps (about 17 h)
1. **1 h.** `light_look.ron` day `haze.colour`: the darkest value that keeps `the_haze_is_visible_at_the_top_of_the_game_camera_and_not_at_the_bottom` at 7 / 4. Repin `FAR_GROUND_BODY_DE` and the sf_data colour pin. Take the picture pair. Overcast the same way if its picture shows a disc.
2. **1 h.** Extend `probe_the_tiers` (ignored test): print the far column with the unit at 0 and the ground at full haze for the new colours. If every light reaches 10.5, stop: set `clear_strength` to 0, delete the island draw, skip steps 3 to 5. I expect it not to (dusk is already 10.24).
3. **2 h.** Data. `units: (share, rim_flat_px, rim_outer_px)` at 1080 reference height, scaled by screen height. Start at 6 and 20, range-checked. Add `haze_mask::rim_value(d_px)` as the CPU copy; remove `island_value`.
4. **6 h.** GPU.
   - Remove the island pipeline and `haze_island.wgsl`.
   - New `haze_rim.wgsl`: 2x2 max downsample of the resolved mask to half size, then two separable weighted-max passes (exactly 1.0 within flat, smoothstep to 0 at outer). The composite reads `max(mask, rim)`.
   - `shadow.wgsl` gets a second output, its normalised shape, blended `Max`.
   - Rebuild on `resize` and `set_msaa`. Nothing runs while the haze is off.
5. **3 h.** Tests and mutations below.
6. **1 h.** F1 toggle: the island outline becomes the rim's outer bound, or is removed; update `debug_gizmos.md`.
7. **3 h.** Docs (`haze_look.md`, `dust.md:84`, rule index), pictures, bench.

## Readability sum
`the_readability_tiers_hold_behind_the_silhouette` and `every_shipped_light_keeps_the_three_limits_inside_the_island_at_haze_0` (and its 21:9 twin) compute it.
- **Tier (a):** unchanged, 14.36 / 12.16 / 12.49 / 14.32. Unit and ground within `rim_flat_px` both stay at haze 0.
- **Tier (b):** today 9 of 162 bodies have ring ground behind them (17.09 / 15.60 / 15.52 / 18.08). With a flat rim of at least 1 px none has, so the column is empty. Assert that in place of `behind_silhouette`: flat at least 4 px at 720 height.
- **Far column:** moves only through step 1's colour.
- **Halo test:** unchanged.

## Tests (CPU first)
- `haze_mask::tests::the_rim_is_full_within_its_flat_pixels_and_nothing_past_the_outer`
- `haze_mask::tests::the_rim_scales_with_the_screen_height`
- sf_data: `the_shipped_look_is_pinned`, `a_broken_look_is_refused_with_the_name_of_the_number` (outer at most flat)
- GPU, at 1 and 4 samples:
  - `ground_within_the_flat_rim_of_a_unit_is_the_haze_off_picture_bit_for_bit`
  - `ground_past_the_outer_rim_is_the_hazed_picture_without_the_unit`
  - `a_unit_behind_a_ridge_clears_nothing`
  - `two_units_closer_than_the_rim_share_one_clear_patch`
  - `the_contact_shadow_is_as_clear_as_it_is_dark`
  - `the_rim_costs_three_passes_while_the_haze_is_on_and_none_while_off`
- Keep, with the new meaning: `the_island_holds_under_the_occlusion`, `..._after_set_msaa_and_resize_on_a_live_renderer`, the dust three, `a_structure_is_hazed_through_the_instancer_and_a_unit_is_not`.
- `a_tree_over_an_island_is_hazed` becomes: tree pixels farther than the outer rim from a visible unit pixel are hazed.

## Mutations
- Flat rim 0.
- Outer equal to flat.
- Downsample by average instead of max (the bit-for-bit test must fail).
- Rim not scaled by height.
- Shadow writes 0.
- Composite ignores the rim.
- Rim texture not rebuilt on resize.
- Rim read from the unresolved mask.

## May and may not move
- **May:** the day (and overcast) haze colour, the `units` block, island code and tests, the gizmo, the far-ground pins, the haze golden.
- **May not:** the limits 12 / 10.5 / 128 px, `near` and `far`, `share: 0`, haze-off bit for bit, structures and trees hazed, smoke and dust rules, `sf_sim`, the cost ceiling (on minus off at most 0.34 ms mean on the reference GPU, `haze_look.md:246-258`).

## Other effects
- **Tufts:** no mask write and no depth write, so a tuft inside the rim is clear like its ground.
- **Trees and structures:** they write 0 themselves, but the rim widens from visible unit pixels, so a fringe of up to the outer rim on a tree or wall next to a unit turns clear. Accepted; needs a picture.
- **Smoke:** unchanged, hazed at its own distance after the composite.
- **Dust:** clear inside the rim as inside the island today.
- **Contact shadow:** clear in its own shape, so it is never paler than its unit. The sun's cast shadow past the rim is hazed like the ground.
- **Dusk and overcast:** same mechanism; the dusk colour stays.

## Commands
```
python -I scripts/cargo_slot.py a test -j 2 -p sf_data haze_look
python -I scripts/cargo_slot.py a test -j 2 -p sf_render --lib haze_mask
python -I scripts/cargo_slot.py a test -j 2 -p sf_render --test terrain_readability the_readability_tiers
python -I scripts/cargo_slot.py a test -j 2 -p sf_render --test gpu haze_gpu
python -I scripts/cargo_slot.py a clippy -j 2 -p sf_render --all-targets -- -D warnings
```

## Pictures (`docs/screenshots/wp11.11k3/`)
- Before and after at the scene of `hud_factory_selected` (rifleman, squad, harvester at the top right).
- `--sandbox --fight --focus 560,500 --shots-zooms 0.35` in day, overcast and dusk, haze on and off.
- A squad, a unit before a structure and under a tree, a unit with a long shadow.
- A crop at 4x of rim 4/12, 6/20 and 8/28 to choose from.

## Risks
- The rim still reads as a dark outline at 6/20; step 1 lowers its contrast, and the crops decide.
- Step 1 may land under the 7 / 4 visibility assert; then take the nearest colour that holds.
- Half-size max makes the rim up to 1 px wider than stated.
- The shadow's second output needs a per-target blend on that pipeline.

## Not verified
- Nothing was compiled or run. The graded dE of step 1 and its far-ground figures are estimates: my calculation is in screen sRGB without the grade.
- The rim's GPU cost.
- Whether the contact shadow's shape is soft enough to serve as a mask.
- The overcast and dusk discs: no picture of them was seen.
- That `11.11k3` is unused was checked only by search in `PLAN.md` and `docs`.
- The task states 10.5 on far ground as a limit; the code holds it only behind a silhouette (`terrain_readability.rs:1296-1299`).
