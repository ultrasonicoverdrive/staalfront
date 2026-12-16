# WP11.12j2: light tank, siege artillery and harvester after the rebuild (17-12-2026)

Renders of our own models only (the concept images stay outside the repo, so no side-by-side picture is committed; the
side-by-sides were made with `staalfront-render/tools/side_by_side/side_by_side.ps1` and sit outside the repo). Written by
`SF_SAVE_SHOTS=<dir> SF_GLB=set_v6/<stem>.glb cargo test -p sf_render --test concept_views -- --ignored`.

* `<faction>_<unit>_concept.png`: the concept camera (35 degrees from the front, 30 up).
* `<faction>_<unit>_zoom_012.png`, `_zoom_030.png`: the game camera at zoom 0.12 and 0.30.

Units: `light_tank`, `siege_artillery`, `harvester`, both factions (18 pictures).

What they show: Meridian in sand with light blotches, Veyran in light steel; road wheels free under a fender lip with short
skirts; brown stowage (tarps, bedrolls, the ore in the harvester's bin); thin worn team stripes (the render tool paints the
team colour a saturated blue); the Meridian rounded casting against the Veyran facets; the siege artillery with its casemate at
the front, the gun mount on the rear deck and a spade; the harvester with its cab, open bin and toothed scoop.
Gaps: see "Known gaps" in `docs/rules/vehicle_kit.md`.
