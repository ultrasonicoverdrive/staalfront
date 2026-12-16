# Map props of art set v6 (WP11.12o)

Presentation only; nothing here reaches `sf_sim`. The 13 prop kinds of `prop_defs.ron` get realistic models in the
Company of Heroes style with a light Command & Conquer flavour, one standing model per kind, a damaged and a heavily
damaged one and a fallen one for every destructible kind: **40 files** `assets/set_v6/neutral_prop_*.glb`.

```
cargo run -p sf_model_gen -- --set v6 --only props [--check]
```

## What is built

* **Kinds (13).** sapling, pine, broadleaf (the oak of the concept), hedge, fence, sandbag_wall, stone_wall, house_small,
  house_large, rock_small, rock_large, cliff, tank_trap. The pine has its own model (v5 used the broadleaf for all trees).
* **Stages.** Standing: `neutral_prop_<id>.glb`; damaged: `_damaged`; heavily damaged: `_heavily_damaged` (the suffixes of
  `damage.ron`, found by `roster.rs` when the file exists); the destructible kinds (sapling, pine, broadleaf, hedge,
  fence, sandbag_wall, stone_wall, house_small, house_large) also have `_fallen`, named by the `fallen` look of
  `prop_looks.ron`. Damaged trees lose foliage, a heavily damaged pine is snapped, houses lose roof tiles and wall
  pieces, stone walls get holes, sandbag walls lose bags.
* **Fallen.** A fallen tree has its foot (the root plate or the stump) at the origin and lies along +x: the fall
  animation of WP11.14j tips the standing model about its foot, the book turns the fallen one by the fall direction.
  Fallen walls and hedges are rubble, houses a heap of rubble with beams.
* **Size.** The models are made in true metres (1 cell = 4000 mm) and `prop_looks.ron` says `natural_size: true` for all of
  them: `roster.rs` (`prop_fit`) then gives them no footprint to be fitted to. Without it a sapling (footprint 1x1) would be
  stretched to the width of an oak and the fallen tree shrunk to one cell. Walls, hedges, fences and sandbags span
  x = -2000..2000 so a row of them meets at the cell edge. Set v5 models keep the old fitting (the field is optional).
* **Model rules.** Front +x, up +y, origin at the footprint centre on the ground, three levels of detail (`_LOD0..2`),
  one `body` node, vertex colour baked with ambient occlusion and grime (`shade.rs`), no texture. The checker's decor
  role list got `prop` (`tools/sf_asset_check/src/class.rs`), so a prop has the decor triangle budget 1500 / 500 / 150
  and the other findings of decor.
* **Triangles.** Per kind and level in `props_v6.ron` (`budgets`), measured numbers pinned by `props_v6.rs` (`BOXES`):
  the oak is 1456 / 414 / 102, the pine 1309 / 318 / 138, the hedge 1164 / 423 / 50, the stone wall 746 / 390 / 24, the
  fence 162 / 114 / 48. The levels are the pack's (`models.ron`: `set_v6` has `lod_px: [60, 30]`).

## Numbers in data

Every number (colours, sizes, tables of clumps, tiers, stones, bags, roof tiles, openings) is in `assets/design/props_v6.ron`,
parsed and checked by `tools/sf_model_gen/src/v6/props/config.rs` (`Config::parse` refuses duplicate materials, budgets that
do not fall per level, rings under 2, tables with rows of different length). The generator reads a number by name and
records which names it read: `every_number_of_the_ron_file_is_read_by_the_generator` fails when a name is not used.
Only engine constants stay in code: the hash that jitters a lump (`geo.rs`) and the shading constants of `shade.rs`.

## Tests (what pins what)

* `tools/sf_model_gen/tests/props_v6.rs`: committed files equal a fresh run (length and FNV-1a 64 of all 40 files, `PINS`),
  box and triangles of every model at level 0 and the triangle counts of all levels (`BOXES`), budgets, material and
  table shapes as literals, refused RON edits, the checker finds nothing in any file, the pack and the looks name the
  files, damage stages take geometry away, the shape facts the game relies on (rows meet at x = +-2000, fallen is lower).
* `crates/sf_game/src/prop_looks.rs`: `the_shipped_prop_looks_are_valid_and_pinned` (model path, height, colour,
  `natural_size` of all 13 kinds and their fallen looks, as literals) and `a_broken_prop_looks_file_is_refused`.
* `crates/sf_game/src/roster.rs`: `a_natural_size_prop_model_is_not_fitted_to_the_footprint`.
* `crates/sf_game/tests/props_view.rs`: a prop takes the stage model of its hit points (all three stages have models now).
* `tools/sf_asset_check`: the `prop` role is decor.

## Not done

* No hand-made texture; the look is vertex colour with baked shade (like set v5 decor), so close up it is flatter than the
  concept paintings.
* The fallen roots of the oak and the splinters of the pine are simple, the leaves are clumps, not cards.
* No separate damaged model for rocks, the cliff and the tank trap (they cannot be destroyed).
* The concept sheet is a reference only and never enters the repo; the side-by-sides are made outside it.
