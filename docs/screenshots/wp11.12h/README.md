# WP11.12h: two packages, the kit heavy tanks (first part) and the harvester load with the ore ground (last part)

Renders only (no concept image is in the repo): `<stem>_concept.png` is OUR model at the concept camera (3/4 front-left, 30
degrees up, 800 x 450, grey ground), `<stem>_zoom_012.png` and `<stem>_zoom_030.png` are the game camera at zoom 0.12 and 0.30
(1280 x 720). Made with `SF_SAVE_SHOTS=<dir> SF_GLB=set_v6/<stem>.glb cargo test -p sf_render --test concept_views -- --ignored`
(the side-by-side with the concept image lives outside the repo, `staalfront-render/tools/side_by_side/out/`).

They show the first pass of the kit: six road wheels under skirt panels, sprocket and idler, cast (Meridian) or faceted
(Veyran) turret, twin cannon with muzzle brakes, drums, bedrolls, crates, jerrycans, antennas and dish, rivet and weld
detail in the paint. Known differences to the concepts: the hulls are flatter and the Veyran turret less faceted than the
concept's; the stowage is in the palette's olive, not the concept's browns. No simulation ticks are involved (a model
render), so there are no tick labels.

## The load of the harvesters and the ore ground (23-12-2026)

Made with `SF_SAVE_SHOTS=<dir> cargo test -p sf_game --test gpu pictures_of_the_load -- --ignored` (software adapter; the
light, grade, sun shadow, occlusion and ground tiles of a match, no haze, bloom or HUD), cut and labelled. Red is
Meridian, blue is Veyran.

* `load_start_zoom.jpg`, `load_close.jpg`: empty, 1/4, 1/2 and full bins of both factions at zoom 0.3 and 0.1.
* `ground_z03.jpg`, `ground_z01.jpg`: the ore ground before and after, by day and at dusk.
