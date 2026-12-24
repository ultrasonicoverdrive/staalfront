# WP11.18c6: the ground cheaper on the graphics card

Made with the real `sf_game` window (release build, hardware adapter, `--no-hud`), light `clear_day`. In every picture `main` before this package is
on the left and this package on the right.

| Picture | Shows |
|---|---|
| `rock_seams.jpg` | rock at zoom 0.12, cut out: the sides of a seam are ragged with loose stones in them; a seam can still end in a smudged brown corner of a slab, and it still reads as one patch |
| `rock_edge.jpg` | the edge of the same rock: earth and no grass between the last slabs |
| `rock_zoom0.30.jpg` | rock at zoom 0.30, the zoom of play, cut out: seams are small there, the rock reads as before |
| `ground.jpg` | a base after 30 seconds, zoom 0.30: the other grounds are as they were (made before `seams.lift` moved to 1.11; no rock in it) |

Commands: `sf_game --light clear_day --windowed --resolution 1600x900 --no-hud --shots DIR --shots-zooms 0.30,0.12` with `--match docs/screenshots/wp11.18c3/rock.ron --focus 146,110 --shots-tick 20`
and `--match docs/screenshots/wp11.18c2/base.ron --focus 300,108 --shots-tick 600`.
