# WP11.12h: the kit heavy tanks, rendered by the likeness harness

Renders only (no concept image is in the repo): `<stem>_concept.png` is OUR model at the concept camera (3/4 front-left, 30
degrees up, 800 x 450, grey ground), `<stem>_zoom_012.png` and `<stem>_zoom_030.png` are the game camera at zoom 0.12 and 0.30
(1280 x 720). Made with `SF_SAVE_SHOTS=<dir> SF_GLB=set_v6/<stem>.glb cargo test -p sf_render --test concept_views -- --ignored`
(the side-by-side with the concept image lives outside the repo, `staalfront-render/tools/side_by_side/out/`).

They show the first pass of the kit: six road wheels under skirt panels, sprocket and idler, cast (Meridian) or faceted
(Veyran) turret, twin cannon with muzzle brakes, drums, bedrolls, crates, jerrycans, antennas and dish, rivet and weld
detail in the paint. Known differences to the concepts: the hulls are flatter and the Veyran turret less faceted than the
concept's; the stowage is in the palette's olive, not the concept's browns. No simulation ticks are involved (a model
render), so there are no tick labels.
