# The burnt-out models of set v6 (WP11.12n-2)

Not a game rule: how the wreck of a vehicle is built and painted. Nothing here reaches `sf_sim`, and since WP11.12n-3 the game draws them for the heavy tank (`by_unit` of `wrecks.ron`, `destruction.md`), since WP11.12n-4 broken in one of four ways. Two files:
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

## The four ways (WP11.12n-4)

One model, four poses of its turret and guns, on top of the lean and droop in the meshes. The ranges are `poses` of `wrecks.ron`
(degrees, millimetres), refused by name when out of bounds. `crates/sf_game/src/wreck_pose.rs` works 16 poses a way out of the
vertices when the roster is built; `variant_of` takes the pose from the top bits of the hash whose lowest bits give the way.

| Way | Pose |
|---|---|
| `turret_off` | The turret leans on the right side of the hull (the thrown track lies on the left), tipped 31 to 39 degrees away from it, its lowest point on the ground. It is moved in, 2 cm at a time, until the box of the shell or of the guns would touch a face of the hull. The guns lie along the hull, forwards or backwards, splayed 4 to 26 degrees, and hang up to 8 degrees, or less, or point up (at most 14 degrees), as the ground lets them. |
| `turret_twisted` | On its ring, turned 20 to 160 degrees to either side, tilted 3 to 6. |
| `barrel_droop` | The guns 10 to 13 degrees lower (at about 9 to 12 they meet the deck), the turret 8 to 24 degrees aside. |
| `side_torn` | As the model has it. |

* `Motion::with_wreck(WreckPose)` carries the pose. `Looks::wreck_motion` sets it for every wreck, at rest for one without a way:
  a wreck never takes the aim, the recoil or the gear phases of its slot.
* `pose_parts` puts the pose in place of the yaw and pitch, so `Instancer::anchor_world` gives `fx_fire_turret` and `muzzle*` where the turret lies.
* A turret on the ground stands at the height of the ground under itself, not under the hull (`Instancer::on_the_ground`); it is not tipped with a slope.
* The box a tile is culled by grows by the distance the turret has moved, in the tiles with such a wreck only (in every tile while models are drawn larger than life). The sun shadow draws the same instance
  lists, so it has no bound of its own. The contact shadow, the click box and the level of detail stay those of the hull with its turret on.
* The lean stays under 45 degrees because the turret mesh has no underside: steeper, and the camera looks through it.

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
* `crates/sf_game/src/wreck_pose/tests.rs` (the ranges, on the ground, outside the hull, models without a turret) and
  `crates/sf_render/src/instancing/wreck_tests.rs` (matrices, anchors, the culled box, the living to the bit).
  `crates/sf_game/tests/gpu/wreck_pose_pictures.rs` writes pictures of the ways.
* `crates/sf_render/tests/gpu/wreck_model_pictures.rs`: each wreck draws at three zooms, and otherwise than its living tank; its
  ignored tests write the pictures.

## Gaps

* With the turret off there is no hole in the deck, only soot round a rusty middle: the generator must cut the turret ring out of
  `hull` (a dark lining, a floor, a collar) and give the turret an underside with its own dark ring.
* Where a hole, a bent plate or a track link sits is in Rust, as in every recipe.
* The whole-texture colour distance from the living tank is 9.8 (CIE76, Meridian), under the 12 of what is seen from above; the pinned measure is the top view.
* Both sides share one recipe of damage, so the two wrecks are broken in the same places.
* The pose of a thrown turret is worked out from the finest level; the coarser shells reach up to 8 and 14 cm into the ground, about half a pixel at the sizes they are drawn.
* A thrown turret knows its own hull only: in a pile of wrecks it can go through a neighbour.
* What touches the hull is the box round the turret, not its shell: seen from close by, up to 43 cm of air can show between them.
* Only the height of a thrown turret follows the ground, not its distance: where the ground beside the hull lies 30 cm lower it sinks about 20 cm
  into the hull, and beside a bridge or at the edge of the map it drops as far as the ground does there.
* Drooped guns go up to 13 cm into the deck.
* `barrel_droop` and `side_torn` look nearly the same.
* The far level has no cuts: its holes are dark faces on the plate.
