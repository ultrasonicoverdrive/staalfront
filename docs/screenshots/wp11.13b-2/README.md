# WP11.13b-2: the last seven soldiers move

The rule is `docs/rules/infantry_v6.md`. "Before" is main: these seven were stiff models of set v3, the gun team of set v5.

| File | What it shows |
|---|---|
| `meridian_large.jpg`, `veyran_large.jpg`, `neutral_large.jpg` | all roles of a side, front and back, team colour red (the neutral two have none) |
| `sniper_moves.jpg`, `medic_moves.jpg`, `combat_engineer_moves.jpg`, `demolition_team_moves.jpg`, `heavy_gun_team_moves.jpg`, `civilian_moves.jpg`, `technician_moves.jpg` | the moments of each clip from the side: stand, jog, fire, fall. The medic, civilian and technician have no `fire`; that row is the stance |
| `field_0.30.jpg` | the new seven on a meadow at zoom 0.30: each row one clip |
| `game_0.30_before_after.jpg`, `game_0.12_before_after.jpg` | the game itself, `scene.ron`, before above after |
| `cards_before_after.jpg` | the build cards of the thirteen soldiers, before above after; a soldier stands clear of the sign of his role now |

The large pictures and the clips: `SF_SAVE_SHOTS=<dir> cargo test -p sf_game --test gpu -- infantry_clips::the_roles_ --ignored`
(`SF_ROLES=sniper,medic` for some of them).
The game pictures: `sf_game --match docs/screenshots/wp11.13b-2/scene.ron --shots <dir> --shots-tick 14 --shots-zooms 0.30,0.12 --focus 212,122`.
