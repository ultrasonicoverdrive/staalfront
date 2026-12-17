# WP11.12k: the wheeled vehicles and the vessels (17-12-2026)

Renders of our own models only (the concept images stay outside the repo; the side-by-sides were made with
`staalfront-render/tools/side_by_side/side_by_side.ps1` and sit outside the repo). Written by
`SF_SAVE_SHOTS=<dir> SF_GLB=set_v6/<stem>.glb cargo test -p sf_render --test concept_views -- --ignored`.

* `<stem>_concept.png`: the concept camera (35 degrees from the front, 30 up).
* `<stem>_zoom_012.png`, `_zoom_030.png`: the game camera at zoom 0.12 and 0.30.

Units: `meridian_light_transport`, `meridian_amphibious_transport`, `meridian_repair_truck`, `veyran_repair_truck`,
`veyran_transport_truck`, `neutral_supply_truck`, `veyran_gunboat`, `neutral_ferry` (24 pictures).

What they show: Meridian in sand with light blotches, Veyran in light steel, the neutral models in their own grey and
brown; tyres with tread under fender lips; tinted windows; thin worn team stripes (the render tool paints the team colour
a saturated blue; the neutral models have none); the light transport with its open tub, roll hoop and ring gun, the
amphibious transport with its open hold, the repair trucks with a crane, locker boxes and a spare tyre, the transport truck
with its box body, the supply truck with its wooden stake body, the gunboat with two gun mounts, a two-tier bridge and mast,
the ferry with a wooden deck, a ramp at each end and a wheelhouse.
Gaps: see "Known gaps" in `docs/rules/vehicle_kit.md` (WP11.12k section).

Round 2 (17-12-2026): the light transport, the gunboat, both repair trucks, the transport truck and the supply truck
were rendered again from the round-2 files; the amphibious transport and the ferry are the round-1 pictures (unchanged).
