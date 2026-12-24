# WP11.18c3: soil, road and rock

Made with the real `sf_game` window (dev build, hardware adapter, 1600 x 900, `--no-hud`). In every picture `origin/main` is on the left and this package on the
right; the light is `clear_day` unless the name says `low_dusk`.

| Picture | Shows |
|---|---|
| `road_zoom{0.30,0.12}.jpg` | a road of `m2` that ends at a bridge, with rock on both sides |
| `rock_zoom{0.30,0.12}.jpg`, `rock_low_dusk_zoom0.30.jpg` | a ridge of rock on `m1` |
| `units_zoom{0.30,0.12}.jpg` | tanks and riflemen on the ground of `m1` |
| `wide_zoom{0.30,0.12}.jpg`, `wide_low_dusk_zoom0.30.jpg` | the generated map of the sandbox: hills of rock, a slanting road, soil and mud (the pink boxes are its test bodies) |
| `ore_zoom0.30.jpg` | an ore field: the ore itself is unchanged, the soil round it is new |
| `rock_steps.jpg` | the rock in three steps: `origin/main`, the first grey tile, the shipped warm one |

Commands: `sf_game --light clear_day --windowed --resolution 1600x900 --no-hud --shots DIR --shots-zooms 0.30,0.12` with `--match docs/screenshots/wp11.18c3/road.ron
--focus 188,118 --shots-tick 20`; `--match docs/screenshots/wp11.18c3/rock.ron --focus 146,110 --shots-tick 20`; `--match docs/screenshots/wp11.18c3/ore.ron --focus 114,264
--shots-tick 20`; `--match docs/screenshots/wp11.11k3a/scene.ron --focus
312,176 --shots-tick 20`; `--sandbox --focus 560,500 --shots-tick 40`.
