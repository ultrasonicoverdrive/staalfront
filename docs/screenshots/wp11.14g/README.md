# WP11.14g: props on the skirmish maps

Made with the real `sf_game` window (dev build, hardware adapter, 1600 x 900, `--no-hud`), light `clear_day`. The two match files are the shipped maps
with their own props; scouts stand by the places so that no fog lies over them.

| Picture | Shows |
|---|---|
| `m1_pine_wood_zoom0.30.jpg` | a pine wood with a loose rim of saplings, rocks round rock ground |
| `m1_broadleaf_wood_zoom0.30.jpg` | a broadleaf wood with a clearing |
| `m1_farm_and_field_zoom{0.30,0.55}.jpg` | a farm, a wood and a ploughed field in the east |
| `m1_field_north_west_zoom0.30.jpg` | a ploughed field with hedge, fence and gates |
| `m1_start_zoom0.30.jpg` | the first view of the south-west start: yard copses, room to build |
| `m2_road_with_hedges_zoom{0.30,0.55}.jpg` | hedges along the line the road would follow on, open ground between them |
| `m2_ploughed_field_zoom0.30.jpg` | a field with furrows the other way |
| `m2_pine_wood_zoom0.30.jpg` | two pine woods north of the road |

Command: `sf_game --light clear_day --windowed --resolution 1600x900 --no-hud --shots DIR --shots-zooms 0.30 --shots-tick 20 --match docs/screenshots/wp11.14g/m1.ron --focus X,Z`
with, in the order of the table, `292,176`, `172,116`, `308,256`, `72,100`, `56,280`; and with `m2.ron` `296,116`, `360,164`, `312,64`.
