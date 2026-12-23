# WP11.11k3a: haze colour by day

Game window (`sf_game`, dev build, DX12 on the reference laptop's GPU), 1600 x 900 points (the sidebar is cropped off), map `m1`,
scene `scene.ron` in this folder (riflemen, a squad of four, a light tank and a heavy tank standing still, in the top half;
`sf_game --match docs/screenshots/wp11.11k3a/scene.ron --focus 312,184 --shots DIR --shots-tick 1 --shots-zooms 0.3,0.5 --light day`;
for the pictures the construction centre's `sight` in a scratch copy of `unit_defs.ron` was 60 so that the ground is not under the
shroud, the same for both halves). Each file: left `origin/main` colours, right this branch, same camera, same units, the HUD shows
the tick (the screenshot is taken on wall-clock time, so the ticks differ by a few; the units stand still).

| Picture | Light | Zoom | Shows |
|---|---|---|---|
| `day_zoom0.3_before_after.jpg` | day | 0.3 (the start zoom) | the squad's and the tanks' discs: bright green and a pale grey-green round them before; after a faint greener patch, no step in lightness |
| `day_zoom0.5_before_after.jpg` | day | 0.5 (far) | before: green patches round the single riflemen and the squad; after: they are hardly seen |
| `overcast_zoom0.3_before_after.jpg` | overcast | 0.3 | the same, overcast colours also darkened |
| `dusk_zoom0.3_before_after.jpg` | dusk | 0.3 | no change (dusk colours untouched): mean absolute difference 2.96 per channel of 255 between the two halves against 3.00 between two runs of the unchanged build (film grain) |

Disc measured in the 0.3 pictures at the same pixels (mean of a patch between the riflemen, 12 x 11 px, against a patch about 140 px to
the left outside the disc; the light tank: 15 x 20 px right of it against 130 px farther; sRGB bytes; Lab dE and dL, outside minus inside):

| Light, unit | before dE / dL | after dE / dL | haze off (the terrain's own difference) |
|---|---|---|---|
| day, squad | 10.50 / 3.90 | 6.07 / 0.46 | 0.75 / -0.62 |
| day, light tank | 9.69 / 3.76 | 5.55 / 0.80 | 0.30 / -0.21 |
| overcast, squad | 8.83 / 3.37 | 5.40 / 0.30 | 0.72 / -0.59 |
| overcast, light tank | 8.24 / 3.35 | 4.88 / 0.49 | 0.26 / -0.14 |

Honest reading: most of the lightness step is gone (dL 3.9 to 0.5 as measured; without the
ground's own difference about 4.5 to 1.1, so a quarter is left) and the disc is much weaker, but it is not gone. What stays is a
saturation step (inside blue 45, outside 56 of 255). At the start zoom a careful eye still finds the squad's patch as a slightly
greener area; at the far zoom the discs are hardly noticeable. The haze itself is gentler than before: the pale mist at the top is
gone and the far ground reads as duller, not as a bright band. The rim of the plan (a later package) is what removes the rest.
