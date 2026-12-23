# WP11.18b: haze for a low camera only

Made with the real `sf_game` window (dev build, hardware adapter, 1600 x 900, light `day`, `--no-hud`), with the HUD and the riflemen of `main` as
merged into this branch. "Before" is the same build with the old `haze_look.ron`; same camera, same units.

| Picture | Shows |
|---|---|
| `units_day_zoom0.12_before_after.jpg`, `units_day_zoom0.30_before_after.jpg` | map `m1`, grass tufts, riflemen and tanks: the green discs round the units before, none after |
| `base_day_zoom0.12_before_after.jpg`, `base_day_zoom0.30_before_after.jpg` | the sandbox base (the pink boxes are its test boxes) |
| `low_camera_day_haze_off_on.jpg` | the sandbox at pitch 20, a build with another `camera.ron` (the game has no such camera of its own): the shipped haze off and on |

Commands: `sf_game --match docs/screenshots/wp11.11k3a/scene.ron --focus 312,176 --no-hud --shots DIR --shots-tick 20 --shots-zooms 0.12,0.3
--light day`; `sf_game --sandbox --focus 560,500 --no-hud --shots DIR --shots-tick 40 --shots-zooms 0.12,0.3 --light day` (the low
camera: `--focus 700,620`, zoom 0.05).

What is seen: the discs are gone at both zooms. The top of the picture is as green and as contrasted as the bottom. It does not look empty, but
it looks flatter: nothing recedes any more, and the soft patches of the ground (dry grass, cracked earth) stand out more. Those patches
belong to the ground (`terrain_weights.ron`); round ones are there with the haze off too.

Under the low camera the shipped haze is there but faint: only the farthest strip of ground, under the horizon, is paler (by 1.3 of 255 on
average over the rows 100 to 150). The dark `day` haze colour of WP11.11k3a, chosen to hide the discs, makes it so.
