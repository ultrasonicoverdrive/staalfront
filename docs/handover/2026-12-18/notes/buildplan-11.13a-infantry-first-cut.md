# Build plan: infantry, first cut (WP11.13a)

Read-only, written on 22/23-12-2026 and corrected after review against `origin/main` at b82cecaf; line numbers are of that time and may be a few lines off. Nothing was compiled or run; all numbers below are read from files or are proposals.

## 1. Programme plan against `origin/main`

| Plan item | State today |
|---|---|
| "Rifleman v6 after b and c" (about 30 h before anything shows) | Out of date. The game still draws rigid set v3 figures (`assets/config/unit_defs.ron:260-261`): 1176/238/60 triangles, vertex colour, no texture, no skin, no `muzzle`. |
| `v6/infantry.rs` empty stub | Still true (`tools/sf_model_gen/src/v6/infantry.rs:5`). |
| "Lofted body + new painter roles" | Mostly exists already: `tube`, `skin`, `lump` (`v6/props/geo.rs:145,180,307`) and the props painter with worn `TeamPaint` (`v6/props/paint.rs:239,904`), which has a hessian "sandbag" surface usable as cloth. |
| "Team only armband + patch, 1-4 % of texels" | Contradicted by the checker: mask 3-18 % of texels and 5-40 % seen from above (`tools/sf_asset_check/src/check.rs:38,51`). |
| "LOD2 keeps the rifle" | Still needed. Set v3 LOD2 has a 12-triangle stick; the trial model has none (`assets/config/models.ron:604-609`). |
| Skinned generator | The generator writes no skins (no `JOINTS_0` anywhere in `tools/sf_model_gen/src`). Skinning is its own package. |
| "11.13a = clip tool first" | Should move. It shows nothing in the game. |
| Flash position | Not in the plan. Without an anchor the flash uses the fallback (`assets/config/effects.ron:50`, `crates/sf_game/src/fx.rs:705-713`): 0.22 x 1.6 m = 0.35 m high, 0.8 m out. |
| Model cache (#303, merged) | Touches the runner only. This package does not touch the runner. |

## 2. WP11.13a: painted static rifleman v6, both factions, with `muzzle`

**Goal.** Replace the stick men with a stocky, painted soldier in a ready stance, generated in Rust and wired into the game. No skeleton and no clips yet. About 16 h.

**Facts**
- A man is about 35 px at start zoom (4.3 m is 83 px, `models.ron:607`), so 1 px is about 5 cm.
- Levels switch at 60 and 30 px of bounding diameter (`models.ron:292`). A 2.2 m figure is about 43 px, so **the default zoom shows LOD1**. LOD1 is the level to design.
- Budget is 1500/250/60 triangles (`tools/sf_asset_check/src/class.rs:128`), with at most two textures of 1024 (`class.rs:151`).
- Model API: `Model::new`, `Node::part`, `Node::empty` (`tools/sf_model_gen/src/kit.rs:733,743`). Muzzle precedent: `models.rs:416`.
- Anchors are read per level (`crates/sf_render/src/model.rs:372`); the prefix is `muzzle` (`fx.rs:105`).
- Readability reads every `Glb(` of `unit_defs.ron` on its own (`crates/sf_render/tests/terrain_readability.rs:82`). Limits: 12 (`:39`) and 10.5 in the ring (`:1354`).
- HUD pictures are pinned by an input hash (`assets/ui/pictures/pictures.ron:41-42`), with the top 58 % shown for infantry (`recipe.ron:40`).

**Shapes** (metres, heroic proportions, about 6.5 heads). No limb and no helmet is thinner than 0.10 m, which is 2 px. The rifle, belt, straps, brim, neck skirt and the depth of the pouches are thinner on purpose: they are read as a line or by their colour.

| Part | Size |
|---|---|
| Height | 1.76 in stance, knees slightly bent; feet 0.32 apart, left foot 0.20 forward |
| Head | 0.22 wide, 0.25 high; neck 0.12 |
| Helmet, Meridian | Dome 0.32 wide, 0.36 long, 0.17 high, brim 0.025 |
| Helmet, Veyran | Deeper, 0.30 x 0.38, flat top, neck skirt 0.06. The top-down outline must differ. |
| Shoulders | 0.54 across |
| Torso | Chest 0.42 x 0.27, waist 0.36 x 0.23, hips 0.40 |
| Arms | Upper arm diameter 0.13, forearm 0.11, fist 0.10 |
| Legs | Thigh 0.19, calf 0.15 |
| Boots | 0.31 long, 0.13 wide, 0.16 high, darker than the trousers |
| Webbing | Belt 0.07; two pouches 0.11 x 0.13 x 0.07; Y-straps 0.05, 0.012 proud; pack 0.30 x 0.34 x 0.17; roll 0.12 across on top |
| Rifle | 1.10 long; stock 0.06 x 0.12; barrel 0.045 (over-thick on purpose); held across the chest, pointing +X and 8 degrees down |
| `muzzle` | About (0.72, 1.22, 0.05), at the barrel tip |

- **LOD1 (240 triangles or fewer):** 6-sided limbs, 8-sided helmet; pack, pouches, boots and rifle stay as boxes.
- **LOD2 (60 or fewer):** torso with pack, head with helmet, two legs, and a rifle box 0.07 thick.

**Painting.** Reuse the props painter with a new `assets/design/infantry_paint_v6.ron`:
- Cloth uses the `sandbag` surface (weave and folds); leather and boots `plain`, dark; helmet and barrel `metal`; stock `wood`; skin `plain`.
- Image side 256.
- Meridian is olive-sand cloth with sand webbing. Veyran is slate cloth with char webbing.
- Team, with `team_paint` on (muted, worn): a helmet band 0.05 high, both shoulder patches 0.10 x 0.10, and the pack flap. Aim for 7-12 % seen from above.
- Keep the mean body lightness away from grass and cracked earth. Set v3 Meridian had only 12.61 there (`terrain_readability.rs:2579`).

**Steps**

| # | Step | Hours |
|---|---|---|
| 1 | `assets/design/infantry_v6.ron` (joint points of the one stance in mm, radii, kit boxes, per-level detail, palette) plus `v6/infantry/config.rs` with range checks. Use named joints (`hip_l`, `knee_l`, ...) so the skinning package can reuse them. | 2 |
| 2 | Body recipe: tubes between joints, a torso `skin` over 4 rings, helmet, boots, kit, rifle; three levels; `muzzle` in every level. **Look 1,** before painting. The `concept_views` GPU test draws level 0 only, so it serves for the shape close up (first command below). Judge LOD1, the level the player sees, in the game at zoom 0.30 with `--match --shots` (last command below), after a trial wiring of `unit_defs.ron`. | 5 |
| 3 | Paint file, team panels, `files()` and the set v6 pack rows in `models.ron`. **Look 2:** a sheet of both factions. | 3 |
| 4 | Wire `unit_defs.ron:260-261`. Update `crates/sf_data/tests/units.rs:724,728,835`, `crates/sf_game/src/roster.rs:1790-1793` (the test copies the Veyran file by its set v3 path), `tools/sf_asset_check/tests/source_assets.rs`, `tools/sf_model_gen/tests/fast/main.rs` (the new module), `scripts/test-tiers.tsv`, `assets/LICENSES.md` and the cracked-earth test. Pin the two new files by length and hash in a table of their own in `tests/fast/infantry.rs`. Regenerate the two HUD pictures. | 2 |
| 5 | Readability: run the test, tune the cloth colours in RON only. | 1.5 |
| 6 | Pictures and **Look 3** in the game; `docs/rules/infantry_v6.md`; correct `effects.ron:45-46` and `likeness.md:17`. | 2.5 |

**Tests** (CPU, in `tools/sf_model_gen/tests/fast/infantry.rs`)
- `the_rifleman_has_these_measures`
- `no_limb_is_thinner_than_two_pixels_at_play_distance`
- `every_level_is_inside_the_infantry_budget`
- `the_muzzle_is_at_the_barrel_tip_at_every_level`
- `the_rifle_is_kept_at_level_two`
- `the_team_mask_shows_from_above`
- `the_two_helmets_differ_from_above`
- `the_figure_stands_on_the_ground_inside_its_cell`
- `a_bad_infantry_file_is_refused_with_the_field_named`
- `the_engine_loads_both_and_the_checker_passes_them`
- `both_files_are_pinned_and_what_a_fresh_run_writes`
- In `sf_game` (pattern of `fx.rs:1819`): `a_rifleman_flash_starts_at_the_barrel`.

**What may move**
- The rifleman rows of `units.rs`.
- The 12.3 floor of `the_rifleman_has_room_on_cracked_earth`, re-measured and not lowered below 12.
- Six rifleman pictures and their hashes.
- Game goldens that contain riflemen.

**What may not move**
- `size: 0.4`, the footprint, the simulation, the 12 and 10.5 limits, the other 10 infantry roles, the set v3 files, the generator pins of set v5 (`tools/sf_model_gen/tests/pins/generator.rs`; it covers set v5 only).

**Mutations.** Each must turn the named test red; the pin test goes red with every one of them.
- `muzzle` at the origin: `the_muzzle_is_at_the_barrel_tip_at_every_level`.
- No rifle at LOD2: `the_rifle_is_kept_at_level_two`.
- Team material painted as cloth: `the_team_mask_shows_from_above`.
- Forearm radius 0.03: `no_limb_is_thinner_than_two_pixels_at_play_distance`.
- Both factions given the same helmet: `the_two_helmets_differ_from_above`.

**Commands** (`<dir>` is a folder outside the repo)
```
SF_SAVE_SHOTS=<dir> SF_GLB=set_v6/meridian_rifleman.glb,set_v6/veyran_rifleman.glb \
  python -I scripts/cargo_slot.py b test -p sf_render --test gpu -- concept_views:: --ignored
python -I scripts/cargo_slot.py b test -p sf_model_gen --test fast infantry
python -I scripts/cargo_slot.py b run -p sf_model_gen -- --set v6 --only infantry
python -I scripts/cargo_slot.py b test -p sf_asset_check --test source_assets
python -I scripts/cargo_slot.py b test -p sf_render --test terrain_readability
python -I scripts/cargo_slot.py b test -p sf_data --test units
python -I scripts/cargo_slot.py b run -p sf_icon_gen -- --pictures
python -I scripts/cargo_slot.py b test -p sf_icon_gen --test shipped_pictures
python -I scripts/cargo_slot.py b run --release -p sf_game -- --match assets/matches/m1.ron --shots <dir> --shots-tick 1 --shots-zooms 0.3,0.05 --focus <x,z> [--light dusk]
```

**Pictures.** Before and after, same focus, in `docs/screenshots/wp11.13a/`:
- zoom 0.30 and 0.05, day and dusk, both factions in frame (8 halves);
- one firing shot that shows the flash at the barrel;
- the HUD picture sheet (`sf_icon_gen --sheet`).

At each Look the builder writes down what reads at 35 px: helmet, shoulders, pack, rifle, boots. If the helmet or rifle does not read at zoom 0.30, widen it in RON before going on.

**Risks**
- LOD1 at 250 triangles may be too coarse for the level the player sees. If so, ask for `class.rs:128` to go to 1500/500/60 (it also pins `class.rs:372` and `docs/art-style.md:227`). That is an owner decision; do not take it silently.
- Hessian weave may shimmer at 256; lower the weave depth.
- Tubes meeting at joints may look like sausages; overlap them by 0.02 and add shoulder and knee lumps.
- A rigid stance slides when walking, as it does today.

**Not verified**
- That the loader turns an empty child node into an anchor at every level for a textured file.
- The exact bounding-diameter formula behind the LOD1 conclusion.
- Whether `PaintCfg` parses a file that leaves out the leaf cards.
- The px-per-metre figure at window sizes other than the one behind `models.ron:607`.
- No infantry concept sheet exists in the repo to hold a look gate against.

**Branch `wp/11.7f-1-rifleman-role`.** Leave it untouched. Its three ideas come back in the "roles in game" package: the general stride mapping, the role wiring in `anim_book.rs` and `roster.rs`, and the rifle in LOD2 (already done here by geometry). It may be touched once 11.13a is in `main`; close it only after that package.

## 3. Order after it

The letters below replace those of `infantry-11.13-plan.md`: its a (clip tool) is now part of c, its b and c (body, soldier kit) are a here, and its g (gear, all roles) is b here.

Since 23-12-2026 11.13c is built before 11.13b; both have a plan of their own beside this file, which counts over the rows below.

| Package | Hours | Adds in the picture |
|---|---|---|
| 11.13b kit and all 11 roles, static (launcher, satchel, medic bag, scope; glyph pictures) | 10 | Every soldier matches; roles tell apart |
| 11.13c skeleton and skin export, reusing the joint names, plus the clip tool (idle, walk, fire, die on the new rig) | 14 | Men walk and fire instead of sliding |
| 11.13d cross-fade, dual-quaternion rows, transition table | 12 | No pops between clips |
| 11.13e clip library (crouch, prone, reload, throw), upper-body mixes baked offline | 12 | Varied motion |
| 11.13f roles in game: stride mapping, muzzle on the weapon bone | 10 | The roles move and fire with the new clips |
| `Posture` in the simulation, prone as a rule: a package of its own, marked [xhigh], as `ideas-fyrox.md` says; hours after its own plan | - | Prone and cover visible and real |
| 11.13h clip marks (footsteps, shell casings) | 4 | Dust and sound on the beat |
