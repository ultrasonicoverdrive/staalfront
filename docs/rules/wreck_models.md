# The burnt-out models of set v6 (WP11.12n-2, WP11.12n-5, WP11.12n-5b, WP11.12n-6)

Not a game rule: how the wreck of a vehicle is built and painted. Nothing here reaches `sf_sim`, and the game draws them for the units of `by_unit` of `wrecks.ron` (`destruction.md`): the heavy tank since WP11.12n-3, broken in one of four ways since WP11.12n-4, the light tank (WP11.12n-5), the siege artillery and the harvester (WP11.12n-5b) and the wheeled vehicles (WP11.12n-6). Fourteen files: `<faction>_wreck_{heavy_tank,light_tank,siege_artillery,harvester}.glb` for `meridian` and `veyran`, and `meridian_wreck_{light_transport,amphibious_transport,repair_truck}`, `veyran_wreck_{repair_truck,transport_truck}` and `neutral_wreck_supply_truck`, from
`cargo run -p sf_model_gen -- --set v6 --only wrecks`.

## What is broken

`tools/sf_model_gen/src/v6/wreck.rs` takes the living tank's own hull body, wheels, turret shell, mantlet and guns
(`v6/heavy_tank.rs`, `v6/tracked.rs`), so the shape stays that tank's. Where each tank is broken is a `Plan` in
`v6/wreck_plan.rs`, one per kind, with other damage: the heavy tank is torn beside its front half and its engine cover hangs over
the right side; the light one is torn behind the turret, its cover thrown over the stern, its track run off round the tail. Then:

* the commander's, the loader's and both drivers' hatches are open: a real hole with a dark lining, a collar and the lid;
* the engine deck is blown out, its cover bent back over the edge, the louvres sagged into the bay;
* the left side is torn from the deck's edge down through the fender, over a fifth of the hull's length or more in the strip beside the
  turret (WP11.12n-5), black inside; strips of the sponson hang out over the thrown track and the sides stand out like
  doors. Torn plate is lighter (tone 1250) and keeps 35 % of the soot (`torn_soot`), so the edge of the tear reads at zoom 0.17;
* the left track is off and lies beside the hull, the wheel under the tear with it; the right track is on but slack;
* skirt panels are gone, one a side hangs; crates, aerials, machine gun and dish are gone, one drum is left;
* the hull leans to the side without a track, the turret a little more, and the guns hang (`hull_list`, `turret_list`,
  `gun_droop` in `assets/design/wreck_v6.ron`). These are baked into the meshes: a pose of the nodes comes on top of them.

## The siege artillery and the harvester (WP11.12n-5b)

Their bodies are the living recipes' own (`tracked::siege_hull`, `tracked::harvester_hull` with `dead`: no team colour,
stowage or antennas, windows black), the rest is `v6/wreck/other.rs`; plans `SIEGE`, `HARVESTER_ROUND`,
`HARVESTER_ANGULAR`.

* Siege artillery: torn at the front of the left side, the corner of the casemate and its hatches blown, the engine deck
  behind the gun mount blown, left track thrown. The barrel is broken: a stub hangs from the open breech on the mount
  (the `turret`), the front with the brake lies on the bow and the ground ahead on the right. It keeps the earth spade.
* Harvester: the bin's left wall torn down from the rim, the bin burnt and empty (no `load` node, no ore material), the
  bonnet blown, a hole in the cab's roof, the scoop dropped askew, one track thrown; Meridian's front tyres burnt off.
  Nodes: `hull` only, with `fx_fire_engine`, `fx_fire_turret` (in the cab) and `fx_smoke_0`: it never had a turret.
* The drooped stub of the siege artillery can dip some 14 cm into the casemate's roof. The harvester's bent rib and
  the plates of its bin are placed by hand, not cut from the wall.
* Ways: the siege artillery `turret_twisted` (the gun mount), `barrel_droop`, `side_torn`; the harvester `side_torn`.

## The wheeled vehicles (WP11.12n-6)

`v6/wreck/wheeled.rs`: one model per wheeled vehicle and faction (light and amphibious transport, both repair trucks, the
Veyran transport truck, the neutral supply truck). The body is the living recipe's own with its `dead` flag: black windows,
no antennas, mirrors, lamps, machine gun or dish, the repair truck's arm fallen to the left; team and stowage triangles are
dropped. It leans and sags to the left, has a hole in the cab roof and in the hood (lid thrown back) and doors hanging open
on both sides; the right tyres are flat, the left ones burnt off their rims with a ring of char round them. Nodes `hull` with
`fx_fire_turret` (cab), `fx_fire_engine`, `fx_smoke_0`; no turret, so the only way is `side_torn`. Where each is broken is in
Rust. Same budget, paint and checks as the tracked wrecks. There is no cab-collapsed variant.

## The ring under the turret (WP11.12n-5)

The same code for both tanks, seen when the turret lies beside its hull. `open_ring` cuts a round hole in the deck (radius 1000 and
800 mm), with a sooty wall, a floor 380 and 340 mm down, a piece of the turret basket on it and a thin collar bent by a table of 16
heights. `underside` closes the turret with a plate that has the same ring in it, 260 and 220 mm deep and black. Level 1 has no
collar and a flat black disc in the turret, level 2 a black disc on both. The painter gives no texture to faces that look down;
`Burnt::under` makes an exception for the bottom of the turret.

## The mesh tools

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
* The lean stays under 45 degrees: steeper, and the camera looks into the turret's underside, which is made for a glimpse (WP11.12n-5).

## The paint

`src/paint/burnt.rs` replaces every colour layer for a wreck: dull rust, flakes of faded paint (its colour
and the seed of the noise differ per file), soot round everything the fire came out of (`soot_reach`) and round the turret ring, ash on what points up, bare steel
on edges. The alpha is 255 everywhere: a wreck has no player colour, and `sf_asset_check` refuses a wreck that has one (it may name its side in its file name). All
numbers are in `assets/design/wreck_v6.ron` and checked on load.

## Budget

A wreck has the budget of a vehicle, 4000 / 1200 / 300 triangles (it was 1500 / 500 / 150): it is made from the unit's own
model. This holds for every `*_wreck_*` file, the older hulks too.

| | LOD0 | LOD1 | LOD2 |
|---|---|---|---|
| Meridian heavy | 3955 | 1193 | 186 |
| Veyran heavy | 3843 | 1096 | 212 |
| Meridian light | 3435 | 1012 | 154 |
| Veyran light | 3313 | 958 | 182 |
| Meridian siege | 3730 | 1173 | 284 |
| Veyran siege | 3664 | 1121 | 300 |
| Meridian harvester | 3065 | 986 | 269 |
| Veyran harvester | 3080 | 888 | 223 |

## Over time

How dark a wreck is by its age, and its scorch mark, are in [`destruction.md`](destruction.md), "The time stages of a
vehicle wreck". The models do not change with the stage; only the share of light does.

## What is pinned

* `tests/fast/wreck.rs`: both mesh tools; the node tree; how much of the living tank's outline from above is left and how much
  lies beside it; what is open and dark, per level (the hatch, tear and ring checks are on the tanks only; the siege artillery and the
  harvester have `the_siege_is_torn_at_the_front_and_the_harvester_in_its_bin`, `the_barrel_of_the_siege_wreck_is_broken`
  and `the_harvester_wreck_holds_no_ore`); the width of the tear in the strip beside the
  turret and the plate over the track; the open ring with its floor and the underside of the turret; that the light wreck is
  smaller and torn elsewhere; where the tracks lie; the triangles; no team mask; the mean colour of what is
  seen from above at least 12 (CIE76) from the living tank without its team colour, and that much darker (it is 16 to 18); soot
  on 30 to 60 % of it, rust and light edges present; a bad file refused.
* `tests/pins/wreck.rs`: the bytes, two equal runs, the checker without a finding, what the engine loads.
* `crates/sf_game/src/wreck_pose/tests.rs` (the ranges, on the ground, outside the hull, models without a turret) and
  `crates/sf_render/src/instancing/wreck_tests.rs` (matrices, anchors, the culled box, the living to the bit).
  `crates/sf_game/tests/gpu/wreck_pose_pictures.rs` writes pictures of the ways.
* `crates/sf_render/tests/gpu/wreck_model_pictures.rs`: each wreck draws at three zooms, and otherwise than its living tank; its
  ignored tests write the pictures.

## Gaps

* Where a hole, a bent plate or a track link sits is in Rust, as in every recipe.
* The colour distance is pinned on the top view only; over the whole texture it was 9.8 (CIE76) for the Meridian heavy tank in WP11.12n-2.
* The two factions of one kind share their plan, so they are broken in the same places (the harvester has two plans, with the
  damage in the same places); the heavy and the light tank are not.
* The Meridian heavy tank has 45 triangles left at level 0 and 7 at level 1.
* The living light tank has its drivers' hatches under the front of the turret; the wreck has them 250 mm further forward and
  further out, where one sees them.
* The pose of a thrown turret is worked out from the finest level; the coarser shells reach up to 8 and 14 cm into the ground, about half a pixel at the sizes they are drawn.
* A thrown turret knows its own hull only: in a pile of wrecks it can go through a neighbour.
* What touches the hull is the box round the turret, not its shell: seen from close by, up to 43 cm of air can show between them.
* Only the height of a thrown turret follows the ground, not its distance: where the ground beside the hull lies 30 cm lower it sinks about 20 cm
  into the hull, and beside a bridge or at the edge of the map it drops as far as the ground does there.
* Drooped guns go up to 13 cm into the deck.
* The tear is in the mesh, so all four ways show it: `barrel_droop` and `side_torn` still differ only in the turret and the guns.
* The far level has no cuts: its holes are dark faces on the plate.
