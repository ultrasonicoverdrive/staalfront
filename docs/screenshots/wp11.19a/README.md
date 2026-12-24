# WP11.19a: moving water

Drawn by the engine's own renderer with the shipped water, splat ground, tufts, haze, light and grade (1280 x 720, 4 samples, software adapter), by two ignored tests of `sf_render`:

`SF_SAVE_SHOTS=<dir> cargo test --release -p sf_render --test gpu -- --ignored shipped_water`, and the same with `vessels_on_the_water`.

| Picture | Shows |
|---|---|
| `bridge.jpg` | the river of `m2` by its south bridge: day (`clear_day`) above, low evening sun (`low_dusk`) below, zoom 0.30 on the left and 0.12 on the right |
| `lake.jpg` | the lake of `m1`, in the same order |
| `bank.jpg` | the edge of the water by the bridge, a piece of the day picture at zoom 0.30 three times as large: the crisp edge and the dark wet line on the bank |
| `gunboat_before_after.jpg` | gunboats on the water with the hull as it was on the left and the paler, cooler hull on the right: day and evening at zoom 0.30, and day at 0.12 |

Pictures stand still; the movement is held by tests (`docs/rules/water_look.md`, "What moves").
