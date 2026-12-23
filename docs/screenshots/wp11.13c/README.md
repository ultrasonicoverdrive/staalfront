# WP11.13c: the riflemen stand, jog, fire and fall

| Picture | Shows |
|---|---|
| `<faction>_<clip>.jpg` | 8 moments of `idle`, `walk` and `die` and 6 of `fire`, from left to right. Rows: from the side at 80 px a metre (level 0); the game camera at zoom 0.12, enlarged twice (level 0); the game camera at zoom 0.30, enlarged four times (level 1). The marks on the ground are 1 m apart; in `walk` they move with the ground, so a planted boot keeps its place against them |
| `fight_day_0.12.jpg` | the game window by day at zoom 0.12, ticks 22, 30, 45 and 70: a Meridian man buckles, falls and lies |
| `fight_day_0.30.jpg` | the same fight at the start zoom 0.30, every pixel enlarged twice, ticks 22, 76, 84 and 95 (each a run of its own): shots, a second man hit and fallen |
| `fight_dusk.jpg` | dusk, tick 30, zoom 0.12 (left) and 0.30 (right, enlarged twice) |

The strips: `SF_SAVE_SHOTS=<dir> cargo test -p sf_game --test gpu -- infantry_clips:: --include-ignored` (the engine's own renderer,
the team colour in red for both). The game: `sf_game --match scene.ron --shots DIR --shots-tick N --shots-zooms Z --focus 212,126
[--light dusk]`, development build, map `m1`. One zoom a run: saving a picture stops the game for half a second, and a
man who dies in that gap is gone without a fall.

What is weak: the kick of a shot is 1 to 3 pixels at zoom 0.30; the dead man keeps his arms a little stiff and always lies the same
way; the soft shadow under a standing man is wide, as its box holds the lying man too.
