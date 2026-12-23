# WP11.18a: light, tone curve and shadow of 2026

Made with the real `sf_game` window (dev build, hardware adapter, 1600 x 900, `--no-hud` unless said). In a pair the older look is above and the
new one below; the haze is that of WP11.18b in both. The builds had the final look values.

| Picture | Shows |
|---|---|
| `base_{clear_day,low_dusk,grey_day}_zoom{0.12,0.30}.jpg` | two structures, a road, riflemen and a tank: `day`, `dusk`, `overcast` against the new looks |
| `units_{clear_day,low_dusk,grey_day}_zoom{0.12,0.30}.jpg` | map `m1`: grass with tufts, riflemen and tanks, the same pairs |
| `fight_{clear_day,low_dusk}_zoom0.12.jpg` | tanks firing (the boxes and the pyramid are the test bodies of the crowd scene) |
| `shade_riflemen_zoom{0.12,0.30}.jpg` | Meridian riflemen in the shadow of the power plant, beside the road, on cracked earth: `clear_day` above, `low_dusk` below |
| `ground_shadow_0.78_0.85.jpg` | `clear_day` with the shipped strength of the ground shadow and with 0.85 (both with the first grade of `clear_day`, whose grass was greener) |
| `hud_clear_day_zoom0.30.jpg` | the whole game picture with the HUD |

Commands: base `sf_game --match docs/screenshots/wp11.18a/shade_scene.ron --focus 184,116 --no-hud --shots DIR --shots-tick 20 --shots-zooms 0.12,0.3
--light clear_day` (without `--no-hud` for the HUD); shade the same with `--focus 200,112`; units `sf_game --match docs/screenshots/wp11.11k3a/scene.ron
--focus 312,176 ...`; fight `sf_game --fight --vehicle-trial --windowed --no-hud --shots-tick 200 ...`; the 0.85 pair is the sandbox (`--sandbox --focus 560,500`).

What is seen: structures and tanks stand on the ground now, by a deeper, longer and softer shadow; `low_dusk` is an evening and not a yellow day.
The men in the plant's shadow are found at once at 0.12 in both looks, and at 0.30 as small light figures. The grass of `clear_day` is as muted
as in `day` and warmer. What still looks dated: the grass is one even carpet (in `grey_day` also too fresh a green), the dry grass is a strong
ochre in `clear_day`; the paving repeats visibly; the road's edge runs in even waves. `grey_day` differs least
from the look it follows. These are matters of the ground textures and not of the light.
