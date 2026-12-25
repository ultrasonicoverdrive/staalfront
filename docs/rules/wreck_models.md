# The burnt-out models of set v6 (WP11.12n-2)

Not a game rule: how the wreck of a vehicle is built and painted. Nothing here reaches `sf_sim`, and since WP11.12n-3 the game draws them for the heavy tank (`by_unit` of `wrecks.ron`, `destruction.md`). Two files:
`meridian_wreck_heavy_tank.glb` and `veyran_wreck_heavy_tank.glb`, from
`cargo run -p sf_model_gen -- --set v6 --only wrecks`.

## What is broken

`tools/sf_model_gen/src/v6/wreck.rs` takes the living tank's own hull rings, wheels, turret shell, mantlet and guns
(`v6/heavy_tank.rs`), so the shape stays that tank's. Then:

* the commander's, the loader's and both drivers' hatches are open: a real hole with a dark lining, a collar and the lid;
* the engine deck is blown out, its cover bent back over the edge, the louvres sagged into the bay;
* the left side is torn from the deck's edge down through the fender, with bent plate round the hole;
* the left track is off and lies beside the hull, the wheel under the tear with it; the right track is on but slack;
* one skirt panel a side is gone and one hangs; crates, aerials, machine gun and dish are gone, one drum is left;
* the hull leans to the side without a track, the turret a little more, and the guns hang (`hull_list`, `turret_list`,
  `gun_droop` in `assets/design/wreck_v6.ron`). These are baked into the meshes: a pose of the nodes comes on top of them.

Two mesh tools were made for this (`kit.rs`). `Mesh::turned` turns by an angle whose half has a whole fraction as its
tangent, so sine and cosine are exact fractions and every corner is rounded once: the same bytes on every machine.
`Mesh::cut` takes an upright convex prism out of a mesh.

## Nodes

`hull` > `turret` > `barrel`, at the places of the living tank, in every level. Empty: `fx_fire_engine` and `fx_smoke_0` on the
hull, `fx_fire_turret` on the turret. The checker asks a wreck for `fx_smoke_*` with something after it. No muzzle nodes.

## The paint

`src/paint/burnt.rs` replaces every colour layer for a wreck: dull rust, flakes of faded paint (the one number that differs
per side), soot round everything the fire came out of (`soot_reach`) and round the turret ring, ash on what points up, bare steel
on edges. The alpha is 255 everywhere: a wreck has no player colour, and `sf_asset_check` refuses a wreck that has one (it may name its side in its file name). All
numbers are in `assets/design/wreck_v6.ron` and checked on load.

## Budget

A wreck has the budget of a vehicle, 4000 / 1200 / 300 triangles (it was 1500 / 500 / 150): it is made from the unit's own
model. This holds for every `*_wreck_*` file, the older hulks too.

| | LOD0 | LOD1 | LOD2 |
|---|---|---|---|
| Meridian | 3930 | 1191 | 166 |
| Veyran | 3853 | 1117 | 188 |

## What is pinned

* `tests/fast/wreck.rs`: both mesh tools; the node tree; how much of the living tank's outline from above is left and how much
  lies beside it; what is open and dark, per level; where the tracks lie; the triangles; no team mask; the mean colour of what is
  seen from above at least 12 (CIE76) from the living tank without its team colour, and that much darker (it is 19 and 18); soot
  on 30 to 60 % of it, rust and light edges present; a bad file refused.
* `tests/pins/wreck.rs`: the bytes, two equal runs, the checker without a finding, what the engine loads.
* `crates/sf_render/tests/gpu/wreck_model_pictures.rs`: each wreck draws at three zooms, and otherwise than its living tank; its
  ignored tests write the pictures.

## Gaps

* The turret is always on and straight: four ways of breaking by pose are a later package.
* Where a hole, a bent plate or a track link sits is in Rust, as in every recipe.
* The whole-texture colour distance from the living tank is 9.8 (CIE76, Meridian), under the 12 of what is seen from above; the pinned measure is the top view.
* Both sides share one recipe of damage, so the two wrecks are broken in the same places.
* The far level has no cuts: its holes are dark faces on the plate.
