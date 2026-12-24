# WP11.13b-1: rocket trooper, engineer and scout that move

The rule is `docs/rules/infantry_v6.md`. "Before" is main: riflemen of set v6 with a 256 image, the other roles stiff
models of set v3.

| File | What it shows |
|---|---|
| `meridian_large.jpg`, `veyran_large.jpg` | the four painted roles of a side, front and back, team colour red |
| `step_before_after.jpg` | the Meridian soldiers before (top) and after |
| `rocket_trooper_moves.jpg`, `engineer_moves.jpg`, `scout_moves.jpg` | the moments of each clip from the side, Meridian above, Veyran below |
| `field_0.30.jpg` | both sides on a meadow at zoom 0.30 |
| `game_0.30_before_after.jpg`, `game_0.12_before_after.jpg` | the game itself, `scene.ron`, before above after |
| `fight_low_dusk.jpg` | about 200 men in a fight, zoom 0.12, light `low_dusk` |
| `cards.jpg`, `cards_before_after.jpg` | the build cards of the eight soldiers, drawn in a team colour, at twice their size |

The large pictures and the clips: `SF_SAVE_SHOTS=<dir> cargo test -p sf_game --test gpu -- infantry_clips::the_roles_ --ignored`.
The game pictures: `sf_game --match docs/screenshots/wp11.13b-1/scene.ron --shots <dir> --shots-tick 14 --shots-zooms 0.12 --focus 212,126`.
