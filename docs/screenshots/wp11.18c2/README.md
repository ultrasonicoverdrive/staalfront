# WP11.18c2: ground that shows it is used

Made with the real `sf_game` window (dev build, hardware adapter, 1600 x 900, `--no-hud`), light `clear_day`. In every picture `origin/main` before this package is
on the left and this package on the right.

| Picture | Shows |
|---|---|
| `base1_zoom{0.30,0.12}.jpg` | a base at its start: trodden ground, mud at the walls, paths |
| `base600_zoom{0.30,0.12}.jpg` | the same after 30 seconds of work, with the way of the harvesters |
| `puddles_zoom0.12.jpg` | the construction centre close by: mud and puddles |
| `road_zoom{0.30,0.12}.jpg` | a road: dark ruts, mud from the sides, a wet stretch |
| `rock_zoom{0.30,0.12}.jpg` | rock with seams of dark earth and moss |
| `ore_zoom{0.30,0.12}.jpg` | an ore field: the ore is as it was |
| `fight_zoom{0.30,0.12}.jpg` | the fight of the sandbox after 30 seconds |
| `junctions.jpg` | from the test `junction_pictures`, this package only, from above: a cross, a tee, a bend, a yard and a wide road |

Commands: `sf_game --light clear_day --windowed --resolution 1600x900 --no-hud --shots DIR --shots-zooms 0.30,0.12` with `--match docs/screenshots/wp11.18c2/base.ron --focus
300,108 --shots-tick 1` (or `600`); the same with `--focus 310,90 --shots-tick 600`; `--match docs/screenshots/wp11.18c3/road.ron --focus 188,118 --shots-tick 20`; `--match docs/screenshots/wp11.18c3/rock.ron --focus 146,110
--shots-tick 20`; `--match docs/screenshots/wp11.18c3/ore.ron --focus 114,264 --shots-tick 20`; `--sandbox --fight --focus 560,500 --shots-tick 600`.
