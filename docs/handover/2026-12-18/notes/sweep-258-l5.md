# Pre-review sweep #258 (11.12l-5 power plant, radar, ore silo; head ac650390, base 778af537 = l4) — Fable low, 18-12-2026, read-only

Method: git diff/show on the remote branches, gh pr view/checks. Nothing built or run, no contact sheet viewed.
"By reading" = arithmetic on the code and RON, not a run.

## CI
- #258 (run 50229352695) at the time of writing: lint, both headless jobs, checksums, headless-rest, save-economy,
  save-game pass; `test (workspace)` and `test (game)` still pending. Nothing failed so far.
- #257 (run 50217388806): all nine checks pass (workspace 28m29s, game 17m17s). No failing test.

## Sweep #255 items
1. l3 hall assert: FIXED and it can fail. `structures_l3.rs` ~581-592 adds `rf > 0 && rh * 2 < rf` over
   `area_above(.., eave)` in the hall boxes, finished against heavy at level 0. With no break and no holes rh == rf,
   so it fails. Note: most of the drop comes from the recipe's own wear-2 holes (hall 0: u 120..880 over z
   -4600..3600), not from the harness break; the assert says "vault mostly gone", not "the harness broke it".
2. Refinery literals: FIXED (`refinery.detail`, pinned in `the_detail_blocks_hold_the_old_literals`); factory and
   barracks too. None of the three `detail` blocks nor `yard.sheet` has a range check in `Config::parse` (only
   `construction_center.detail` has); they are pinned as literals only.
3. Factory level drop: documented, test renamed. The drop is REAL, by reading, and the stated cause is right but
   incomplete:
   - kept cell = volume 0 (hall 0), i == 0 (`states::break_cells`);
   - hall 0 `holes_2` (z -4600..3600, u 120..880): at level 1 the vault has 2 courses x 5 arc segments, every one
     overlaps the hole, so no sheet is left in hall 0 at all; level 1 has no ribs (`vault_roof`: ribs only at lod 0);
   - at level 0 what stands over the eave in the kept cell is the bare ribs plus the two eave strips u 0..100 and
     900..1000: the pinned 5840 is exactly a rib's top at the crown (4200 + 1700 - 60 - 60 + 60).
   So at the level switch the ribs and two eave strips vanish, not a roof. The doc/test text says "measured"; the
   test measures the outcome only (`over[0] > 0 && over[1] == 0`), and it has no control: a finished level-1 area
   > 0 is not asserted, so the filter ("wholly inside the box") is not shown to see level-1 sheets at all (each
   level-1 course reaches into the 250 mm overhang outside `hall_z_mm`; only the harness's inner cell lines split
   them). Smallest fix: add `area_above(world(&models[0], 1), ..) > 0` and say "ribs" in the doc line.
4. Upload test renamed, header updated: FIXED.
5. Tier rows cite CI seconds of run 50204241831 for center/l3/l4: FIXED. The new `structures_l5` row again says
   "39 s locally, no CI timing yet".
PR-body item (dock test name, "23 + re-pin") belongs to #255's body, not checked here.

## Byte-equal claim
Holds by the tree: `git diff --name-status` base..head has no M under `assets/set_v6`; all 18 binaries there are new.
`structures_center.rs` is not in the diff; in `structures_l3.rs` and `structures_l4.rs` no pin line changed (only
`written.len()` 24 -> 42 and the l4 slice `[18..]` -> `[18..24]`); `structures_v6.rs` only gains three records. The
RON diff has no removed line. The pins compare a fresh run with the committed files, so the claim is proven once
`test (workspace)` is green on #258.

## M3 gap (team share pin did not fail when the tank ring bands moved)
The builder's reason ("the fit takes other candidates") is wrong. `geom::team_share` is a top-down raster and skips
every triangle with zero top-down area (geom.rs:237-241). `yard::ring_band` makes upright quads only, so the bands
add 0 to the share wherever they are. The power plant's finished share is 68 under an aim of 90, so `states::fit`
already switched every candidate on: there are no others to take. The same holds for every upright team piece:
barrier stripes, the radar's bunker stripes and awning front, and the upright team pieces of l2-l4 (same function,
same test form). What does catch them: the hash pins, the triangle counts, `team_panels`' width cap. No rule test
says "the tanks carry a band". The share rule (50..150) is top-down by design (it mirrors `team-mask-top`), but the
game camera is oblique. Smallest fix: one assert per structure that team triangles exist inside the tank / barrier /
bunker-wall boxes (or pin the 3D team area), and correct the PR text.

## Tests in structures_l5.rs that hold whether or not the rule holds
- `the_scaffolding_shows_the_standing_parts`: radar `stump >= height * fold / 1000` is a lower bound in a +-700 box;
  a whole 8 m mast passes too. Docstring says "each over the harness's cut": asserted for the power plant only.
  `let _ = i;` left over.
- `the_power_plant_breaks_the_hall_and_wears_the_yard`: `tank_top >= tl + th` is a lower bound that the finished
  tank passes too. The doc says "Wear 2: ... a tank torn"; in `power_plant.rs` 283-300 every tank is `holed` at
  wear >= 2 (both get `fx_fire_tank_i`), none is torn: doc claim without code.
- `the_ore_silo_breaks_the_shed_and_tears_one_silo`: docstring "the chute's high end is down", no assert.
- `the_rubble_is_in_the_walls_materials`: compares `Built.rubble` (the recipe's declared list) with a literal; only
  the "no tile" line looks at the mesh.
- `the_anchors_are_these`: names only, sorted; positions and file order are covered by the hash pin alone (M1 shows
  that). File order matters: the game takes the first `fx_smoke*` / `fx_fire*` (see anchors).
- `a_bad_number_is_refused_with_the_field_named`: 10 cases for about 75 checks.
- Real ones: TRIS, SHARES, HEAVY, ground extent, PINS, the three area asserts (M2 proves the plant's), the dish
  asserts, the silo torn height (two-sided).

## Pinned warnings
- `lod-size` on `meridian_radar_heavily_damaged`: likely cause by reading: HEAVY pins 7260 / 7260 / 1797 inside the
  volumes; 7260 is the flag (`flag_mm` (-3000, 1300) on the bunker roof 2700 + pole 4500) on the kept cell. Level 2
  (`states::coarse`) cuts the kept cell too, so the flag goes; the mast is folded at 4000 and the dish lies in the
  yard, so the flag is the model's top at levels 0/1 and the height bound drops by metres at level 2. In the game: a
  whole flag on a broken bunker that pops away at the far level. The pin hides this small real defect. Smallest
  fix: no roof flag at wear 2 (or the flag in the yard); the warning then goes and the pin shrinks by one line.
  Not verified by a run.
- `ground` on the ore silo (two findings on four states, not on the foundation): the refinery has the same eight
  pinned (structures_l4.rs), so "as the refinery" is true; which pieces and how deep is not measured (the l5 test
  allows down to -200 mm). check.rs:851-869 can also raise `ground` as a fail; the test asserts Warn only, so depth
  is under the fail limit. Low risk; name the pieces or leave as a stated gap.
- `team-mask` on all 15 and `team-mask-top` on 11: same as l2-l4, exact list in `source_assets.rs`.

## RON fields
Every key of `power_plant`, `radar`, `ore_silo` is pinned as a literal in structures_l5.rs (script check: none
missing). No range check in `check_l5` for (power plant) arms_mm, barrier_h_mm, bend_turn, dirt_mm, dirt_seeds,
door_mm, door_skew_mm, fin_mm, insulator_mm, joints_mm, lifts_mm, oil_mm, oil_seed, pipes_mm, ruts_mm, sill_mm,
stack_mm, stack_break_mm, stack_fall, stack_loss_mm, tank_mm sizes, transformer_mm, window_mm, windows_z_mm,
wires_mm, wall_mm, overhang_mm; (radar) buttress_mm, cable_mm, fallen_turn, fold_turn, hatch_mm, hood_mm,
hut_door_mm, hut_rise_mm, hut_wall_mm, hut_tarps (a team piece, no cap check), ladder_mm, mud_mm, pedestal_mm,
pipe_mm, radiator_mm, radome_mm, slit_y_mm, slits_mm, dish.{depth,segs,arm,turn,tilt}, all of `mast`; (ore silo)
chute_mm, dust_mm, dust_tone, opening_mm, pipes_mm, roof_mm, spill_mm, top_pipe_mm, walkway_mm, silo_mm sizes,
silo_holes numbers; and `yard.sheet`. Not checked: x0 < x1 of the hall/bunker/hut/shed, stack_break < stack height,
pipes/wires/cable/top pipe/chute inside the footprint, tarps' arc ends within 0..1000.

## Literals left in the recipes
Body: "every number in structures_v6.ron"; gaps name radar.rs and "some anchor offsets in power_plant.rs". Also
left and not named: power_plant.rs:67 (`ir * 7 / 10`), 88-89 (`h / 10`, `h * 9 / 10`), 193 (+300/+400), 263 (+400),
296-298 (`th * 6 / 10`, +200), 300 (+300), 411 (+200); ore_silo.rs:113-114 (+600), 196 (+300/+400), 211 (+400),
287 (+200) (the ore silo is not named in the gaps at all); radar.rs:127-130 (+10), 151-154 (+12), 167-170 (100),
178, 195-205 (25, 60, 400, 40), 213/236 (`[12, 8, 6]` sides), 241 (`pr * 8 / 10`), 262 (100), 267 (+300/+600),
329 (+12), 399, 405-415 (radiator), 497, 559 (-30).

## Game wiring against l4
Complete: unit_defs.ron (three Meridian entries to set_v6), models.ron (15 files), sf_data units.rs (roles and
both counts), vehicles.rs (pack count, role count 23, names, `is_prop_or_structure`), anim_tests (34 -> 49),
vehicle_trial_look (prefix list and 15 names), source_assets (15 masked, 11 top; the two finished-like exemptions
explained), painted_vehicle_pictures (3 prefixes), structure_upload (7 stems), design_sheets (7 * 6), tier row,
LICENSES.md (18 rows + the screenshots row). The 28 scenario copies of unit_defs still name set_v4 for power
plant, radar and refinery: the same as after l4, not a regression.
Footprints: power_plant kind 1, 2 x 3; radar kind 5, 2 x 2; ore_silo kind 43, 2 x 2: equal to unit_defs.ron lines
83-86, 140-143, 223-226 and to the ground-extent test (8 x 12, 8 x 8, 8 x 8 m). None has an exit side.

## Anchors
The loader keeps `muzzle*` and `fx_*` nodes without geometry (glb.rs:222); `light_*` nodes are dropped, nothing
reads them. `fx_steam_*` and `fx_dust_chute` are read by nothing. `fx_smoke*` / `fx_fire*` ARE read: damage smoke
and fire (`sf_game/src/fx.rs` ~828-840) take the first anchor with the prefix `fx_smoke` / `fx_fire` of the drawn
state's model. So: damaged and heavy power plant smoke from `fx_smoke_0` (the stack's chimney anchor), heavy fire
from `fx_fire_tank_0`; damaged radar smokes from a stove pipe, heavy radar has no `fx_smoke*` (rule fallback over
the middle) and burns at the fallen dish; damaged ore silo falls back, heavy smokes at `fx_smoke_silo_1` and has no
fire anchor. The doc line ("the engine reads only muzzle and fx_ prefixes") does not say the chimney anchors double
as the damage-smoke source. No game test covers a v6 structure's damage smoke.

## Sizes
New blobs 19.31 MB in 82 new files: assets/set_v6 17.70 MB (three 2048 PNGs 2.96 + 2.91 + 2.86 = 8.74 MB; fifteen
glb 8.96 MB, largest `meridian_power_plant_heavily_damaged.glb` 1.21 MB), 60 screenshots about 1.4 MB, code about
0.2 MB. Per structure: plant 6.88, radar 5.52, silo 5.30 MB (test bound 9 MB). Seven v6 structures now hold about
41 MB of the repo; 22.4 MB of VRAM per structure image (structure_upload).

## The flaky sf_game test
`runner/quick_save_tests.rs:1275`. Cause NOT found by reading. Ruled out: a shared temp path (`dir("result_save")`
= `%TEMP%/sf_game_quick_result_save_<pid>`, the name is used once in the crate, every other temp dir of sf_game
has its own prefix); the slot target dir (`cargo-slot.sh` / `pick_tests.py` set only `CARGO_TARGET_DIR`);
`SF_ASSETS` (no test in the workspace calls `set_var`, `remove_var` or `set_current_dir`). What the test does
wrong: line ~1283 `settle(&mut r);` throws its results away, so a failed write is silent and only shows as a missing
file at `fresh.quick_load().unwrap()`. `settle` also opens the written file for write in `stamp()` straight after
the rename. A failed create/rename or a file held by a scanner under a full parallel Windows run fits; not proven
(the builder's exact message is not in the PR or the notes). CI: #257's game job passes on Linux, #258's is
pending; nothing in this PR touches the save path (only the `PAINTED_VEHICLES` list in anim_tests.rs). WP0.12's
merged programs: the path is keyed on name + pid, so a merge keeps it unique as long as no second test target uses
the prefix `sf_game_quick_`; the sf_model_gen temp dirs (sf_center_, sf_cloth_, sf_l3_{i}_, sf_refinery_, sf_l5_,
sf_probe_) are distinct too. Smallest hardening: assert `settle(&mut r)` returned one `Ok`.

## Not verified
The contact sheets; the workspace and game jobs of #258; the lod-size cause and the factory arithmetic by a run;
the exact panic of the flaky test; `ground` depth and pieces; image use and texel density.
