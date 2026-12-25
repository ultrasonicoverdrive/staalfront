# WP11.19b: pictures of the bridge kit

Made by `crates/sf_render/tests/gpu/bridge_kit_pictures.rs` (`an_assembled_stretch`,
`the_south_end_of_a_north_south_bridge`, `turntable_of_the_nine_parts`), software
adapter, 1920 x 1080, saved as JPG.

| File | Shows |
|---|---|
| `stretch_close.jpg` | a stretch of the deck edge close up: kerb, fascia, posts, rope, a float end under the deck |
| `stretch_zoom_0.12.jpg` | the same stretch at zoom 0.12 |
| `stretch_zoom_0.30.jpg` | the same stretch at zoom 0.30 (the rope is in dashes here) |
| `south_end_zoom_0.12.jpg` | the south end of a north-south bridge at zoom 0.12: end posts, cheeks, a heavy tank on the bank |
| `south_end_zoom_0.30.jpg` | the same at zoom 0.30 |
| `south_end_post.jpg` | one end post close by, with the end of the kerb, the fascia and the rope |
| `south_end_bank.jpg` | the bank close by: a heavy tank at y = 0 on the sill and the mud (at most 0.05 m high) |
| `turntable_side_end.jpg` | `neutral_bridge_side_end` from four sides |
| `turntable_side.jpg` | `neutral_bridge_side` from four sides |
| `turntable_float_end.jpg` | `neutral_bridge_float_end` from four sides |
| `turntable_cheek.jpg` | `neutral_bridge_ramp_cheek` from four sides |

What exists only in the test picture, not in the game:

* The water. The engine draws deck and water at one height, so the picture is put together from two renderings: the deck
  from one, the water 0.6 m lower and brown-green (not the shipped teal) from the other.
* The road at the banks, added to the test map.
* The north-south bridge: the same map with its two directions exchanged.
* No sun shadow: the kit throws none.
