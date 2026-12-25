# WP11.19b: pictures of the bridge kit

Made by `crates/sf_render/tests/gpu/bridge_kit_pictures.rs` (`an_assembled_stretch`, `turntable_of_the_eight_parts`), software
adapter, 1920 x 1080, saved as JPG.

| File | Shows |
|---|---|
| `stretch_close.jpg` | a stretch of the deck edge close up: kerb, fascia, posts, rope, a float end under the deck |
| `stretch_zoom_0.12.jpg` | the same stretch at zoom 0.12 |
| `stretch_zoom_0.30.jpg` | the same stretch at zoom 0.30 (the rope is in dashes here) |
| `turntable_side.jpg` | `neutral_bridge_side` from four sides |
| `turntable_float_end.jpg` | `neutral_bridge_float_end` from four sides |
| `turntable_cheek.jpg` | `neutral_bridge_ramp_cheek` from four sides |

What exists only in the test picture, not in the game:

* The water. The engine draws deck and water at one height, so the picture is put together from two renderings: the deck
  from one, the water 0.6 m lower and brown-green (not the shipped teal) from the other.
* The road at the banks, added to the test map.
* No sun shadow: the kit throws none.
