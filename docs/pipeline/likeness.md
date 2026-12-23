# The likeness harness (WP11.12g)

Set v6 is rebuilt, one category at a time (WP11.12h-o: vehicles, structures, soldiers, props), so that every unit
looks like its concept art in a Command & Conquer flavoured Company of Heroes style. This WP builds the tools those
packages use; it changes no model. The concept images are **references only** and never enter the repo.

```
cargo run -p sf_model_gen -- --set v6 --only vehicles [--check]   # vehicles | structures | infantry | props; no --only = all
SF_SAVE_SHOTS=<dir> [SF_GLB=set_v6/<stem>.glb] cargo test -p sf_render --test gpu -- concept_views:: --ignored
powershell -File <staalfront-render>/tools/side_by_side/side_by_side.ps1 -Repo . -Faction meridian -Unit heavy_tank
```

## The pieces

* **`--set v6 --only <category>`** (`tools/sf_model_gen/src/v6/`): `mod.rs` holds the `Category` enum and dispatches to one
  module per category. `vehicles` returns exactly the 16 files `--vehicles` writes (same call, so `assets/set_v6` is byte
  for byte unchanged; `--check` proves it); `props` writes the 40 map prop models of WP11.12o (`docs/rules/props_v6.md`); `infantry` writes the painted rifleman of both factions (`docs/rules/infantry_v6.md`); `structures` writes the Meridian structures (`docs/rules/structures_v6.md`).
* **The views** (`assets/design/views.ron`): the concept camera (seen from the front, 35 degrees towards the vehicle's
  left, 30 degrees up, field of view 30, distance 1.5 bounding-box diagonals, flat grey 128, 800 x 450) and the two game
  zooms 0.12 and 0.30 of the shipped game camera (`camera.ron`) at 1280 x 720. All numbers are data, pinned by
  `views_ron_holds_the_decided_numbers`.
* **The render tool** (`crates/sf_render/tests/concept_views.rs`): `write_the_views_of_one_glb` (ignored) writes
  `<stem>_concept.png`, `<stem>_zoom_012.png` and `<stem>_zoom_030.png`. The same function runs in an ordinary test on
  the heavy tank (grey corner, tank in the middle, bigger at 0.12 than at 0.30), so CI draws through it too. Models
  are drawn at level 0, on flat grey ground (no terrain), at the game camera's own pitch for that zoom.
* **Side by side** (outside the repo, `staalfront-render/tools/side_by_side/side_by_side.ps1`, PowerShell and
  System.Drawing): runs the tool above and lays concept image, concept-camera render and the two game-zoom crops in one
  PNG, same height. The concept images stay in `staalfront-render/concept/factions/<faction>/<unit>.png`.
* **Design sheets** (`assets/design/sheets/<stem>.ron`, loaded by `v6/sheet.rs`): the ratios a model must keep.
  Length : width : height of the body box (barrel subtree left out; antennas count in the height), turret position,
  barrel length, number and position of the road wheels (largest metal discs facing +Z, found geometrically in level 0,
  not read from the recipe), roof pitch. Ratios are relative within `tolerance_permille` (50, that is the 5 %),
  positions are absolute within the same permille of the length, counts exact. `tests/design_sheets.rs` builds the model
  and compares: a hull 10 % too wide, a wrong wheel count and every other field fail it with the field's name.
  Sheets exist for the two heavy tanks and (WP11.12j2) for the light tanks, the siege artillery and the harvesters of both
  factions; a model without a barrel mesh (the harvester) has no barrel length to measure.

## How a likeness package works

1. Look at the concept image; edit the sheet from it (ratios, wheel count, turret position).
2. The sheet test now fails for the old model; change the recipe until it passes.
3. Run the render tool and the side-by-side, compare the silhouette at the concept camera and at both game zooms.
4. Re-run `--set v6 --only <category>`, re-pin the files, and keep the existing pins of earlier phases unmoved.

## The vehicle kit (WP11.12h)

The two heavy tanks of `assets/set_v6` are built from the vehicle kit (`tools/sf_model_gen/src/v6/kit/`, recipe
`v6/heavy_tank.rs`), painted with the rivet, weld and track-link layers of `assets/design/model_paint_vehicle.ron`.
Details, the level table and what is pinned: `docs/rules/vehicle_kit.md`. WP11.12j2 added the light tanks, the siege
artillery and the harvesters (`v6/tracked.rs`); the other 8 vehicles are unchanged.

## Gaps (stated, not hidden)

* The two heavy-tank sheets were edited from the concept in WP11.12h (six road wheels, a taller turret, a longer barrel)
  and their height ratio raised to 49 / 48 per cent and the width to 60 in WP11.12j (taller hulls, fender lip), by eye from a three-quarter picture: the numbers are good to a few per cent, which is what the 5 % tolerance holds the
  model to; the side-by-side picture judges the rest. The measured numbers of the model are pinned in
  `the_measure_reads_these_numbers_off_the_heavy_tanks`.
* `roof_pitch_deg` is parsed but not measurable yet (a sheet that sets it fails with "not measurable"); the first
  building sheet (11.12j) adds the measure.
* Wheel counting works for models whose road wheels are metal-capped discs on a +Z face (the tank and truck recipes);
  other recipes need their own measure.
* The render tool draws no terrain and no sun other than the renderer's default shading; it is for silhouette and
  proportion, not for colour grading against the concept.
