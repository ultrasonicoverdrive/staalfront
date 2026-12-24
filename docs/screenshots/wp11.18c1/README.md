# WP11.18c1: broken ground

Made with the real `sf_game` window (dev build, hardware adapter, 1600 x 900, `--no-hud`). In every picture the even ground of before is above
and the broken ground below; the light is `clear_day` unless the name says `low_dusk`.

| Picture | Shows |
|---|---|
| `m1_clear_day_zoom{0.30,0.12}.jpg`, `m1_low_dusk_zoom0.30.jpg` | the start of `m1`: mud in bare earth in dry grass, torn edges |
| `m2_clear_day_zoom{0.30,0.12}.jpg` | the start of `m2` |
| `units_clear_day_zoom{0.30,0.12}.jpg` | tanks and riflemen on the ground of `m1` |
| `wide_clear_day_zoom{0.30,0.12}.jpg` | the sandbox: hills, water, road, rock (the boxes are its test bodies) |
| `fight_clear_day_zoom{0.30,0.12}.jpg` | tanks firing (the boxes are the test bodies of the scene) |

Commands: `sf_game --light clear_day --windowed --resolution 1600x900 --no-hud --shots DIR --shots-zooms 0.30,0.12` with `--match m1 --focus 62,274
--shots-tick 20`; `--match m2_ai --focus 64,58 --shots-tick 20`; `--match docs/screenshots/wp11.11k3a/scene.ron --focus 312,176 --shots-tick 20`;
`--sandbox --focus 560,500 --shots-tick 40`; `--fight --vehicle-trial --shots-tick 200`.

What is seen: the grass is no longer one sheet, and no patch is a round disc. Mud is dark warm earth. What still looks dated: the rock ("paving"), the
flat road and the pale rim of the water, which are the next packages (c3, c4); the plates of the cracked earth are large and clean; nothing shows use yet (c2).
