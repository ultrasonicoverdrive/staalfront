# Map props (WP11.14a)

Decision of the owner (16-12-2026): everything on the map can be shot to pieces except rocks, cliffs and tank traps. This package is the
**data only**: the kinds, the file that places them and every check. Nothing in `crates/sf_sim/` reads it; no checksum, golden or
scenario pin depends on it (the weapon digest does not move because the multipliers are not in the armor table).

Code: `crates/sf_data/src/props.rs`. Data: `assets/config/prop_defs.ron`, `assets/maps/m1/props_example.ron`. Tests:
`crates/sf_data/tests/props.rs`.

## Kinds (`prop_defs.ron`)

| Field | Rule |
|---|---|
| `kind`, `id` | Permanent number and name, unique; a removed kind goes in `retired` and its number is not reused. `id`: 1 to 32 lower-case letters, digits or `_`. |
| `durability` | `Indestructible`, or `Hp(1..=20000)`. |
| `footprint` | (width, height), each 1 to 8 cells, anchored at the top-left cell, not turned with the facing. |
| `blocks` | `None`, `Vehicles` (infantry can enter) or `All`, for every cell of the footprint: **a standing tree blocks its own cell**, a forest blocks per tree. |
| `crushable_by` | Movement classes that drive over it and crush it. Only for a destructible prop that blocks something; each class once; the name must be a movement class of `unit_classes.ron` ([`PropDefs::check`]). Shipped: tanks (`tracked`) crush sapling, hedge, fence and sandbag wall; wheeled vehicles also the fence. |
| `damage_percent` | Percent (0 to 1000) of a hit that goes through, per damage type name. A destructible prop lists **every** damage type of `unit_classes.ron` once; an indestructible one lists none. Kept out of the armor table on purpose: a new armor type moves the weapon digest of every world with weapons (`armour.md`). |
| `leaves` | `Stump`, `Broken` or `Rubble` for a destructible prop (not `Nothing`); `Nothing` for an indestructible one. What is left **blocks nothing** (a fallen trunk does not block, like a wreck), so there is no field for it. |

An indestructible prop with leaves, multipliers or crushing is refused, so data cannot say "indestructible" and "crushable" at once.

## Props file and the mission

A props file is `(props: [(def: "<id>", cell: (x, y), facing: <0..=255, default 0>), ...])`, at most 20,000 props. Order is kept (the index is
the identity later). `PropsFile::check(defs, map_cells)` refuses an unknown `def`, a footprint that leaves the map (every cell, no overflow)
and two props that share a cell, naming `props[i]`.

`MissionDef.props: Option<String>` (default none): a file name ending in `.ron` inside the map's directory (`..`, `/`, drive prefixes and
device names refused, as for the map's own files). The mission format of a shipped mission is unchanged.

## Shipped values

Hit points and percentages are placeholders for the balance rounds. The kinds, footprints, blocking, crushing and leaves are pinned against
literals by `shipped_definitions_are_pinned`; the decision above by `the_decision_of_16_12_2026_holds_in_the_shipped_data`.
