# Build plan: infantry kit and roles (WP11.13b)

Read-only, written 23-12-2026. Nothing was compiled or run. Line numbers are of `origin/wp/11.13a-rifleman-v6` at fc56a586 (for `unit_defs.ron` the same as `origin/main`). All sizes and triangle counts below are proposals or hand counts from `assets/design/infantry_v6.ron`.

## Read first: built after 11.13c, on the skinned body

The order changed on 23-12-2026: 11.13c (jog, fire, fall) goes first. Everything below was written for static figures. What changes:

- **Section 4 "Poses, no skeleton" is replaced.** Each role is born skinned on the shared body, bones and clips of 11.13c. An arm pose becomes a hold pose per weapon in `assets/design/infantry_clips_v6.ron`; the table of arm poses stays as the list of hold poses. `arms_free` is not needed: the `chain` weights of 11.13c bend the rifleman's own arms into every hold pose.
- **Extra work, about 2 h:** a hold pose per weapon, a stride entry per file in the look data, `bone`/`chain` rows for each new part, and for the demolition team two skeletons in one skin (34 joints, inside the limit of 64).
- **Section 11 "Static poses slide when walking" no longer applies.** In its place: check that the tube, the drum and the case do not cut through the body in the jog and the fall.
- **From the look check of #308, taken along here:** variation between men (three tone steps on cloth and pack, chosen per unit by id; render side only, but it needs one new value per instance in the renderer, not only the painter), folds in the cloth painted into the image, and eyes, brow and shadow under the helmet in the face. Folds and faces in the painter, the tone as above; no extra triangles.
- **From #308 after its fix rounds:** the image side of the rifleman is 256, so section 2 weighs 256 against 512 for the pair, not 512 against 1024. Read the pins and triangle counts from `main`, not from this plan.
- **Level 1 budget is 320, not 250** (pair 640), since the last round of #308: shoulders, hands, heels and bed roll are closed there. The table of section 2 counts from 250 and from open ends: add 14 (Meridian) or 12 (Veyran) for the closed ends, and about 56 are free for the kit. Close every new part at the ends the camera sees; a test in `tests/fast/infantry.rs` counts open ends.
- New total: about 24 h. Split as section 10 says.

## 0. What this plan leans on from 11.13a (not merged yet)

- The loft recipe and data layout as they stand: `tools/sf_model_gen/src/v6/infantry/mod.rs:45` (`loft`), `:134` (`model`), `:249` (`files`); `config.rs:16` (`NODES`), `:19` (`Figure`), `:45` (`Part`), `:119` (`parse`).
- Rifleman triangles 1280/250/60 (Meridian) and 1282/250/60 (Veyran), from the message of commit 7983ffd3. My hand count of levels 1 and 2 from the RON gives the same 250 and 60.
- The pins `tests/fast/infantry.rs:19-22` and the one shared generator run `:25` (`MADE`).
- Still open on that branch: `assets/ui/pictures/pictures.ron:41-42` still names the set v3 rifleman (HUD pictures not regenerated), no pictures in `docs/screenshots/wp11.13a`, no PR. Start 11.13b only after 11.13a is in `main`, and re-read these lines then.

**The main fact for this package: levels 1 and 2 are full.** A role's kit at level 1 can only be paid with what that role takes off. Level 1 costs of the base parts (hand count): rifle 16, pack 10, flap 10, bed roll 6 (Meridian), neck skirt 6 (Veyran, a faction tell: keep), helmet 40, arm 32 each. Level 2: rifle 6, pack 10, helmet 10. Level 0 has 220 / 218 free.

Cost of a loft with n corners, k rings and c closed ends: `2n(k-1) + c(n-2)`.

## 1. The 11 infantry roles today

`assets/config/unit_defs.ron`. Every role has its own set v3 file, so no two roles share a file. But all set v3 files share one body: the leg nodes have the same triangle counts in every file I read, and only torso, head and arm props differ. That is why they look alike from above. No set v3 file and not the set v5 gun team has a node named `muzzle`.

| Role (kind, line) | Factions | Model today | Weapon | Tell from above at 35 px (level 1) | Change |
|---|---|---|---|---|---|
| rifleman (12, :259-262) | both | set v6 (11.13a) | rifle | Reference: helmet, pack with team flap, rifle across | No. Files and pins stay byte-equal |
| rocket_trooper (13, :273-276) | both | set v3 | rocket (guided) | Thick tube on the right shoulder, sticking out in front and behind the body; spare rounds up from the pack | New |
| engineer (14, :287-290) | both | set v3 | none | No gun; cable drum lying across the pack; box in the hand | New |
| scout (15, :302-305) | both | set v3 | pistol | No helmet and no pack: soft hat, slim outline, one arm out with a pistol | New |
| sniper (16, :315) | Meridian | set v3 | long_rifle | Hood and back cape instead of helmet and pack; rifle a third longer, with a scope | New |
| medic (17, :325) | Veyran | set v3 | none | Pale pack and pale hip bag (the lightest things on any soldier); two-bar emblem; no gun | New |
| demolition_team (18, :336) | Veyran | set v3, two figures | satchel_charge | The only pair; big satchel held in front, pole charge over a shoulder | New, two figures in one file |
| combat_engineer (26, :434) | Veyran | set v3 | carbine | Drum on the pack like the engineer, plus a short gun and an upright spade | New |
| heavy_gun_team (27, :445) | Veyran | set v5 | anti_tank_gun | The gun | **Stays as it is** |
| civilian (30, :472) | Neutral | set v3 | none | Long dark coat (wider at the knee), small cap, suitcase; no team colour | New |
| technician (31, :480) | Neutral | set v3 | none | Pale hard hat (a bright dot), plain overall, box; no team colour | New |

New files: 12 (rocket_trooper, engineer and scout for both factions; meridian_sniper; veyran_medic, veyran_demolition_team, veyran_combat_engineer; neutral_civilian, neutral_technician).

Rule for the tells: by outline and light or dark value, never by a hue that could be taken for a team colour.

## 2. Kit per role

Metres. Triangles as level 0 / 1 / 2. Thin things are over-thick on purpose (1 px is about 0.05 m). "Room" is what is left under 1500/250/60 (pair: 3000/500/120, `tools/sf_asset_check/src/class.rs:125-128`).

| Role | Takes off | Puts on | Faction difference | Triangles, room |
|---|---|---|---|---|
| rocket_trooper | rifle, magazine, flap | Tube 1.30 long, 0.16 across, rear flare 0.22 (60/18/6); sight box 0.10 x 0.06 x 0.08 and grip (24/0/0); two spare rounds 0.45 x 0.10 standing on the pack (56/7/0) | Meridian: sand tube, cone shield 0.22 at the front. Veyran: dark tube, wider rear flare 0.24 | M 1360/249/60, room 140/1/0; V 1362/249/60 |
| engineer | rifle, magazine, flap, bed roll or canister | Cable drum 0.30 across, 0.34 wide, across the pack top (116/16/0); toolbox 0.40 x 0.16 x 0.20 in the right hand (20/12/6, Veyran level 1: one end closed, 10); spade 0.60 on the pack side (22/0/0) | Palette and helmet only | M 1342/246/60; V 1344/250/60, room 0 at level 1 |
| scout | rifle, magazine, pack, flap, roll or canister, helmet (and skirt) | Hat (M 92/28/10, V 78/28/10); pistol 0.24 long, 0.05 thick (20/10/6); binoculars on the chest (40/0/0); hip satchel 0.22 x 0.18 x 0.09 with a team lid (24/10/10) | Meridian: bush hat, brim 0.44, crown 0.22. Veyran: field cap 0.22 x 0.30 with a peak. The hats replace the helmets as faction tell | M 1192/216/60, room 308/34/0; V 1178/216/60 |
| sniper | helmet, pack, flap, bed roll | Hood 0.34 (82/28/10); back cape 0.60 wide to mid thigh, starting behind the shoulder patches (68/20/10 as the far blob); rifle 1.28 long by moved joints (same cost); scope 0.30 x 0.07 with mounts (68/6/0); folded bipod (20/0/0) | Meridian only | 1302/238/60, room 198/12/0 |
| medic | rifle, magazine, flap, canister | Pack repainted pale (0); hip bag 0.30 x 0.22 x 0.12 with a chest strap (44/12/6); emblem on the pack lid and the bag flap (40/14/0); rolled stretcher 0.60 x 0.11 on the pack (28/0/0) | Veyran only | 1298/250/60, room 202/0/0 |
| demolition_team | each man: rifle, magazine, flap, canister | Man 1: satchel 0.34 x 0.30 x 0.16 held at the belly, strap and fuse coil (56/12/6). Man 2: satchel at the hip (20/12/6), pole charge 1.50 x 0.05 with a block 0.20 x 0.14 x 0.14 (22/10/0), wire reel 0.24 on the pack (60/0/0). Men 0.90 apart across, 0.30 staggered along, origin under the middle | Veyran only | 2530/482/120, room 470/18/0 |
| combat_engineer | flap, canister | Carbine 0.68 long by moved joints (36/16/6); cable drum as the engineer, 4 corners and one closed end at level 1 (116/10/0); spade upright above the left shoulder, blade 0.20 x 0.16, pale, level 0 only (22/0/0) | Veyran only | 1372/250/60, room 128/0/0 |
| civilian | helmet, pack, flap, roll, rifle, magazine, pouches, straps, canteen, chin strap | Flat cap 0.24 (68/16/10); coat skirt to the knee, 0.48 across at the hem (48/12/8); suitcase 0.45 x 0.14 x 0.30 (20/12/6); scarf (16/0/0) | Neutral | 1016/208/58, room 484/42/2 |
| technician | as the civilian | Hard hat 0.30, pale (82/28/10); toolbox as the engineer (20/12/6); bib (10/0/0); belt ring repainted leather (0) | Neutral | 976/208/50, room 524/42/10 |

Notes:
- Level 1 is tight everywhere except the scout and the neutrals. Tune corners in RON; do not ask for a larger budget in this package.
- Team paint: helmet or hat band and both shoulder patches on every faction figure, plus one role carrier where the flap is gone (drum ends, tube band, bag strap, cape yoke, satchel lid). Target 7-12 % as the camera sees it, measured per figure by the existing `seen_team_share` (`tests/fast/infantry.rs:58`).
- Neutral figures: no `team` material and no mask at all; the checker fails both (`tools/sf_asset_check/src/check.rs:782-791`).
- The pair shares one image. `paint.side` is one number today (`config.rs:84`); add an optional side per figure and decide 512 or 1024 at Look 2 (1024 is allowed, `class.rs:151`).

## 3. The medic's emblem

- **Two horizontal bars, never a cross.** This is already the rule for the medic's strategic icon (`docs/rules/icons.md:32-33`), so model, HUD picture and icon say the same thing.
- Size: two bars 0.22 x 0.07, 0.06 apart, 3 mm proud, on a pale panel 0.30 x 0.28. Places: pack lid (faces up and back, toward the camera) and hip bag flap.
- Colours (proposal): field mint-grey (196, 214, 204), bars dark teal (30, 92, 88). No red, no white field with red, no crescent, crystal, six-point star or staff with snake.
- Neither colour is in the team mask.
- At 35 px the bars are about 4 x 1.5 px: the pale pack is the tell in play; the emblem reads at level 0 and in the HUD picture.

## 4. Roles as data

Extend the data, keep one recipe. All new fields have defaults, so the rifleman file parses unchanged and its two GLBs stay byte-equal (the pin proves it).

`assets/design/infantry_v6.ron` and `config.rs`:
- `Part.group` (default `"body"`): `helmet`, `pack`, `flap`, `roll`, `rifle`, `webbing`, and new ones (`launcher`, `drum`, `toolbox`, `hat_m`, ...). New parts go after the existing ones; new materials after the existing ones (indices of the old ones must not move).
- `roles: { "rocket_trooper": (arms: "shoulder", drop: ["rifle", "flap"], add: ["launcher", "rounds"], joints: { overrides }, muzzle: Some("tube_front"), swap: {}) }`. The rifleman is the role with nothing dropped or added.
- `Figure.role` (default `"rifleman"`), `Figure.side` (optional), `Figure.mate: Some((role: "...", at: (x, 0, z), own_at: (x, 0, z)))` for the pair.
- `swap` maps a material to another per role (`"team": "cloth"`, `"web": "leather"`): this is how a neutral figure loses its team paint and the medic gets a pale pack.
- `muzzle` becomes a joint name per role; a role without a weapon gets no `muzzle` node.
- `parse` refuses, with the field named: an unknown group, arm pose, joint or role; an armed role without a muzzle joint; a neutral stem whose parts still use `team`; a mate with an unknown role.

`mod.rs`:
- `model()` (`:134-158`): pick parts by `only` (faction, as now) and by the role's groups; resolve joints as base plus role overrides plus the member's offset; for a mate, run the same loop again with node names ending in `_2` (`check.rs:940-960` asks for them; `class.rs:187` names the role).
- `loft` (`:61`) takes the resolved joints instead of `c.joints`. Nothing else changes.

**Poses, no skeleton.** Legs and torso are the rifleman's for every role (the leg rings carry offsets tuned to that stance). Only the arms and what the hands hold differ:

| Arm pose | Roles | Joints that move |
|---|---|---|
| `ready` (as built) | rifleman, sniper, combat_engineer | none; sniper and carbine move `front` and `tip` only |
| `shoulder` | rocket_trooper | elbows, hands, new `tube_back`, `tube_front` |
| `carry` | engineer, medic, man 2 of the pair, civilian, technician | elbows and hands down; the case hangs from `hand_r` or `hand_l` |
| `point` | scout | right elbow and hand forward, new `pistol_tip` |
| `hold` | man 1 of the pair | both hands in front at belly height |

The rifleman's arm rings carry offsets that fit the ready pose only (`infantry_v6.ron`, parts `arm_l`, `arm_r`). So: put those two parts in a group `arms_ready`, and add one pair `arms_free` whose rings sit at a share along a bone (new optional ring fields `to: "<joint>"`, `t: <per mille>`). `arms_free` serves all four other poses and is what the skinning package needs anyway. Do not convert the rifleman's arms here.

## 5. Muzzle or launcher anchor per role

Today every role below except the rifleman uses the fallback of `assets/config/effects.ron:50` (`crates/sf_game/src/fx.rs:705-713`): 0.8 m out and 0.35 m up (demolition team 1.0 and 0.44; gun team 1.2 and 0.53).

| Role | Effects today (`effects.ron:113-123`) | New anchor, metres (x front, y up, z right) |
|---|---|---|
| rifleman | `flash_bullet` | (0.98, 1.165, 0.045), as built |
| rocket_trooper | `flash_rocket`, `smoke_muzzle` | Tube mouth, about (0.62, 1.47, 0.19) |
| scout | `flash_bullet` | Pistol tip, about (0.78, 1.33, 0.10) |
| sniper | `flash_precision` | Long barrel tip, about (1.33, 1.16, 0.04) |
| combat_engineer | `flash_bullet` | Carbine tip, about (0.72, 1.19, 0.06) |
| demolition_team | `flash_demolition` (1.0 m) | Middle of the held satchel of man 1; one node `muzzle` only, so a burst never alternates |
| engineer, medic, civilian, technician | none (no weapon) | No node |
| heavy_gun_team | `flash_cannon`, `smoke_muzzle` | Unchanged: fallback |

Back blast for the launcher is not in this package (no effect for it exists).

## 6. What moves

- `assets/design/infantry_v6.ron`: new fields, parts, materials, 12 figures. `tools/sf_model_gen/src/v6/infantry/config.rs:19-26, 45-70, 99-168` and `mod.rs:134-158, 61`.
- 12 new files in `assets/set_v6/`.
- `assets/config/unit_defs.ron`: only the model lines `:274-275, :288-289, :303-304, :315, :325, :336, :434, :472, :480`.
- `assets/config/models.ron`: 12 rows in the set v6 pack (next to `:336` and `:385`), comment `:288-289`. The set v3 pack (`:43-64`) and its files stay.
- `crates/sf_data/tests/units.rs`: `:778` and `:835-837` (the set rule), `:791-798`, `:738`, `:867-870`, `:881-882`, the counts `:933` (12 to 0) and `:942` (plus 12) with their comments, and the replace fixtures that quote a set v3 path (`:980`, `:1042`).
- `tools/sf_asset_check/tests/source_assets.rs:116-118`: 12 more stems.
- `tools/sf_model_gen/tests/fast/infantry.rs`: `STEMS :15`, a pin row per new file after `:19-22`, the count at `:304`.
- `crates/sf_game/src/fx.rs:1835-1877`: the rifleman test becomes a table of the armed roles.
- `crates/sf_render/tests/terrain_readability.rs`: the shadow pins `:1039-1066` (their own comment says the rest are set v3 men, so expect fewer cases), `FAR_GROUND_BODY_DE :1333-1340`, and `every_measured_model_is_measured_by_its_paint :419`. Re-pin each with its cause.
- HUD pictures: `assets/ui/pictures/pictures.ron:13, 17, 18, 19, 30, 43-46, 51` and their 30 PNGs (10 priced role-faction pairs; civilian and technician have no price, so no picture). The corner glyph comes from the existing icons; no icon changes.
- `assets/LICENSES.md`: 12 rows after `:656-657`, same wording. Check that the row for `ui/pictures` covers the new PNGs.
- Docs: `docs/rules/infantry_v6.md` (roles, poses, emblem, pair), `assets/config/effects.ron:46` (comment), `docs/pipeline/likeness.md`, `docs/progress.md`. `scripts/test-tiers.tsv` already has `fast::infantry`.

**May not move**
- `sf_sim`, and in `unit_defs.ron` anything but model paths: `size` (0.4; 0.5 pair; 0.6 gun team), kinds, weapons, costs, footprints. The scenario copies under `assets/scenarios/*_defs/`.
- Readability limits: 12 (`terrain_readability.rs:39, 41, 50`) and 10.5 (`:1360`). Tune palettes in RON instead.
- Budgets `class.rs:125-128`, team bands `check.rs:38, 51`.
- The rifleman's two files and pins. `heavy_gun_team` (`unit_defs.ron:445`, `models.ron:245`, `pictures.ron:24`). `assets/ui/pictures/recipe.ron` (any change makes every picture stale).
- The set v3 files on disk, the set v5 pins (`tools/sf_model_gen/tests/pins/generator.rs`).

## 7. Tests and mutations

All in `tools/sf_model_gen/tests/fast/infantry.rs`, CPU only. Generate once per program: reuse `MADE` (`:25`) and add one `LazyLock` for the parsed config and the unpainted models.

| Test | Mutation that must turn it red |
|---|---|
| `every_role_has_its_figures` (14 stems, sorted) | Remove one figure |
| `the_rifleman_files_did_not_move` (the existing pin rows) | Move a base joint by 1 mm |
| `every_level_of_every_figure_is_inside_its_budget` (pair: 3000/500/120) | Drum to 12 corners at level 1 |
| `every_armed_role_has_its_muzzle_at_its_weapon_and_no_other_role_has_one` | Rocket role's muzzle joint set to `tip` |
| `the_roles_of_a_faction_differ_from_above_at_level_one` (top-down raster in 50 mm cells; every pair of roles of one faction differs in at least 10 cells; number to be set from the first measurement) | Combat engineer given the engineer's groups |
| `nothing_a_role_is_told_by_is_under_two_pixels` (tube, drum, box, hat, satchel at least 0.10 m) | Tube radius 30 mm |
| `the_team_mask_shows_from_above` per faction figure, 70-120 per mille at levels 0 and 1 | Engineer drops the flap without a new carrier |
| `a_neutral_figure_has_no_team_paint` (share 0, alpha mask empty in the written file) | Remove the civilian's `swap` |
| `the_medic_emblem_is_two_bars_and_no_cross` (two parts, equal, parallel, wider than high, boxes apart, colour not red-led) | One bar turned a quarter; or bar colour (200, 30, 30) |
| `the_pair_has_both_figures_round_the_origin` (`_2` nodes, men at least 0.7 m apart, middle within 0.1 m) | Mate offset (0, 0, 0) |
| `a_bad_infantry_file_is_refused_with_the_field_named`, new rows | The rows are the mutations |
| `every_file_is_pinned`, `the_engine_loads_all_and_the_checker_passes_them` | Any of the above |
| `sf_game`: `an_infantry_flash_starts_at_the_weapon` (table) | Anchor node renamed in the recipe |

## 8. Commands

`<dir>` is a folder outside the repo; `<files>` the new files, comma separated.

```
python -I scripts/cargo_slot.py b test -p sf_model_gen --test fast infantry
python -I scripts/cargo_slot.py b run -p sf_model_gen -- --set v6 --only infantry
python -I scripts/cargo_slot.py b run -p sf_model_gen -- --set v6 --only infantry --check
SF_SAVE_SHOTS=<dir> SF_GLB=<files> python -I scripts/cargo_slot.py b test -p sf_render --test gpu -- concept_views:: --ignored
python -I scripts/cargo_slot.py b test -p sf_asset_check --test source_assets
python -I scripts/cargo_slot.py b test -p sf_data --test units
python -I scripts/cargo_slot.py b test -p sf_render --test terrain_readability
python -I scripts/cargo_slot.py b test -p sf_game --lib fx::
python -I scripts/cargo_slot.py b run -p sf_icon_gen -- --pictures
python -I scripts/cargo_slot.py b test -p sf_icon_gen --test shipped_pictures
python -I scripts/cargo_slot.py b run --release -p sf_game -- --match assets/matches/m1.ron --shots <dir> --shots-tick 1 --shots-zooms 0.3,0.05 --focus <x,z> [--light dusk]
```

## 9. Look moments and stop conditions

The builder goes on without asking; each look has its own stop rule.

1. **Shape, unpainted.** All figures of one faction side by side in the game at zoom 0.30 (level 1), plus `concept_views` for level 0. Name each role from the shot without labels. Any two confused: widen the tell in RON. Two rounds at most; if still confused, stop and report with the shots.
2. **Painted sheet**, all 14 files, both lights. Stop if a team share is outside 7-12 %, if a neutral shows team paint, or if the emblem reads as a cross at any size. Decide the pair's image side here.
3. **In the game**, day and dusk, zoom 0.30 and 0.05, one firing shot per armed role, and the HUD picture sheet (`sf_icon_gen --sheet`). Stop if a flash is not at the weapon, or if a readability limit only passes by a lowered pin.

Pictures before and after, same focus, in `docs/screenshots/wp11.13b/`.

## 10. Steps and hours

| # | Step | Hours |
|---|---|---|
| 1 | Data fields, role table, `parse` checks; rifleman pins unchanged | 2.5 |
| 2 | `arms_free` and the four new arm poses | 2 |
| 3 | Kit parts: rocket_trooper, engineer, scout (both factions). Look 1, first half | 3.5 |
| 4 | Sniper, medic with emblem, combat_engineer, civilian, technician | 3.5 |
| 5 | The pair (mate, `_2` nodes, image side). Look 1, second half | 1.5 |
| 6 | Palettes, team carriers, Look 2 | 1.5 |
| 7 | Wiring, tests, pins, mutations | 2.5 |
| 8 | Readability re-pins with causes | 1.5 |
| 9 | HUD pictures, Look 3, docs, licences | 2 |

About 20 h; the programme table says 10. If it must be split: b1 is steps 1-3 and their share of 7-9 (about 10 h), b2 the rest.

## 11. Risks

- Level 1 at 250 leaves most roles 0-1 triangles. A tell that does not read costs another part's corners. If two rounds of Look 1 fail, the owner question from 11.13a (level 1 to 500) comes back.
- New fields or materials may still move the rifleman's bytes (atlas packing, material count). If the pins move, find the cause before re-pinning.
- Pale medic kit and the pale hard hat lie near the team carrier colour; a light team colour may blur them. Check at Look 2.
- Static poses slide when walking, as now; the `shoulder` and `point` arms look stiffer than `ready` while moving.
- The heavy gun team stays vertex-coloured set v5 and will look older next to the painted men.
- Two men in one 512 image halve the texel density.
- `arms_free` at 4 corners with a strong bend may pinch at the elbow; add a ring at the elbow at level 1 only if the budget allows.

## 12. Not verified

- Anything by compiling or running: all triangle numbers are hand counts; all positions are proposals.
- That the rifleman's counts are still 1280 and 1282 after the two later commits (they changed colours and tests, by their messages).
- That set v3 roles share one whole body: I compared node triangle counts only, not vertices.
- Whether a guided rocket's drawn start uses the anchor or `projectile_lift_m` (`effects.ron`, placement).
- What the `27` in `terrain_readability.rs:1081` counts and whether 12 swapped files leave it unchanged.
- Whether game goldens or screenshot tests in `sf_game` contain set v3 infantry.
- Whether `assets/LICENSES.md` covers the HUD PNGs by one row.
- How the painter and `out::glb_bytes_crease` treat a model with 12 nodes, and the top-down team rule for a pair.
- The emblem against any trade mark register or legal text; the "no cross" rule is the project's own (`docs/rules/icons.md:32-33`) plus general knowledge of the protected emblems.
- No infantry concept sheet is in the repo to hold the looks against.

End of plan.
